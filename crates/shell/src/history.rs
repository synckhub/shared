//! Local history of one on-disk document, using the repository's CLI.
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Repository {
    Git,
    Synck,
}

pub struct Listing {
    pub repository: Option<Repository>,
    pub uncommitted: bool,
    pub versions: Vec<Version>,
}

pub struct Version {
    pub revision: Revision,
    pub author: String,
    pub time: DateTime<Utc>,
    pub message: String,
    pub checkpoint: Option<Checkpoint>,
}

#[derive(Clone)]
pub enum Revision {
    Git { commit: String, path: OsString },
    Synck { sequence: u64, blob: String },
}

#[derive(Deserialize)]
pub struct Checkpoint {
    source_item_seq: u64,
    pub label: String,
    pub description: Option<String>,
    kind: CheckpointKind,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
enum CheckpointKind {
    Minor,
    Major,
}

impl Checkpoint {
    pub fn major(&self) -> bool {
        self.kind == CheckpointKind::Major
    }
}

struct File<'a> {
    directory: &'a Path,
    name: &'a OsStr,
}

impl<'a> File<'a> {
    fn new(path: &'a Path) -> io::Result<Self> {
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let directory = path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        Ok(Self { directory, name })
    }

    fn git(&self) -> Command {
        git_command(self.directory)
    }

    fn synck(&self) -> Command {
        command("synck", self.directory)
    }
}

fn command(program: &str, directory: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(directory).env("LC_ALL", "C");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

fn git_command(directory: &Path) -> Command {
    let mut command = command("git", directory);
    command
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "maintenance.auto=false",
        ]);
    command
}

pub fn git_show(directory: &Path, object: &OsStr) -> io::Result<Output> {
    git_command(directory).arg("show").arg(object).output()
}

#[derive(Debug)]
pub enum HistoryError {
    GitResponse,
    SynckResponse(Option<serde_json::Error>),
    CommandFailed(Option<i32>),
    VersionChanged,
}

impl std::fmt::Display for HistoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GitResponse => f.write_str("Invalid Git response."),
            Self::SynckResponse(Some(error)) => write!(f, "Invalid Synck response: {error}"),
            Self::SynckResponse(None) => f.write_str("Invalid Synck response."),
            Self::CommandFailed(Some(code)) => write!(f, "Command exited with status {code}."),
            Self::CommandFailed(None) => f.write_str("Command failed."),
            Self::VersionChanged => f.write_str("This version has changed."),
        }
    }
}

impl std::error::Error for HistoryError {}

fn command_error(output: &Output) -> io::Error {
    let message = String::from_utf8_lossy(&output.stderr);
    if message.trim().is_empty() {
        io::Error::other(HistoryError::CommandFailed(output.status.code()))
    } else {
        io::Error::other(message.trim().to_owned())
    }
}

fn git_output(command: &mut Command) -> io::Result<Vec<u8>> {
    let output = command.output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(command_error(&output))
    }
}

#[derive(Deserialize)]
struct SynckFailure {
    error: SynckError,
}

#[derive(Deserialize)]
struct SynckError {
    kind: String,
    message: String,
}

fn synck_json<T: serde::de::DeserializeOwned>(
    command: &mut Command,
    absent: impl FnOnce(&SynckError) -> bool,
) -> io::Result<Option<T>> {
    let output = command.output()?;
    if output.status.success() {
        return serde_json::from_slice(&output.stdout)
            .map(Some)
            .map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    HistoryError::SynckResponse(Some(error)),
                )
            });
    }
    let failure = serde_json::from_slice::<SynckFailure>(&output.stderr)
        .or_else(|_| serde_json::from_slice(&output.stdout));
    match failure {
        Ok(failure) if absent(&failure.error) => Ok(None),
        Ok(failure) => Err(io::Error::other(failure.error.message)),
        Err(_) => Err(command_error(&output)),
    }
}

fn synck_required<T: serde::de::DeserializeOwned>(command: &mut Command) -> io::Result<T> {
    synck_json(command, |_| false)?.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            HistoryError::SynckResponse(None),
        )
    })
}

#[derive(Deserialize)]
struct SynckInfo {
    root: PathBuf,
}

pub fn list(path: &Path) -> io::Result<Listing> {
    let file = File::new(path)?;
    let canonical_directory = dunce::canonicalize(file.directory)?;
    match synck_json::<SynckInfo>(file.synck().args(["info", "--json"]), |error| {
        error.kind == "INVALID" && error.message == "not inside a Synck repository"
    }) {
        Ok(Some(info)) => return synck_list(&file, &canonical_directory, info),
        Ok(None) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    match file
        .git()
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
    {
        Ok(output) if output.status.success() && output.stdout.trim_ascii() == b"true" => {
            return git_list(&file);
        }
        Ok(output)
            if output.status.success()
                || String::from_utf8_lossy(&output.stderr).contains("not a git repository") => {}
        Ok(output) => return Err(command_error(&output)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    Ok(Listing {
        repository: None,
        uncommitted: false,
        versions: Vec::new(),
    })
}

const GIT_LOG: &[&str] = &[
    "log",
    "--follow",
    "-M",
    "--root",
    "--no-relative",
    "--no-show-signature",
    "--no-decorate",
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--format=%H%x00%at%x00%an%x00%s",
    "--name-status",
    "-z",
    "--",
];

fn git_list(file: &File<'_>) -> io::Result<Listing> {
    let state = git_output(
        file.git()
            .args([
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--ignore-submodules=all",
                "--",
            ])
            .arg(file.name),
    )?;
    let head = file
        .git()
        .args(["rev-parse", "--verify", "--quiet", "HEAD"])
        .output()?;
    let versions = if head.status.success() {
        parse_git_log(&git_output(file.git().args(GIT_LOG).arg(file.name))?)?
    } else if head.status.code() == Some(1) {
        Vec::new()
    } else {
        return Err(command_error(&head));
    };
    Ok(Listing {
        repository: Some(Repository::Git),
        uncommitted: !state.is_empty(),
        versions,
    })
}

fn parse_git_log(bytes: &[u8]) -> io::Result<Vec<Version>> {
    let mut fields = bytes
        .strip_suffix(b"\0")
        .unwrap_or(bytes)
        .split(|&byte| byte == 0)
        .filter(|_| !bytes.is_empty());
    let mut versions = Vec::new();
    while let Some(commit) = fields.next() {
        let mut next = || fields.next().ok_or_else(invalid_output);
        let commit = std::str::from_utf8(commit)
            .map_err(io::Error::other)?
            .to_owned();
        if !matches!(commit.len(), 40 | 64) || !commit.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(invalid_output());
        }
        let time = std::str::from_utf8(next()?)
            .ok()
            .and_then(|time| time.parse().ok())
            .and_then(|seconds| DateTime::from_timestamp(seconds, 0))
            .ok_or_else(invalid_output)?;
        let author = String::from_utf8_lossy(next()?).into_owned();
        let message = String::from_utf8_lossy(next()?).into_owned();
        let status = next()?.strip_prefix(b"\n").ok_or_else(invalid_output)?;
        let mut path = next()?;
        if matches!(status.first(), Some(b'R' | b'C')) {
            // The renamed file's path in this commit is the destination.
            path = next()?;
        }
        if status != b"D" {
            versions.push(Version {
                revision: Revision::Git {
                    commit,
                    path: git_path(path)?,
                },
                time,
                author,
                message,
                checkpoint: None,
            });
        }
    }
    Ok(versions)
}

fn git_path(bytes: &[u8]) -> io::Result<OsString> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt as _;
        Ok(OsStr::from_bytes(bytes).to_owned())
    }
    #[cfg(not(target_os = "macos"))]
    {
        String::from_utf8(bytes.to_vec())
            .map(Into::into)
            .map_err(io::Error::other)
    }
}

fn invalid_output() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, HistoryError::GitResponse)
}

#[derive(Deserialize)]
struct SynckStatus {
    changes: Vec<SynckChange>,
}

#[derive(Deserialize)]
struct SynckChange {
    path: PathBuf,
    source_path: Option<PathBuf>,
}

#[derive(Deserialize)]
struct SynckVersions<T> {
    versions: Vec<T>,
}

#[derive(Deserialize)]
struct SynckVersion {
    item_seq: u64,
    commit_id: String,
    blob_id: String,
    created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
struct SynckLog {
    commits: Vec<SynckCommit>,
}

#[derive(Deserialize)]
struct SynckShow {
    commit: SynckCommit,
}

#[derive(Deserialize)]
struct SynckCommit {
    commit_id: String,
    author: String,
    message: String,
}

fn synck_list(file: &File<'_>, directory: &Path, info: SynckInfo) -> io::Result<Listing> {
    let root = dunce::canonicalize(info.root)?;
    let relative = directory
        .strip_prefix(root)
        .map_err(io::Error::other)?
        .join(file.name);
    let status: SynckStatus = synck_required(file.synck().args(["status", "--json"]))?;
    let uncommitted = status
        .changes
        .iter()
        .any(|change| change.path == relative || change.source_path.as_ref() == Some(&relative));
    let content = synck_json::<SynckVersions<SynckVersion>>(
        file.synck()
            .args(["versions", "--json", "--"])
            .arg(file.name),
        |error| {
            error.kind == "INVALID"
                && error
                    .message
                    .starts_with("path is not a tracked live file: ")
        },
    )?;
    let versions = if let Some(content) = content.filter(|content| !content.versions.is_empty()) {
        let checkpoints: SynckVersions<Checkpoint> = synck_required(
            file.synck()
                .args(["version", "list", "--json", "--"])
                .arg(file.name),
        )?;
        let log: SynckLog =
            synck_required(
                file.synck()
                    .args(["log", "--json", "--oneline", "--limit", "1000"]),
            )?;
        synck_versions(content, checkpoints, log, |commit| {
            let shown: SynckShow =
                synck_required(file.synck().args(["show", "--json", "--", commit]))?;
            Ok(shown.commit)
        })?
    } else {
        Vec::new()
    };
    Ok(Listing {
        repository: Some(Repository::Synck),
        uncommitted,
        versions,
    })
}

fn synck_versions(
    mut content: SynckVersions<SynckVersion>,
    checkpoints: SynckVersions<Checkpoint>,
    log: SynckLog,
    mut show: impl FnMut(&str) -> io::Result<SynckCommit>,
) -> io::Result<Vec<Version>> {
    let mut checkpoints: HashMap<_, _> = checkpoints
        .versions
        .into_iter()
        .map(|checkpoint| (checkpoint.source_item_seq, checkpoint))
        .collect();
    let commits: HashMap<_, _> = log
        .commits
        .iter()
        .map(|commit| (commit.commit_id.as_str(), commit))
        .collect();
    content
        .versions
        .sort_unstable_by_key(|version| std::cmp::Reverse(version.item_seq));
    content
        .versions
        .into_iter()
        .map(|version| {
            let shown;
            let commit = if let Some(&commit) = commits.get(version.commit_id.as_str()) {
                commit
            } else {
                // The CLI limits log output, but can show an older commit by ID.
                shown = show(&version.commit_id)?;
                &shown
            };
            Ok(Version {
                revision: Revision::Synck {
                    sequence: version.item_seq,
                    blob: version.blob_id,
                },
                time: version.created_at,
                author: commit.author.clone(),
                message: commit.message.clone(),
                checkpoint: checkpoints.remove(&version.item_seq),
            })
        })
        .collect()
}

impl Revision {
    pub fn bytes(&self, path: &Path) -> io::Result<Vec<u8>> {
        let file = File::new(path)?;
        match self {
            Self::Git { commit, path } => {
                let mut object = OsString::from(commit);
                object.push(":");
                object.push(path);
                let output = git_show(file.directory, &object)?;
                if output.status.success() {
                    Ok(output.stdout)
                } else {
                    Err(command_error(&output))
                }
            }
            Self::Synck { sequence, blob } => {
                let temporary = tempfile::tempdir()?;
                let destination = temporary.path().join("version");
                let _: serde_json::Value = synck_required(
                    file.synck()
                        .args([
                            "export",
                            "--json",
                            "--item-seq",
                            &sequence.to_string(),
                            "--",
                        ])
                        .arg(file.name)
                        .arg(&destination),
                )?;
                let bytes = fs::read(destination)?;
                if *blob != format!("sha256:{:x}", Sha256::digest(&bytes)) {
                    return Err(io::Error::other(HistoryError::VersionChanged));
                }
                Ok(bytes)
            }
        }
    }
}

impl Repository {
    /// Returns whether Synck created a commit. Git reports a failed commit via its exit status.
    pub fn commit(self, path: &Path, message: &str) -> io::Result<bool> {
        let file = File::new(path)?;
        match self {
            Self::Synck => {
                #[derive(Deserialize)]
                struct Receipt {
                    commit_id: Option<String>,
                }
                let receipt: Receipt = synck_required(
                    file.synck()
                        .args(["commit", "--json", &format!("--message={message}"), "--"])
                        .arg(file.name),
                )?;
                Ok(receipt.commit_id.is_some())
            }
            Self::Git => {
                let no_hooks = tempfile::tempdir()?;
                let mut hooks = OsString::from("core.hooksPath=");
                hooks.push(no_hooks.path());
                let git = || {
                    let mut git = file.git();
                    git.arg("-c").arg(&hooks);
                    git
                };
                if git_output(git().args(["ls-files", "-z", "--"]).arg(file.name))?.is_empty() {
                    git_output(git().args(["add", "--"]).arg(file.name))?;
                }
                git_output(
                    git()
                        .args(["commit", "--no-gpg-sign", "-m", message, "--"])
                        .arg(file.name),
                )?;
                Ok(true)
            }
        }
    }
}

pub fn name_version(path: &Path, sequence: u64, message: &str, major: bool) -> io::Result<()> {
    let file = File::new(path)?;
    let mut command = file.synck();
    command.args([
        "version",
        "create",
        "--json",
        &format!("--message={message}"),
        &format!("--description={message}"),
        "--item-seq",
        &sequence.to_string(),
    ]);
    if major {
        command.arg("--major");
    }
    let _: serde_json::Value = synck_required(command.arg("--").arg(file.name))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_log_keeps_the_path_at_each_revision() {
        let versions = parse_git_log(include_bytes!("history/fixtures/git-log.bin")).unwrap();
        assert_eq!(versions.len(), 3);
        assert_eq!(versions[0].author, "Eleanor Finch");
        assert_eq!(versions[0].time.to_rfc3339(), "2026-12-01T11:00:00+00:00");
        assert_eq!(versions[0].message, "Revise terms");
        for (version, expected_path) in versions.iter().zip([
            "drafts/Current draft.txt",
            "drafts/Current draft.txt",
            "drafts/initial.txt",
        ]) {
            let Revision::Git { path, .. } = &version.revision else {
                panic!("expected a Git revision");
            };
            assert_eq!(path, expected_path);
        }
        assert!(parse_git_log(b"").unwrap().is_empty());
        assert!(parse_git_log(b"invalid").is_err());
    }

    #[test]
    fn synck_history_joins_content_commits_and_checkpoints() {
        let content =
            serde_json::from_slice(include_bytes!("history/fixtures/synck-versions.json")).unwrap();
        let checkpoints =
            serde_json::from_slice(include_bytes!("history/fixtures/synck-checkpoints.json"))
                .unwrap();
        let log =
            serde_json::from_slice(include_bytes!("history/fixtures/synck-log.json")).unwrap();
        let versions = synck_versions(content, checkpoints, log, |id| {
            let shown: SynckShow =
                serde_json::from_slice(include_bytes!("history/fixtures/synck-show.json")).unwrap();
            assert_eq!(shown.commit.commit_id, id);
            Ok(shown.commit)
        })
        .unwrap();
        assert_eq!(
            versions
                .iter()
                .map(|version| version.message.as_str())
                .collect::<Vec<_>>(),
            ["Agree final terms", "Revise terms", "Initial draft"]
        );
        assert_eq!(versions[0].author, "Eleanor Finch");
        assert!(versions[0].time > versions[1].time);
        assert!(versions[0].checkpoint.is_none());
        let checkpoint = versions[1].checkpoint.as_ref().unwrap();
        assert!(checkpoint.major());
        assert_eq!(checkpoint.label, "1.00");
        assert_eq!(checkpoint.description.as_deref(), Some("Sent to counsel"));
        assert!(!versions[2].checkpoint.as_ref().unwrap().major());
        let status: SynckStatus =
            serde_json::from_slice(include_bytes!("history/fixtures/synck-status.json")).unwrap();
        assert!(
            status
                .changes
                .iter()
                .any(|change| change.path == Path::new("drafts/Current draft.txt"))
        );
    }
}
