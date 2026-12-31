//! The assistants, reached through their own command-line programs with the
//! user's own account. Each request is one process: it gets a folder of working
//! files and the whole prompt, and it ends when the answer is complete. The
//! programs only carry the conversation: their own tools are off but the web,
//! and the app serves the others they get ([`serve_if_asked`]).
use std::{
    cell::RefCell,
    collections::HashMap,
    env, fs,
    io::{self, BufRead as _, BufReader, Read as _, Seek as _, SeekFrom, Write as _},
    marker::PhantomData,
    mem,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    rc::Rc,
    sync::mpsc,
    thread,
    time::Duration,
};

use async_channel::Receiver;
use futures_lite::future::{or, pending};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tempfile::TempDir;

mod tools;
pub use tools::serve_if_asked;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Claude,
    ChatGpt,
}

impl Provider {
    pub const ALL: [Self; 2] = [Self::Claude, Self::ChatGpt];

    pub fn sign_in_command(self) -> &'static str {
        match self {
            Self::Claude => "claude auth login",
            Self::ChatGpt => "codex login",
        }
    }

    pub fn install_page(self) -> &'static str {
        match self {
            Self::Claude => "https://code.claude.com/docs/en/setup",
            Self::ChatGpt => "https://developers.openai.com/codex/cli",
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Account {
    /// Absent when the program uses an API key.
    pub email: Option<String>,
    pub plan: Option<String>,
}

/// A model the account can use, as its program describes it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub detail: String,
    /// The one the program uses unless told otherwise.
    pub default: bool,
    /// Kept for those who still want it.
    pub earlier: bool,
    /// How hard it can think.
    pub efforts: Vec<Level>,
    /// The effort it takes unless told otherwise, if the program says.
    pub effort: Option<String>,
    /// What it offers above its usual speed.
    pub speeds: Vec<Level>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Level {
    pub id: String,
    pub name: String,
    pub detail: String,
}

/// How the user wants an assistant to work. The program decides on a model and
/// an effort that are absent; without a speed it keeps to its usual one.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub speed: Option<String>,
}

impl Choice {
    /// The model it means.
    pub fn model<'a>(&self, models: &'a [Model]) -> Option<&'a Model> {
        models.iter().find(|model| match &self.model {
            Some(id) => model.id == *id,
            None => model.default,
        })
    }

    /// What of it the program offers now.
    pub fn offered(&self, models: &[Model]) -> Self {
        let listed = |id: &String| models.iter().any(|model| model.id == *id);
        let choice = Self {
            model: self.model.clone().filter(listed),
            ..Self::default()
        };
        let Some(model) = choice.model(models) else {
            return choice;
        };
        let among = |chosen: &Option<String>, levels: &[Level]| {
            let offered = |id: &String| levels.iter().any(|level| level.id == *id);
            chosen.clone().filter(offered)
        };
        Self {
            effort: among(&self.effort, &model.efforts),
            speed: among(&self.speed, &model.speeds),
            ..choice
        }
    }
}

/// What the user says while the assistant works.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    /// A UUID, which Claude requires.
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Problem {
    NotInstalled,
    SignedOut,
    /// In the words of the program or the system.
    Failed(String),
}

impl From<String> for Problem {
    fn from(detail: String) -> Self {
        Self::Failed(detail)
    }
}

/// A provider's installed program, and the app that serves it tools.
#[derive(Clone, Debug)]
pub struct Assistant {
    pub provider: Provider,
    pub program: PathBuf,
    pub tools: PathBuf,
}

/// The tools that an app serves itself.
#[derive(Clone, Copy)]
pub struct Served {
    pub names: &'static [&'static str],
    /// What the assistant is there for, in a sentence.
    pub purpose: &'static str,
    /// Whether it may also search the web and read its pages.
    pub web: bool,
    /// What a call of one of the tools does.
    pub action: ActionOf,
}

pub type ActionOf = fn(&str, &Value) -> Option<Action>;

/// The assistant gets only the app's tools and what it may use of the web, and none of the user's own settings, extensions or connected
/// services.
const CLAUDE: &[&str] = &[
    "--print",
    "--input-format=stream-json",
    "--output-format=stream-json",
    "--verbose",
    "--include-partial-messages",
    "--replay-user-messages",
    "--permission-prompts=none",
    "--setting-sources=",
    "--strict-mcp-config",
    "--disable-slash-commands",
    "--no-session-persistence",
];
const CODEX: &[&str] = &[
    "app-server",
    "--disable=shell_tool",
    "--disable=unified_exec",
    "--disable=view_image",
    "--disable=apps",
    "--disable=plugins",
    "--disable=hooks",
    "--disable=computer_use",
    "--disable=browser_use",
    "--disable=in_app_browser",
    "--disable=image_generation",
];

/// The name the programs know the app's tool server by, and how Claude names one
/// of its tools.
const SERVER: &str = "document";
const TOOL: &str = "mcp__document__";

/// The ids of Codex's requests, in the order they are made.
const INITIALIZE: u64 = 1;
const ACCOUNT: u64 = 2;
const MODELS: u64 = 3;
const SETTINGS: u64 = 4;
const THREAD: u64 = 5;
const TURN: u64 = 6;
const STEER: u64 = 7;

impl Assistant {
    pub fn find(provider: Provider) -> Option<Self> {
        let tools = env::current_exe().ok()?;
        let name = match provider {
            Provider::Claude => "claude",
            Provider::ChatGpt => "codex",
        };
        // An app opened from the desktop does not get the PATH of a terminal.
        let mut folders: Vec<_> = env::var_os("PATH")
            .map(|path| env::split_paths(&path).collect())
            .unwrap_or_default();
        folders.extend(env::home_dir().map(|home| home.join(".local/bin")));
        let names = if cfg!(target_os = "windows") {
            vec![format!("{name}.exe"), format!("{name}.cmd")]
        } else {
            folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
            vec![name.to_owned()]
        };
        let program = folders
            .iter()
            .flat_map(|folder| names.iter().map(|name| folder.join(name)))
            .find(|path| path.is_file())?;
        Some(Self {
            provider,
            program,
            tools,
        })
    }

    /// The account the program is signed in to and the models it may use. This
    /// sends no prompt.
    pub async fn account(&self) -> Result<(Account, Vec<Model>), Problem> {
        match self.provider {
            Provider::Claude => self.claude_account().await,
            Provider::ChatGpt => self.codex_account().await,
        }
    }

    async fn claude_account(&self) -> Result<(Account, Vec<Model>), Problem> {
        let models = self.start(&[
            "--print",
            "--input-format=stream-json",
            "--output-format=stream-json",
            "--verbose",
            "--tools=",
            "--setting-sources=",
            "--strict-mcp-config",
            "--no-session-persistence",
        ])?;
        let mut process = self.start(&["auth", "status"])?;
        let mut answer = String::new();
        while let Ok(line) = process.lines.recv().await {
            answer.push_str(&line);
        }
        let Ok(status) = serde_json::from_str::<Value>(&answer) else {
            return Err(Problem::Failed(process.failure()));
        };
        if status["loggedIn"] != true {
            return Err(Problem::SignedOut);
        }
        let account = Account {
            email: text(&status["email"]),
            plan: text(&status["subscriptionType"]),
        };
        // Without a list there is only the program's own choice.
        let offer = models.control(json!({"subtype": "initialize"})).await;
        let mut offered = claude_models(&offer["models"]);
        // Only a model in use says how hard it thinks. The earlier ones take
        // long to answer.
        for model in offered.iter_mut().filter(|model| !model.earlier) {
            models
                .control(json!({"subtype": "set_model", "model": model.id}))
                .await;
            let settings = models.control(json!({"subtype": "get_settings"})).await;
            model.effort = text(&settings["applied"]["effort"]);
        }
        Ok((account, offered))
    }

    async fn codex_account(&self) -> Result<(Account, Vec<Model>), Problem> {
        let mut process = self.start(&["app-server"])?;
        greet_codex(&process);
        let read = process.request(ACCOUNT, "account/read").await;
        let read = &read.map_err(Problem::Failed)?["account"];
        if read.is_null() {
            return Err(Problem::SignedOut);
        }
        let account = Account {
            email: text(&read["email"]),
            plan: text(&read["planType"]),
        };
        // Without a list there is only the program's own choice.
        let listed = process.request(MODELS, "model/list").await;
        let settings = process.request(SETTINGS, "config/read").await;
        let models = codex_models(
            &listed.unwrap_or_default()["data"],
            &settings.unwrap_or_default()["config"],
        );
        Ok((account, models))
    }

    /// Send a prompt about `files`, which the assistant may edit and which are
    /// deleted with the turn. `messages` reach it while it works.
    pub fn ask(
        &self,
        prompt: String,
        choice: &Choice,
        files: TempDir,
        messages: Receiver<Message>,
        served: Served,
    ) -> io::Result<Turn> {
        let folder = files.path().to_owned();
        let arguments = match self.provider {
            Provider::Claude => self.claude_arguments(choice, &folder, served),
            Provider::ChatGpt => CODEX.iter().map(|&argument| argument.to_owned()).collect(),
        };
        let arguments = arguments.iter().map(String::as_str).collect::<Vec<_>>();
        let process = self.spawn(&arguments, Some(files))?;
        let stream = match self.provider {
            Provider::Claude => {
                process
                    .send(&json!({"type": "user", "message": {"role": "user", "content": prompt}}));
                Stream::Claude {
                    arriving: None,
                    action: served.action,
                }
            }
            Provider::ChatGpt => {
                greet_codex(&process);
                process.send(&json!({"id": SETTINGS, "method": "config/read", "params": {}}));
                Stream::Codex(Box::new(Codex {
                    web: if served.web { "cached" } else { "disabled" },
                    thread: json!({
                        "cwd": folder,
                        "ephemeral": true,
                        "approvalPolicy": "never",
                        // The tools that write are the app's, outside the sandbox.
                        "sandbox": "read-only",
                        "model": choice.model,
                    }),
                    server: json!({
                        "command": self.tools,
                        "args": [tools::ARGUMENT, folder],
                        "default_tools_approval_mode": "approve",
                    }),
                    turn: json!({
                        "summary": "auto",
                        "effort": choice.effort,
                        "serviceTier": choice.speed.as_deref().unwrap_or("default"),
                        "input": [{"type": "text", "text": prompt}],
                    }),
                    at_work: None,
                    early: Vec::new(),
                    action: served.action,
                }))
            }
        };
        Ok(Turn {
            process,
            folder,
            stream,
            messages,
            complete: false,
        })
    }

    /// Claude's arguments, with the app as the server of the folder's tools.
    fn claude_arguments(&self, choice: &Choice, folder: &Path, served: Served) -> Vec<String> {
        let own = served.names.iter().map(|name| format!("{TOOL}{name}"));
        let web: &[&str] = match served.web {
            true => &["WebSearch", "WebFetch"],
            false => &[],
        };
        let allowed = web.iter().map(|name| (*name).to_owned()).chain(own);
        let allowed: Vec<_> = allowed.collect();
        let servers = json!({"mcpServers": {SERVER: {
            "type": "stdio",
            "command": self.tools,
            "args": [tools::ARGUMENT, folder],
        }}});
        let mut settings = json!({"showThinkingSummaries": true});
        if choice.speed.is_some() {
            settings["fastMode"] = true.into();
        }
        let given = |name: &str, value: &Option<String>| {
            value.as_ref().map(|value| format!("--{name}={value}"))
        };
        CLAUDE
            .iter()
            .map(|&option| option.to_owned())
            .chain([
                format!("--tools={}", web.join(",")),
                format!("--mcp-config={servers}"),
                format!("--settings={settings}"),
                format!("--allowed-tools={}", allowed.join(",")),
                format!("--system-prompt={}", served.purpose),
            ])
            .chain(given("model", &choice.model))
            .chain(given("effort", &choice.effort))
            .collect()
    }

    fn start(&self, arguments: &[&str]) -> Result<Process, Problem> {
        self.spawn(arguments, None)
            .map_err(|error| Problem::Failed(error.to_string()))
    }

    /// The program, ready for its arguments, away from the folder of the app.
    pub fn command(&self) -> io::Result<Command> {
        // A program installed by a package manager finds its runtime beside it.
        let own = self.program.parent().map(Path::to_owned);
        let inherited = env::var_os("PATH").unwrap_or_default();
        let path = env::join_paths(own.into_iter().chain(env::split_paths(&inherited)))
            .map_err(io::Error::other)?;
        let mut command = Command::new(&self.program);
        command.current_dir(env::temp_dir()).env("PATH", path);
        #[cfg(target_os = "windows")]
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
        Ok(command)
    }

    fn spawn(&self, arguments: &[&str], folder: Option<TempDir>) -> io::Result<Process> {
        let errors = tempfile::tempfile()?;
        let mut command = self.command()?;
        command
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(errors.try_clone()?);
        if let Some(folder) = &folder {
            command.current_dir(folder.path());
        }
        // A group of its own, so that stopping it stops what it started.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn()?;
        let output = child.stdout.take().expect("piped stdout");
        let mut written = child.stdin.take().expect("piped stdin");
        // The program may answer before it has read everything, and one that has
        // gone explains itself in its output.
        let (input, texts) = mpsc::channel::<String>();
        thread::spawn(move || {
            for text in texts {
                if written.write_all(text.as_bytes()).is_err() {
                    break;
                }
            }
        });
        let (sender, lines) = async_channel::unbounded();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if sender.send_blocking(line).is_err() {
                    break;
                }
            }
        });
        Ok(Process {
            id: RUNNING.with_borrow_mut(|running| running.add(Program { child, folder })),
            input,
            lines,
            errors,
            _thread: PhantomData,
        })
    }
}

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

thread_local! {
    /// Owns every program that runs. The tasks that use them are not dropped
    /// when the app quits, so they only borrow them.
    static RUNNING: RefCell<Running> = RefCell::default();
}

#[derive(Default)]
struct Running {
    started: usize,
    programs: HashMap<usize, Program>,
}

impl Running {
    fn add(&mut self, program: Program) -> usize {
        self.started += 1;
        self.programs.insert(self.started, program);
        self.started
    }
}

fn take(id: usize) -> Option<Program> {
    RUNNING.with_borrow_mut(|running| running.programs.remove(&id))
}

/// End every program and all they started, before the app quits.
pub fn stop_all() {
    let programs = RUNNING.with_borrow_mut(|running| mem::take(&mut running.programs));
    for program in programs.into_values() {
        let _ = program.stop();
    }
}

/// A program nobody has waited for yet, so its id is still its own.
struct Program {
    child: Child,
    /// Its working files, if it has any.
    folder: Option<TempDir>,
}

impl Program {
    /// Wait until it ends by itself, and end what it left running.
    #[cfg(unix)]
    fn finish(self) -> io::Result<ExitStatus> {
        // SAFETY: `info` is only written to, and WNOWAIT leaves the id taken.
        unsafe {
            let mut info = mem::zeroed();
            let options = libc::WEXITED | libc::WNOWAIT;
            libc::waitid(libc::P_PID, self.child.id(), &mut info, options);
        }
        self.stop()
    }

    /// Wait until it ends by itself. Nothing finds what it started after that.
    #[cfg(target_os = "windows")]
    fn finish(mut self) -> io::Result<ExitStatus> {
        self.child.wait()
    }

    /// End it and all it started, and delete its folder.
    fn stop(mut self) -> io::Result<ExitStatus> {
        // SAFETY: the child leads its own group, and its id stays taken until
        // the wait below.
        #[cfg(unix)]
        unsafe {
            libc::killpg(self.child.id() as i32, libc::SIGKILL);
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt as _;
            let _ = Command::new("taskkill")
                .args(["/T", "/F", "/PID", &self.child.id().to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let status = self.child.wait();
        if let Some(folder) = self.folder {
            // What it started may hold on to a file for a moment more.
            for _ in 0..100 {
                match fs::remove_dir_all(folder.path()) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    _ => break,
                }
            }
        }
        status
    }
}

/// The use of a running program. Dropping it stops the program.
struct Process {
    id: usize,
    input: mpsc::Sender<String>,
    lines: Receiver<String>,
    errors: fs::File,
    /// It stays on the thread whose programs it is among.
    _thread: PhantomData<Rc<()>>,
}

impl Process {
    /// Send one message, on a line of its own.
    fn send(&self, message: &Value) {
        let _ = self.input.send(format!("{message}\n"));
    }

    /// Ask Claude's program about itself. It says nothing once it has ended.
    async fn control(&self, request: Value) -> Value {
        self.send(&json!({"type": "control_request", "request_id": "about", "request": request}));
        while let Ok(line) = self.lines.recv().await {
            if let Ok(mut message) = serde_json::from_str::<Value>(&line)
                && message["type"] == "control_response"
            {
                return message["response"]["response"].take();
            }
        }
        Value::Null
    }

    /// Ask Codex's program for something, or learn why it does not say.
    async fn request(&mut self, id: u64, method: &str) -> Result<Value, String> {
        self.send(&json!({"id": id, "method": method, "params": {}}));
        while let Ok(line) = self.lines.recv().await {
            if let Ok(mut message) = serde_json::from_str::<Value>(&line)
                && message["id"] == id
                && message["method"].is_null()
            {
                return match text(&message["error"]["message"]) {
                    Some(error) => Err(error),
                    None => Ok(message["result"].take()),
                };
            }
        }
        Err(self.failure())
    }

    /// What a program that ended without an answer said about it.
    fn failure(&mut self) -> String {
        let mut said = Vec::new();
        let read = self
            .errors
            .seek(SeekFrom::Start(0))
            .and_then(|_| self.errors.read_to_end(&mut said));
        let said = String::from_utf8_lossy(&said);
        let last = said.lines().rfind(|line| !line.trim().is_empty());
        match (read, last) {
            (Ok(_), Some(line)) => line.trim().to_owned(),
            (Err(error), _) => error.to_string(),
            // Nobody hears of one that was stopped because the app quits.
            (Ok(_), None) => take(self.id).map_or_else(String::new, |program| {
                program
                    .finish()
                    .map_or_else(|error| error.to_string(), |status| status.to_string())
            }),
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if let Some(program) = take(self.id) {
            let _ = program.stop();
        }
    }
}

fn greet_codex(process: &Process) {
    let client = json!({"name": "synckhub", "version": env!("CARGO_PKG_VERSION")});
    process
        .send(&json!({"id": INITIALIZE, "method": "initialize", "params": {"clientInfo": client}}));
    process.send(&json!({"method": "initialized"}));
}

fn listed(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn claude_models(models: &Value) -> Vec<Model> {
    // The program's own choice is listed as a model that stands for another.
    let own = |model: &&Value| model["value"] == "default";
    let default = listed(models)
        .find(own)
        .and_then(|model| text(&model["resolvedModel"]));
    listed(models)
        .filter(|model| !own(model))
        .filter_map(|model| {
            let resolved = text(&model["resolvedModel"]);
            let level = |id: &Value| {
                let id = text(id)?;
                Some(Level {
                    name: id.clone(),
                    id,
                    detail: String::new(),
                })
            };
            let fast = (model["supportsFastMode"] == true).then(|| Level {
                id: "fast".to_owned(),
                name: "fast".to_owned(),
                detail: String::new(),
            });
            Some(Model {
                id: text(&model["value"])?,
                name: text(&model["displayName"])?,
                detail: text(&model["description"]).unwrap_or_default(),
                default: resolved.is_some() && resolved == default,
                // "opus" stands for the latest one, whatever the program
                // itself shows first. An earlier one goes by its own id.
                earlier: model["overflow"] == true && model["value"] == model["resolvedModel"],
                efforts: listed(&model["supportedEffortLevels"])
                    .filter_map(level)
                    .collect(),
                effort: None,
                speeds: fast.into_iter().collect(),
            })
        })
        .collect()
}

/// `settings` are the user's own, which decide for the program.
fn codex_models(models: &Value, settings: &Value) -> Vec<Model> {
    let set = text(&settings["model"]);
    let levels = |levels: &Value, id: &str, name: &str| {
        let level = |level: &Value| {
            Some(Level {
                id: text(&level[id])?,
                name: text(&level[name])?,
                detail: text(&level["description"]).unwrap_or_default(),
            })
        };
        listed(levels).filter_map(level).collect::<Vec<_>>()
    };
    listed(models)
        .filter(|model| model["hidden"] != true)
        .filter_map(|model| {
            let id = text(&model["id"])?;
            let efforts = levels(
                &model["supportedReasoningEfforts"],
                "reasoningEffort",
                "reasoningEffort",
            );
            let effort = text(&settings["model_reasoning_effort"])
                .filter(|set| efforts.iter().any(|level| level.id == *set))
                .or_else(|| text(&model["defaultReasoningEffort"]));
            Some(Model {
                name: text(&model["displayName"])?,
                detail: text(&model["description"]).unwrap_or_default(),
                default: match &set {
                    Some(set) => id == *set,
                    None => model["isDefault"] == true,
                },
                earlier: false,
                efforts,
                effort,
                speeds: levels(&model["serviceTiers"], "id", "name"),
                id,
            })
        })
        .collect()
}

/// What an assistant does between the parts of its answer.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum Action {
    Read,
    Find(String),
    Replace {
        old: String,
        new: String,
    },
    /// Add to the document so many words.
    Write {
        words: usize,
    },
    /// Give a setting of the document another value.
    Set,
    /// Look at a part of a workbook with its results.
    Show(String),
    /// So many changes of a workbook at once.
    Change {
        count: usize,
    },
    Comment,
    /// Move, turn, add or remove pages.
    Pages,
    /// Add, rename, move or delete a whole part of what is open.
    Part {
        change: String,
        name: String,
    },
    /// Get the questions of a workbook that wait for an answer.
    Ask,
    Check,
    Query,
    /// See what is on the screen.
    Look,
    /// Show a place or a panel.
    Open,
    /// Change how the screen looks.
    Adjust,
    SearchWeb(String),
    ReadPage(String),
}

impl Action {
    pub fn edits(&self) -> bool {
        matches!(
            self,
            Self::Replace { .. }
                | Self::Write { .. }
                | Self::Set
                | Self::Change { .. }
                | Self::Comment
                | Self::Pages
                | Self::Part { .. }
        )
    }

    /// One of the tools of a folio.
    pub fn of_tool(name: &str, arguments: &Value) -> Option<Self> {
        let argument = |name: &str| arguments[name].as_str().unwrap_or_default().to_owned();
        Some(match name {
            "read" => Self::Read,
            "show" if argument("name").is_empty() => Self::Read,
            "show" => Self::Show(argument("name")),
            "ask" => Self::Ask,
            "check" => Self::Check,
            "query" => Self::Query,
            "look" => Self::Look,
            "open" => Self::Open,
            "adjust" => Self::Adjust,
            "edit" if !arguments["changes"].is_null() => Self::Change {
                count: arguments["changes"].as_array().map_or(1, Vec::len),
            },
            "find" => Self::Find(argument("text")),
            "edit" => {
                let (old, new) = (argument("old_text"), argument("new_text"));
                if old.is_empty() {
                    let words = new.split_whitespace().count();
                    Self::Write { words }
                } else {
                    Self::Replace { old, new }
                }
            }
            "set" => Self::Set,
            "parts" => Self::Part {
                change: argument("action"),
                name: argument("name"),
            },
            _ => return None,
        })
    }

    fn of_claude(name: &str, arguments: &Value, own: ActionOf) -> Option<Self> {
        let argument = |name: &str| arguments[name].as_str().unwrap_or_default().to_owned();
        match name {
            "WebSearch" => Some(Self::SearchWeb(argument("query"))),
            "WebFetch" => Some(Self::ReadPage(argument("url"))),
            _ => own(name.strip_prefix(TOOL)?, arguments),
        }
    }

    fn of_codex(item: &Value, own: ActionOf) -> Option<Self> {
        match item["type"].as_str()? {
            "mcpToolCall" if item["server"] == SERVER => {
                own(item["tool"].as_str()?, &item["arguments"])
            }
            "webSearch" => Some(match text(&item["action"]["url"]) {
                Some(url) => Self::ReadPage(url),
                None => Self::SearchWeb(item["query"].as_str().unwrap_or_default().to_owned()),
            }),
            _ => None,
        }
    }
}

/// A part of the answer, as it arrives.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// More of what the assistant says.
    Say(String),
    /// More of what it thinks.
    Think(String),
    /// A step began, or there is more to say about it.
    Step { id: String, action: Action },
    StepDone {
        id: String,
        /// Why it failed, if it did.
        problem: Option<String>,
    },
    /// It has read the message with this id.
    Heard(String),
}

/// One request being answered. Dropping it stops the assistant and deletes the
/// folder.
pub struct Turn {
    process: Process,
    folder: PathBuf,
    stream: Stream,
    messages: Receiver<Message>,
    complete: bool,
}

/// How far each program's own protocol has come.
enum Stream {
    Claude {
        /// The id and the input so far of an edit that is still arriving.
        arriving: Option<(String, String)>,
        action: ActionOf,
    },
    Codex(Box<Codex>),
}

enum Arrived {
    Line(String),
    Message(Message),
    End,
}

impl Turn {
    /// Where the files are that the assistant works on.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// All that has arrived since the last time, or `None` once the assistant
    /// has finished and its edits are in the folder.
    pub async fn next(&mut self) -> Result<Option<Vec<Event>>, Problem> {
        let mut events = Vec::new();
        while !self.complete {
            let line = async {
                let line = self.process.lines.recv().await;
                line.map_or(Arrived::End, Arrived::Line)
            };
            let message = async {
                match self.messages.recv().await {
                    Ok(message) => Arrived::Message(message),
                    // Nobody has more to say.
                    Err(_) => pending().await,
                }
            };
            match or(line, message).await {
                Arrived::Line(line) => self.take(&line, &mut events)?,
                Arrived::Message(message) => self.pass_on(message),
                Arrived::End => return Err(self.process.failure().into()),
            }
            while let Ok(line) = self.process.lines.try_recv() {
                self.take(&line, &mut events)?;
            }
            if !events.is_empty() {
                return Ok(Some(events));
            }
        }
        Ok(None)
    }

    /// Give the assistant a message. It reads it between two steps. One that
    /// comes too late for that is never heard.
    fn pass_on(&mut self, message: Message) {
        match &mut self.stream {
            Stream::Claude { .. } => self.process.send(&json!({
                "type": "user",
                "uuid": message.id,
                "message": {"role": "user", "content": message.text},
            })),
            Stream::Codex(codex) => {
                if let Some(steer) = codex.steer(message) {
                    self.process.send(&steer);
                }
            }
        }
    }

    fn take(&mut self, line: &str, events: &mut Vec<Event>) -> Result<(), Problem> {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return Ok(());
        };
        match &mut self.stream {
            Stream::Claude { arriving, action } => {
                self.complete |= claude_message(&message, arriving, *action, events)?;
            }
            Stream::Codex(codex) => {
                let (replies, complete) = codex.take(&message, events)?;
                for reply in &replies {
                    self.process.send(reply);
                }
                self.complete |= complete;
            }
        }
        Ok(())
    }
}

/// A new paragraph, which the first one of an answer does without.
const PARAGRAPH: &str = "\n\n";

/// Take one of Claude's messages, and tell whether it was the last.
fn claude_message(
    message: &Value,
    arriving: &mut Option<(String, String)>,
    action: ActionOf,
    events: &mut Vec<Event>,
) -> Result<bool, Problem> {
    let blocks = || listed(&message["message"]["content"]);
    let id = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    match message["type"].as_str() {
        Some("stream_event") => {
            let event = &message["event"];
            let (block, delta) = (&event["content_block"], &event["delta"]);
            match (event["type"].as_str(), block["type"].as_str()) {
                (Some("content_block_start"), kind) => {
                    *arriving = None;
                    match kind {
                        Some("text") => events.push(Event::Say(PARAGRAPH.to_owned())),
                        Some("thinking") => events.push(Event::Think(PARAGRAPH.to_owned())),
                        Some("tool_use") if block["name"] == format!("{TOOL}edit") => {
                            *arriving = Some((id(&block["id"]), String::new()));
                        }
                        _ => {}
                    }
                }
                (Some("content_block_delta"), _) => {
                    if let Some(text) = delta["text"].as_str() {
                        events.push(Event::Say(text.to_owned()));
                    } else if let Some(text) = delta["thinking"].as_str()
                        && !text.is_empty()
                    {
                        events.push(Event::Think(text.to_owned()));
                    } else if let Some(more) = delta["partial_json"].as_str()
                        && let Some((id, input)) = arriving
                    {
                        input.push_str(more);
                        if let Some(words) = words_so_far(input) {
                            events.push(Event::Step {
                                id: id.clone(),
                                action: Action::Write { words },
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        // The account may still say that it is signed in.
        Some("assistant") if message["error"] == "authentication_failed" => {
            return Err(Problem::SignedOut);
        }
        Some("assistant") => events.extend(blocks().filter_map(|block| {
            Some(Event::Step {
                action: Action::of_claude(block["name"].as_str()?, &block["input"], action)?,
                id: id(&block["id"]),
            })
        })),
        Some("user") if message["isReplay"] == true => {
            events.push(Event::Heard(id(&message["uuid"])));
        }
        Some("user") => events.extend(blocks().filter(|block| block["type"] == "tool_result").map(
            |block| Event::StepDone {
                id: id(&block["tool_use_id"]),
                problem: (block["is_error"] == true).then(|| content(&block["content"])),
            },
        )),
        Some("result") if message["is_error"] == false => return Ok(true),
        Some("result") => {
            let detail = text(&message["result"]);
            return Err(detail
                .unwrap_or_else(|| message["subtype"].to_string())
                .into());
        }
        _ => {}
    }
    Ok(false)
}

/// How much new text an edit that is still arriving has, when it adds to the
/// document. That is the one step that can take minutes.
fn words_so_far(input: &str) -> Option<usize> {
    let rest = input.split_once("\"old_text\":")?.1.trim_start();
    let new = rest.strip_prefix("\"\"")?.split_once("\"new_text\":")?.1;
    let new = new.trim_start().strip_prefix('"')?.replace("\\n", " ");
    Some(new.split_whitespace().count())
}

/// A request to Codex: what each step of starting it sends, and where it is.
struct Codex {
    /// How it searches the web, as its settings say it.
    web: &'static str,
    thread: Value,
    server: Value,
    turn: Value,
    /// The ids of the thread and the turn, while there is one.
    at_work: Option<(Value, Value)>,
    /// Messages that came before the turn had started.
    early: Vec<Message>,
    action: ActionOf,
}

impl Codex {
    /// What sends a message to the turn at work, or later if none is yet.
    fn steer(&mut self, message: Message) -> Option<Value> {
        let Some((thread, turn)) = &self.at_work else {
            self.early.push(message);
            return None;
        };
        Some(json!({"id": STEER, "method": "turn/steer", "params": {
            "threadId": thread,
            "expectedTurnId": turn,
            "clientUserMessageId": message.id,
            "input": [{"type": "text", "text": message.text}],
        }}))
    }

    /// Take one of its messages. Returns what to answer, and whether it was the
    /// last.
    fn take(
        &mut self,
        message: &Value,
        events: &mut Vec<Event>,
    ) -> Result<(Vec<Value>, bool), String> {
        let params = &message["params"];
        let Some(method) = message["method"].as_str() else {
            // An answer to one of the app's own requests. A message that came too late
            // is refused.
            if !message["error"].is_null() && message["id"] != STEER {
                let error = &message["error"];
                return Err(text(&error["message"]).unwrap_or_else(|| error.to_string()));
            }
            let result = &message["result"];
            let reply = match message["id"].as_u64() {
                Some(SETTINGS) => {
                    // The user's own tool servers stay off; the names say which.
                    let mut servers = serde_json::Map::new();
                    for name in result["config"]["mcp_servers"]
                        .as_object()
                        .into_iter()
                        .flatten()
                    {
                        servers.insert(name.0.clone(), json!({"enabled": false}));
                    }
                    servers.insert(SERVER.to_owned(), self.server.clone());
                    self.thread["config"] = json!({
                        "web_search": self.web,
                        "project_doc_max_bytes": 0,
                        "mcp_servers": servers,
                    });
                    Some(json!({"id": THREAD, "method": "thread/start", "params": self.thread}))
                }
                Some(THREAD) => {
                    self.turn["threadId"] = result["thread"]["id"].clone();
                    Some(json!({"id": TURN, "method": "turn/start", "params": self.turn}))
                }
                _ => None,
            };
            return Ok((reply.into_iter().collect(), false));
        };
        if !message["id"].is_null() {
            // The app settles nothing for the program; it has all it may use.
            let refusal = json!({"code": -32601, "message": "Not available"});
            return Ok((vec![json!({"id": message["id"], "error": refusal})], false));
        }
        let item = &params["item"];
        let delta = || params["delta"].as_str().unwrap_or_default().to_owned();
        match method {
            "item/agentMessage/delta" => events.push(Event::Say(delta())),
            "item/reasoning/summaryTextDelta" => events.push(Event::Think(delta())),
            "item/reasoning/summaryPartAdded" => events.push(Event::Think(PARAGRAPH.to_owned())),
            "turn/started" => {
                self.at_work = Some((params["threadId"].clone(), params["turn"]["id"].clone()));
                let early = std::mem::take(&mut self.early);
                let steers = early.into_iter().filter_map(|message| self.steer(message));
                return Ok((steers.collect(), false));
            }
            "item/started" if item["type"] == "userMessage" => {
                events.extend(text(&item["clientId"]).map(Event::Heard));
            }
            "item/started" if item["type"] == "agentMessage" => {
                events.push(Event::Say(PARAGRAPH.to_owned()));
            }
            "item/started" | "item/completed" => {
                if let Some(action) = Action::of_codex(item, self.action) {
                    let id = item["id"].as_str().unwrap_or_default().to_owned();
                    events.push(Event::Step {
                        id: id.clone(),
                        action,
                    });
                    if method == "item/completed" {
                        let failed = item["status"] == "failed" || !item["error"].is_null();
                        let problem = failed.then(|| {
                            let error = text(&item["error"]["message"]);
                            error.unwrap_or_else(|| content(&item["result"]["content"]))
                        });
                        events.push(Event::StepDone { id, problem });
                    }
                }
            }
            // An `error` on its own is a warning, such as a lost connection that the
            // program tries again.
            "turn/completed" => {
                let turn = &params["turn"];
                if turn["status"] != "completed" {
                    let error = &turn["error"];
                    return Err(
                        text(&error["message"]).unwrap_or_else(|| turn["status"].to_string())
                    );
                }
                return Ok((Vec::new(), true));
            }
            _ => {}
        }
        Ok((Vec::new(), false))
    }
}

/// The text of what a tool answered, which is one text or a list of them.
fn content(value: &Value) -> String {
    let parts = listed(value).filter_map(|part| part["text"].as_str());
    let parts: Vec<_> = value.as_str().into_iter().chain(parts).collect();
    parts.join("\n")
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVED: Served = Served {
        names: &["read", "find", "edit", "set"],
        purpose: "You help someone with their document.",
        web: true,
        action: Action::of_tool,
    };

    fn said(text: &str) -> Event {
        Event::Say(text.into())
    }

    fn step(id: &str, action: Action) -> Event {
        let id = id.into();
        Event::Step { id, action }
    }

    fn done(id: &str, problem: Option<&str>) -> Event {
        let (id, problem) = (id.into(), problem.map(str::to_owned));
        Event::StepDone { id, problem }
    }

    #[test]
    fn claude_is_followed_as_it_thinks_works_and_writes() {
        let mut arriving = None;
        let mut events = Vec::new();
        for line in [
            r#"{"type":"system","subtype":"init"}"#,
            r#"{"type":"user","isReplay":true,"uuid":"u1","message":{"role":"user","content":"Hello"}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Law first"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"","estimated_tokens":50}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"CAQ"}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"Law first"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"WebSearch","input":{"query":"DGSFP"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"tool_use_id":"t1","type":"tool_result","content":"Links"}]}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t2","name":"mcp__document__edit","input":{}}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"old_text\": \"\""}}}"#,
            r##"{"type":"stream_event","event":{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":", \"new_text\": \"# Sale\\n1. Price"}}}"##,
            r##"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"mcp__document__edit","input":{"old_text":"","new_text":"# Sale\n1. Price is due"}}]}}"##,
            r#"{"type":"user","message":{"content":[{"tool_use_id":"t2","type":"tool_result","content":[{"type":"text","text":"Too long"}],"is_error":true}]}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Do"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ne."}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Done."}]}}"#,
        ] {
            let message = serde_json::from_str(line).unwrap();
            let last = claude_message(&message, &mut arriving, Action::of_tool, &mut events);
            assert_eq!(last, Ok(false), "{line}");
        }
        assert_eq!(
            events,
            [
                Event::Heard("u1".into()),
                Event::Think(PARAGRAPH.into()),
                Event::Think("Law first".into()),
                step("t1", Action::SearchWeb("DGSFP".into())),
                done("t1", None),
                step("t2", Action::Write { words: 4 }),
                step("t2", Action::Write { words: 6 }),
                done("t2", Some("Too long")),
                said(PARAGRAPH),
                said("Do"),
                said("ne."),
            ]
        );
        let mut end = |line| {
            let message = serde_json::from_str(line).unwrap();
            claude_message(&message, &mut arriving, Action::of_tool, &mut events)
        };
        assert_eq!(
            end(r#"{"type":"assistant","error":"authentication_failed","message":{"content":[]}}"#),
            Err(Problem::SignedOut)
        );
        assert_eq!(
            end(
                r#"{"type":"assistant","error":"billing_error","message":{"content":[{"type":"text","text":"Past due"}]}}"#
            ),
            Ok(false)
        );
        assert_eq!(
            end(
                r#"{"type":"result","subtype":"success","is_error":true,"result":"Past due","api_error_status":403}"#
            ),
            Err("Past due".to_owned().into())
        );
        assert_eq!(
            end(r#"{"type":"result","subtype":"success","is_error":false,"result":"Done."}"#),
            Ok(true)
        );
    }

    #[test]
    fn an_edit_that_changes_text_has_no_words_so_far() {
        assert_eq!(words_so_far(r#"{"old_text": "30"#), None);
        assert_eq!(
            words_so_far(r#"{"old_text":"30","new_text":"45 days"}"#),
            None
        );
        assert_eq!(words_so_far(r#"{"old_text":"","new_text":"#), None);
        assert_eq!(
            words_so_far(r#"{"old_text":"","new_text":"One tw"#),
            Some(2)
        );
    }

    #[test]
    fn codex_is_followed_and_kept_to_the_tools_of_folio() {
        let mut codex = Codex {
            web: "cached",
            thread: json!({"cwd": "/tmp/work", "sandbox": "read-only"}),
            server: json!({"command": "folio"}),
            turn: json!({"input": [{"type": "text", "text": "Hello"}]}),
            at_work: None,
            early: Vec::new(),
            action: Action::of_tool,
        };
        let message = |id: &str| Message {
            id: id.into(),
            text: "Shorter".into(),
        };
        // Nothing is at work yet to read it.
        assert_eq!(codex.steer(message("m1")), None);
        let mut events = Vec::new();
        let mut take = |line: &str| {
            let message = serde_json::from_str(line).unwrap();
            codex.take(&message, &mut events)
        };
        let (reply, _) = take(
            r#"{"id":4,"result":{"config":{"model":"x","mcp_servers":{"node_repl":{"command":"node"}}}}}"#,
        )
        .unwrap();
        let start = &reply[0];
        assert_eq!(start["method"], "thread/start");
        assert_eq!(start["params"]["sandbox"], "read-only");
        assert_eq!(
            start["params"]["config"]["mcp_servers"],
            json!({"node_repl": {"enabled": false}, "document": {"command": "folio"}})
        );
        let (reply, _) = take(r#"{"id":5,"result":{"thread":{"id":"t"}}}"#).unwrap();
        let turn = &reply[0];
        assert_eq!(turn["method"], "turn/start");
        assert_eq!(turn["params"]["threadId"], "t");
        assert_eq!(turn["params"]["input"][0]["text"], "Hello");
        let (refusal, _) =
            take(r#"{"id":0,"method":"item/fileChange/requestApproval","params":{}}"#).unwrap();
        assert_eq!(refusal[0]["error"]["code"], -32601);
        assert_eq!(
            take(r#"{"id":5,"error":{"code":-32600,"message":"No such model"}}"#),
            Err("No such model".into())
        );
        let (steers, _) =
            take(r#"{"method":"turn/started","params":{"threadId":"t","turn":{"id":"n"}}}"#)
                .unwrap();
        assert_eq!(steers.len(), 1);
        assert_eq!(steers[0]["method"], "turn/steer");
        assert_eq!(
            steers[0]["params"],
            json!({
                "threadId": "t",
                "expectedTurnId": "n",
                "clientUserMessageId": "m1",
                "input": [{"type": "text", "text": "Shorter"}],
            })
        );
        for line in [
            r#"{"id":7,"error":{"code":-32600,"message":"no active turn to steer"}}"#,
            r#"{"method":"item/started","params":{"item":{"type":"userMessage","id":"u","clientId":null}}}"#,
            r#"{"method":"item/started","params":{"item":{"type":"userMessage","id":"v","clientId":"m1"}}}"#,
            r#"{"method":"item/started","params":{"item":{"type":"agentMessage","id":"m","text":""}}}"#,
            r#"{"method":"item/agentMessage/delta","params":{"itemId":"m","delta":"I’ll"}}"#,
            r#"{"method":"item/completed","params":{"item":{"type":"agentMessage","id":"m","text":"I’ll"}}}"#,
            r#"{"method":"item/reasoning/summaryTextDelta","params":{"delta":"Hm"}}"#,
            r#"{"method":"item/started","params":{"item":{"type":"webSearch","id":"w","query":"","action":null}}}"#,
            r#"{"method":"item/completed","params":{"item":{"type":"webSearch","id":"w","query":"law","action":{"type":"search","query":"law"}}}}"#,
            r#"{"method":"item/started","params":{"item":{"type":"mcpToolCall","id":"e","server":"document","tool":"edit","status":"inProgress","arguments":{"old_text":"30","new_text":"45"},"error":null}}}"#,
            r#"{"method":"item/completed","params":{"item":{"type":"mcpToolCall","id":"e","server":"document","tool":"edit","status":"failed","arguments":{"old_text":"30","new_text":"45"},"result":{"content":[{"type":"text","text":"Not there"}]},"error":null}}}"#,
            r#"{"method":"error","params":{"error":{"message":"Reconnecting"},"willRetry":true}}"#,
        ] {
            assert_eq!(take(line), Ok((Vec::new(), false)), "{line}");
        }
        assert_eq!(
            take(
                r#"{"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"You've hit your usage limit."}}}}"#
            ),
            Err("You've hit your usage limit.".into())
        );
        assert_eq!(
            take(r#"{"method":"turn/completed","params":{"turn":{"status":"completed"}}}"#),
            Ok((Vec::new(), true))
        );
        let change = Action::Replace {
            old: "30".into(),
            new: "45".into(),
        };
        assert_eq!(
            events,
            [
                Event::Heard("m1".into()),
                said(PARAGRAPH),
                said("I’ll"),
                Event::Think("Hm".into()),
                step("w", Action::SearchWeb(String::new())),
                step("w", Action::SearchWeb("law".into())),
                done("w", None),
                step("e", change.clone()),
                step("e", change),
                done("e", Some("Not there")),
            ]
        );
    }

    #[test]
    fn the_programs_get_only_the_app_tools_for_their_folder() {
        let folder = Path::new("/tmp/Work \"1\"");
        let assistant = Assistant {
            provider: Provider::Claude,
            program: PathBuf::from("claude"),
            tools: PathBuf::from(r"C:\Program Files\Folio\folio.exe"),
        };
        let claude = assistant.claude_arguments(
            &Choice {
                model: Some("sonnet".into()),
                effort: Some("high".into()),
                speed: Some("fast".into()),
            },
            folder,
            SERVED,
        );
        assert!(claude.contains(&"--tools=WebSearch,WebFetch".to_owned()));
        assert!(claude.contains(&"--strict-mcp-config".to_owned()));
        assert!(claude.contains(&"--model=sonnet".to_owned()));
        assert!(claude.contains(&"--effort=high".to_owned()));
        let given = |arguments: &[String], name: &str| {
            let value = arguments.iter().find_map(|given| given.strip_prefix(name));
            value.map(str::to_owned)
        };
        let tools = ["read", "find", "edit", "set"].map(|name| format!("mcp__document__{name}"));
        assert_eq!(
            given(&claude, "--allowed-tools=").unwrap(),
            format!("WebSearch,WebFetch,{}", tools.join(","))
        );
        let settings = |arguments: &[String]| {
            serde_json::from_str::<Value>(&given(arguments, "--settings=").unwrap()).unwrap()
        };
        assert_eq!(settings(&claude)["fastMode"], true);
        let config = given(&claude, "--mcp-config=").unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&config).unwrap()["mcpServers"]["document"],
            json!({
                "type": "stdio",
                "command": r"C:\Program Files\Folio\folio.exe",
                "args": ["--assistant-tools", "/tmp/Work \"1\""],
            })
        );
        let alone = Served {
            web: false,
            ..SERVED
        };
        let alone = assistant.claude_arguments(&Choice::default(), folder, alone);
        assert!(alone.contains(&"--tools=".to_owned()));
        assert_eq!(given(&alone, "--allowed-tools=").unwrap(), tools.join(","));
        let default = assistant.claude_arguments(&Choice::default(), folder, SERVED);
        assert_eq!(given(&default, "--model="), None);
        assert_eq!(given(&default, "--effort="), None);
        assert_eq!(settings(&default), json!({"showThinkingSummaries": true}));
        for disabled in ["shell_tool", "unified_exec"] {
            assert!(CODEX.contains(&&*format!("--disable={disabled}")));
        }
    }

    fn level(id: &str, name: &str, detail: &str) -> Level {
        Level {
            id: id.into(),
            name: name.into(),
            detail: detail.into(),
        }
    }

    #[test]
    fn what_a_program_offers_is_what_can_be_chosen() {
        let claude = claude_models(&json!([
            {"value": "default", "resolvedModel": "claude-opus-5-5", "displayName": "Default (recommended)"},
            {"value": "opus", "resolvedModel": "claude-opus-5-5", "displayName": "Opus 5.5",
             "description": "Complex tasks", "supportsFastMode": true, "overflow": true,
             "supportedEffortLevels": ["low", "xhigh"]},
            {"value": "haiku", "resolvedModel": "claude-haiku-5-5", "displayName": "Haiku 5.5"},
            {"value": "claude-opus-5", "resolvedModel": "claude-opus-5", "displayName": "Opus 5",
             "overflow": true, "supportedEffortLevels": ["low"]},
        ]));
        let opus = Model {
            id: "opus".into(),
            name: "Opus 5.5".into(),
            detail: "Complex tasks".into(),
            default: true,
            earlier: false,
            efforts: vec![level("low", "low", ""), level("xhigh", "xhigh", "")],
            effort: None,
            speeds: vec![level("fast", "fast", "")],
        };
        assert_eq!(claude[0], opus);
        assert_eq!(claude.len(), 3);
        assert!(claude[2].earlier && !claude[2].default);

        let choice = |model: &str| Choice {
            model: Some(model.into()),
            effort: Some("xhigh".into()),
            speed: Some("fast".into()),
        };
        assert_eq!(choice("opus").offered(&claude), choice("opus"));
        // A model that cannot do what was chosen does what it can.
        assert_eq!(
            choice("claude-opus-5").offered(&claude),
            Choice {
                model: Some("claude-opus-5".into()),
                ..Choice::default()
            }
        );
        // One the program no longer lists gives way to the program's own.
        assert_eq!(
            choice("retired").offered(&claude),
            Choice {
                model: None,
                ..choice("opus")
            }
        );
        assert_eq!(choice("opus").offered(&[]), Choice::default());

        let codex = json!([
            {"id": "gpt-6.3-astra", "displayName": "GPT-6.3-Astra", "description": "Frontier",
             "hidden": false, "isDefault": true, "defaultReasoningEffort": "low",
             "supportedReasoningEfforts": [
                 {"reasoningEffort": "low", "description": "Fast"},
                 {"reasoningEffort": "ultra", "description": "Delegates"}],
             "serviceTiers": [{"id": "priority", "name": "Fast", "description": "2x speed"}]},
            {"id": "gpt-6.2-sol", "displayName": "GPT-6.2-Sol", "hidden": false,
             "defaultReasoningEffort": "high"},
            {"id": "internal", "displayName": "Internal", "hidden": true},
        ]);
        let models = codex_models(&codex, &Value::Null);
        assert_eq!(models.len(), 2);
        assert_eq!(
            models[0],
            Model {
                id: "gpt-6.3-astra".into(),
                name: "GPT-6.3-Astra".into(),
                detail: "Frontier".into(),
                default: true,
                earlier: false,
                efforts: vec![
                    level("low", "low", "Fast"),
                    level("ultra", "ultra", "Delegates")
                ],
                effort: Some("low".into()),
                speeds: vec![level("priority", "Fast", "2x speed")],
            }
        );
        // The user's own settings decide what the default is.
        let settings = json!({"model": "gpt-6.2-sol", "model_reasoning_effort": "ultra"});
        let models = codex_models(&codex, &settings);
        assert!(models[1].default && !models[0].default);
        assert_eq!(models[0].effort.as_deref(), Some("ultra"));
        assert_eq!(models[1].effort.as_deref(), Some("high"));
        assert!(codex_models(&Value::Null, &Value::Null).is_empty());
    }

    #[cfg(unix)]
    mod programs {
        use super::*;
        use futures_lite::future::block_on;
        use std::{os::unix::fs::PermissionsExt as _, time::Duration};

        fn assistant(provider: Provider, folder: &Path, script: &str) -> Assistant {
            let program = folder.join("assistant");
            fs::write(&program, format!("#!/bin/sh\n{script}")).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            Assistant {
                provider,
                program,
                tools: PathBuf::from("/Applications/Folio.app/Contents/MacOS/folio"),
            }
        }

        fn folder() -> TempDir {
            tempfile::tempdir().unwrap()
        }

        /// Ask with nothing more to say.
        fn ask(assistant: &Assistant, prompt: &str) -> Turn {
            let (_, messages) = async_channel::unbounded();
            let choice = Choice::default();
            assistant
                .ask(prompt.into(), &choice, folder(), messages, SERVED)
                .unwrap()
        }

        async fn all(turn: &mut Turn) -> Result<Vec<Event>, Problem> {
            let mut all = Vec::new();
            while let Some(events) = turn.next().await? {
                all.extend(events);
            }
            Ok(all)
        }

        fn delta(text: &str) -> String {
            format!(
                r#"echo '{{"type":"stream_event","event":{{"type":"content_block_delta","delta":{{"type":"text_delta","text":"{text}"}}}}}}'"#
            )
        }

        #[test]
        fn a_request_edits_its_folder_and_ends() {
            block_on(async {
                let dir = tempfile::tempdir().unwrap();
                // What still runs after the answer is not waited for.
                let script = format!(
                    "{}\nread -r prompt; printf '%s' \"$prompt\" > prompt.txt\n{}\necho '{{\"type\":\"result\",\"is_error\":false}}'\nsleep 60",
                    delta("First"),
                    delta("Second")
                );
                let assistant = assistant(Provider::Claude, dir.path(), &script);
                // More than a pipe holds, so the prompt and the answer overlap.
                let prompt = "Make clause 4 mutual.\n".repeat(20_000);
                let mut turn = ask(&assistant, &prompt);
                assert_eq!(
                    all(&mut turn).await,
                    Ok(vec![said("First"), said("Second")])
                );
                let sent = fs::read_to_string(turn.folder().join("prompt.txt")).unwrap();
                let sent = serde_json::from_str::<Value>(&sent).unwrap();
                assert_eq!(sent["message"]["content"], prompt);
            });
        }

        #[test]
        fn a_message_reaches_claude_while_it_works() {
            block_on(async {
                let dir = tempfile::tempdir().unwrap();
                let script = format!(
                    "read -r a\n{}\nread -r b; printf '%s' \"$b\" > message.txt\n{}\necho '{{\"type\":\"result\",\"is_error\":false}}'",
                    delta("First"),
                    r#"echo '{"type":"user","isReplay":true,"uuid":"m1","message":{"content":"Shorter"}}'"#,
                );
                let claude = assistant(Provider::Claude, dir.path(), &script);
                let (say, messages) = async_channel::unbounded();
                let mut turn = claude
                    .ask(
                        "Hello".into(),
                        &Choice::default(),
                        folder(),
                        messages,
                        SERVED,
                    )
                    .unwrap();
                assert_eq!(turn.next().await, Ok(Some(vec![said("First")])));
                let message = Message {
                    id: "m1".into(),
                    text: "Shorter".into(),
                };
                say.try_send(message).unwrap();
                assert_eq!(all(&mut turn).await, Ok(vec![Event::Heard("m1".into())]));
                let sent = fs::read_to_string(turn.folder().join("message.txt")).unwrap();
                let sent = serde_json::from_str::<Value>(&sent).unwrap();
                assert_eq!(sent["uuid"], "m1");
                assert_eq!(sent["message"]["content"], "Shorter");
            });
        }

        #[test]
        fn codex_is_asked_in_its_own_conversation() {
            block_on(async {
                let dir = tempfile::tempdir().unwrap();
                let script = r#"read -r a; read -r b; read -r c
echo '{"id":1,"result":{}}'
echo '{"id":4,"result":{"config":{}}}'
read -r thread; printf '%s' "$thread" > thread.txt
echo '{"id":5,"result":{"thread":{"id":"t"}}}'
read -r turn; printf '%s' "$turn" > turn.txt
echo '{"method":"item/agentMessage/delta","params":{"delta":"Hello"}}'
echo '{"method":"turn/completed","params":{"turn":{"status":"completed"}}}'
cat"#;
                let codex = assistant(Provider::ChatGpt, dir.path(), script);
                let choice = Choice {
                    model: Some("gpt-6.2-sol".into()),
                    effort: Some("high".into()),
                    speed: Some("priority".into()),
                };
                let (_, messages) = async_channel::unbounded();
                let mut turn = codex
                    .ask("Two\nlines".into(), &choice, folder(), messages, SERVED)
                    .unwrap();
                assert_eq!(all(&mut turn).await, Ok(vec![said("Hello")]));
                let sent = |name: &str| -> Value {
                    let line = fs::read_to_string(turn.folder().join(name)).unwrap();
                    serde_json::from_str(&line).unwrap()
                };
                let thread = &sent("thread.txt")["params"];
                assert_eq!(thread["model"], "gpt-6.2-sol");
                assert_eq!(thread["sandbox"], "read-only");
                assert_eq!(
                    thread["config"]["mcp_servers"]["document"]["args"][0],
                    "--assistant-tools"
                );
                let turn = &sent("turn.txt")["params"];
                assert_eq!(turn["input"][0]["text"], "Two\nlines");
                assert_eq!(turn["effort"], "high");
                assert_eq!(turn["serviceTier"], "priority");
            });
        }

        #[test]
        fn a_program_that_gives_up_says_why() {
            block_on(async {
                let dir = tempfile::tempdir().unwrap();
                let script = "echo 'unknown option --json' >&2; echo >&2; exit 2";
                let failing = assistant(Provider::ChatGpt, dir.path(), script);
                let mut turn = ask(&failing, "Hello");
                assert_eq!(
                    turn.next().await,
                    Err(Problem::Failed("unknown option --json".into()))
                );
                assert_eq!(
                    failing.account().await,
                    Err(Problem::Failed("unknown option --json".into()))
                );
                let silent = assistant(Provider::Claude, dir.path(), "exit 3");
                let mut turn = ask(&silent, "Hello");
                assert!(
                    matches!(turn.next().await, Err(Problem::Failed(status)) if status.contains('3'))
                );
            });
        }

        #[test]
        fn stopping_also_stops_what_the_program_started() {
            block_on(async {
                let dir = tempfile::tempdir().unwrap();
                let late = dir.path().join("late.txt");
                let script = format!(
                    "(sleep 1; echo late > '{}') &\n{}\nwait",
                    late.display(),
                    delta("Working")
                );
                let assistant = assistant(Provider::Claude, dir.path(), &script);
                let mut turn = ask(&assistant, "Hello");
                assert_eq!(turn.next().await, Ok(Some(vec![said("Working")])));
                let folder = turn.folder().to_owned();
                assert!(folder.exists());
                drop(turn);
                assert!(!folder.exists());
                thread::sleep(Duration::from_millis(1300));
                assert!(!late.exists());
            });
        }

        #[test]
        fn the_account_and_its_models_come_from_the_program() {
            block_on(async {
                let dir = tempfile::tempdir().unwrap();
                let account = Account {
                    email: Some("me@example.com".into()),
                    plan: Some("plus".into()),
                };
                let model = Model {
                    id: "best".into(),
                    name: "Best".into(),
                    effort: Some("high".into()),
                    ..Model::default()
                };
                let claude = assistant(
                    Provider::Claude,
                    dir.path(),
                    r#"if [ "$1" = auth ]; then
echo '{"loggedIn": true,'; echo '"email": "me@example.com", "subscriptionType": "plus"}'
else
read -r a; echo '{"type":"control_response","response":{"response":{"models":[{"value":"best","displayName":"Best"}]}}}'
read -r b; echo '{"type":"control_response","response":{"response":{}}}'
read -r c; echo '{"type":"control_response","response":{"response":{"applied":{"effort":"high"}}}}'; cat
fi"#,
                );
                assert_eq!(
                    claude.account().await,
                    Ok((account.clone(), vec![model.clone()]))
                );
                // One that lists no models still answers.
                let claude = assistant(
                    Provider::Claude,
                    dir.path(),
                    r#"echo '{"loggedIn": true, "email": "me@example.com", "subscriptionType": "plus"}'"#,
                );
                assert_eq!(claude.account().await, Ok((account.clone(), vec![])));
                let claude = assistant(
                    Provider::Claude,
                    dir.path(),
                    r#"echo '{"loggedIn": false}'; exit 1"#,
                );
                assert_eq!(claude.account().await, Err(Problem::SignedOut));
                let codex = assistant(
                    Provider::ChatGpt,
                    dir.path(),
                    r#"read -r a; echo '{"id":1,"result":{}}'; read -r b; read -r c
echo '{"method":"notice"}'
echo '{"id":2,"result":{"account":{"type":"chatgpt","email":"me@example.com","planType":"plus"}}}'
read -r d; echo '{"method":"notice"}'
echo '{"id":3,"result":{"data":[{"id":"best","displayName":"Best","hidden":false,"defaultReasoningEffort":"high"}]}}'
read -r e; echo '{"id":4,"result":{"config":{}}}'
cat"#,
                );
                assert_eq!(codex.account().await, Ok((account, vec![model])));
                let codex = assistant(
                    Provider::ChatGpt,
                    dir.path(),
                    r#"read -r a; read -r b; read -r c; echo '{"id":2,"result":{"account":null}}'"#,
                );
                assert_eq!(codex.account().await, Err(Problem::SignedOut));
            });
        }
    }
}
