//! Anonymous statistics: how often each thing is used, and what fails. A released app sends one
//! report on each day it is used, unless this is switched off in Settings, where the reports can
//! be read as they are sent. `stats/` receives them.
//!
//! A name that is counted is written in our code, which `&'static str` holds to. So nothing that
//! is in a document, and no name of a file, can be in a report.
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use chrono::{Datelike as _, Days, NaiveDate, Utc, Weekday};
use gpui_kit::{Action, App, AppContext as _, InteractiveElement, Window};
use serde::{Deserialize, Serialize};

use crate::{
    settings::{Interface, InterfaceSize},
    updates::Release,
};

const ADDRESS: &str = "https://stats.synckhub.com/v1";
const FILE: &str = "statistics.json";
/// In the folder that the apps share.
const COMPUTER: &str = "computer";
const OFTEN: Duration = Duration::from_secs(60);
/// After a report did not arrive.
const LATER: Duration = Duration::from_secs(3600);
/// More different names than that are not received.
const MOST_NAMES: usize = 1000;

/// What is true of this copy, in one word each.
pub type Traits = Vec<(&'static str, &'static str)>;

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

struct Running {
    app: &'static str,
    version: &'static str,
    traits: fn(&App) -> Traits,
    path: PathBuf,
    shared: Option<PathBuf>,
    /// The number of this computer, while it is on.
    computer: Option<String>,
    is_on: bool,
    kept: Kept,
    is_written: bool,
    is_sending: bool,
    not_before: Option<Instant>,
}

/// The file beside the settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
struct Kept {
    first_day: Option<NaiveDate>,
    /// The app is open, or ended without saying so.
    is_open: bool,
    /// The days with a report, of the last 28.
    days: Vec<NaiveDate>,
    last: Option<Report>,
    /// Since the last report.
    counts: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Report {
    v: u8,
    app: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    computer: Option<String>,
    version: String,
    os: String,
    os_version: String,
    arch: String,
    language: String,
    first: bool,
    first_this_week: bool,
    first_this_month: bool,
    age_weeks: i64,
    days_used: usize,
    traits: BTreeMap<String, String>,
    counts: BTreeMap<String, u32>,
}

impl Kept {
    fn count(&mut self, name: String) {
        if self.counts.len() < MOST_NAMES || self.counts.contains_key(&name) {
            let count = self.counts.entry(name).or_default();
            *count = count.saturating_add(1);
        }
    }

    fn report(&self, app: &str, version: &str, traits: &Traits, today: NaiveDate) -> Report {
        let last = self.days.last().copied();
        // The days are of the last weeks only, and a report was sent before those too.
        let is_first = last.is_none() && self.last.is_none();
        let week = |day: NaiveDate| day.iso_week();
        let month = |day: NaiveDate| (day.year(), day.month());
        // From Monday to Monday, so that all copies of one week have the same age.
        let monday = |day: NaiveDate| day.week(Weekday::Mon).first_day();
        let first_day = self.first_day.unwrap_or(today);
        let weeks = (monday(today) - monday(first_day)).num_weeks().max(0);
        let mut ages = (0..=13).chain([26, 52, 104]);
        let recent = self.days.iter().filter(|day| is_recent(**day, today));
        Report {
            v: 1,
            app: app.to_owned(),
            computer: None,
            version: version.to_owned(),
            os: (if cfg!(target_os = "macos") {
                "macos"
            } else {
                "windows"
            })
            .to_owned(),
            os_version: system::version(),
            arch: (if cfg!(target_arch = "aarch64") {
                "arm64"
            } else {
                "x64"
            })
            .to_owned(),
            language: language(languages::person_languages().first()),
            first: is_first,
            first_this_week: last.is_none_or(|last| week(last) != week(today)),
            first_this_month: last.is_none_or(|last| month(last) != month(today)),
            age_weeks: ages.rfind(|age| *age <= weeks).unwrap_or(0),
            days_used: recent.count() + 1,
            traits: traits
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            counts: self.counts.clone(),
        }
    }

    /// The report is there, or never will be. What was counted meanwhile stays.
    fn sent(&mut self, report: Report, today: NaiveDate) {
        for (name, sent) in &report.counts {
            if let Some(count) = self.counts.get_mut(name) {
                *count = count.saturating_sub(*sent);
            }
        }
        self.counts.retain(|_, count| *count > 0);
        self.days.retain(|day| is_recent(*day, today));
        self.days.push(today);
        self.last = Some(report);
    }
}

/// One of the 27 days before today.
fn is_recent(day: NaiveDate, today: NaiveDate) -> bool {
    day < today && day + Days::new(28) > today
}

/// `es` of `es-ES`.
fn language(tag: Option<&String>) -> String {
    let first = tag.and_then(|tag| tag.split(['-', '_']).next());
    let is_code = |code: &&str| {
        (2..=3).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_alphabetic())
    };
    first.filter(is_code).unwrap_or("und").to_ascii_lowercase()
}

/// `command.save-as` of `command` and `folio::SaveAs`. It has only what the receiver takes.
fn named(parts: &[&'static str]) -> String {
    let mut name = String::new();
    for part in parts {
        if !name.is_empty() {
            name.push('.');
        }
        let mut was_small = false;
        for letter in part.rsplit("::").next().unwrap_or(part).chars() {
            if was_small && letter.is_ascii_uppercase() {
                name.push('-');
            }
            was_small = letter.is_ascii_lowercase() || letter.is_ascii_digit();
            name.push(match letter {
                _ if letter.is_ascii_alphanumeric() => letter.to_ascii_lowercase(),
                '_' => '_',
                _ => '-',
            });
        }
    }
    name
}

impl Running {
    fn is_due(&self, today: NaiveDate) -> bool {
        !self.is_sending
            && self.not_before.is_none_or(|then| Instant::now() >= then)
            && self.kept.days.last() != Some(&today)
    }

    fn report(&self, traits: &Traits) -> Report {
        Report {
            computer: self.computer.clone(),
            ..self.kept.report(self.app, self.version, traits, today())
        }
    }

    /// Losing some counts does no harm, so nobody waits until the disk has them for certain.
    fn write(&mut self) {
        if !self.is_written {
            let written = write(&self.path, &self.kept);
            self.is_written = written.is_ok();
        }
    }
}

fn write(path: &Path, kept: &Kept) -> io::Result<()> {
    // On the first day nothing was kept there yet.
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }
    let new = path.with_extension("json.new");
    fs::write(&new, serde_json::to_vec_pretty(kept)?)?;
    fs::rename(new, path)
}

/// A random number that says nothing of the computer or the person. The first app that starts makes
/// it, and all of them send the same one, so that a computer with two apps counts once.
fn computer(shared: &Path) -> io::Result<String> {
    let path = shared.join(COMPUTER);
    match fs::read_to_string(&path) {
        Ok(number) if is_number(&number) => return Ok(number),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        // Damaged.
        _ => fs::remove_file(&path)?,
    }
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(io::Error::other)?;
    let number: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    fs::create_dir_all(shared)?;
    let mut new = tempfile::NamedTempFile::new_in(shared)?;
    new.write_all(number.as_bytes())?;
    match new.persist_noclobber(&path) {
        Ok(_) => Ok(number),
        // The other app was first.
        Err(_) => fs::read_to_string(&path),
    }
}

fn is_number(text: &str) -> bool {
    text.len() == 32
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn today() -> NaiveDate {
    Utc::now().date_naive()
}

/// Does nothing where nothing is counted.
fn with<R>(run: impl FnOnce(&mut Running) -> R) -> Option<R> {
    let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    running.as_mut().filter(|running| running.is_on).map(run)
}

/// Counts something under its name, whose parts go from the general to the particular.
pub fn count(name: &[&'static str]) {
    with(|running| {
        running.kept.count(named(name));
        running.is_written = false;
    });
}

/// Counts a file that was opened, saved or exported: its kind, how large it is and how long it
/// took, both only roughly.
pub fn count_file(what: &'static str, kind: &'static str, bytes: Option<u64>, took: Duration) {
    count(&[what, kind]);
    let time = match took.as_millis() {
        ..300 => "under_300ms",
        ..1_000 => "under_1s",
        ..3_000 => "under_3s",
        ..10_000 => "under_10s",
        _ => "over_10s",
    };
    count(&[what, kind, time]);
    if let Some(bytes) = bytes {
        let size = match bytes {
            ..100_000 => "under_100kb",
            ..1_000_000 => "under_1mb",
            ..10_000_000 => "under_10mb",
            ..100_000_000 => "under_100mb",
            _ => "over_100mb",
        };
        count(&[what, kind, size]);
    }
}

/// Counts that something failed, by the kind of the error and never by its words.
pub fn count_error(what: &'static str, error: io::ErrorKind) {
    use io::ErrorKind::*;
    let kind = match error {
        NotFound => "not_found",
        PermissionDenied | ReadOnlyFilesystem => "permission",
        StorageFull | QuotaExceeded => "full",
        InvalidData | UnexpectedEof => "damaged",
        ResourceBusy | WouldBlock => "busy",
        TimedOut | NotConnected | NetworkUnreachable | HostUnreachable | NetworkDown => "network",
        Unsupported => "unsupported",
        _ => "other",
    };
    count(&["failed", what, kind]);
}

/// For an app that has no single place where commands run.
pub trait Commands: InteractiveElement + Sized {
    /// Runs a command, and counts it by its name.
    fn on_command<A: Action>(self, run: impl Fn(&A, &mut Window, &mut App) + 'static) -> Self {
        self.on_action(move |command: &A, window, cx| {
            count(&["command", A::name_for_type()]);
            run(command, window, cx);
        })
    }
}

impl<E: InteractiveElement> Commands for E {}

/// Starts to count, in a copy that was released. `shared` is the folder of all our apps, and
/// `traits` says what else is true of this one.
pub fn start(
    app: &'static str,
    release: &Release,
    directory: &Path,
    shared: Option<PathBuf>,
    traits: fn(&App) -> Traits,
    cx: &mut App,
) {
    if release.key.is_none() {
        return;
    }
    let path = directory.join(FILE);
    let is_on = cx.global::<Interface>().statistics;
    let read = fs::read(&path).ok().filter(|_| is_on);
    let mut kept: Kept = read
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    kept.first_day.get_or_insert_with(today);
    if kept.is_open {
        kept.count(named(&["closed", "badly"]));
    }
    kept.is_open = true;
    let mut running = Running {
        app,
        version: release.version,
        traits,
        path,
        computer: shared
            .as_deref()
            .filter(|_| is_on)
            .and_then(|shared| computer(shared).ok()),
        shared,
        is_on,
        kept,
        is_written: false,
        is_sending: false,
        not_before: None,
    };
    if is_on {
        running.write();
    }
    *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = Some(running);
    cx.on_app_quit(|_| {
        with(|running| {
            running.kept.is_open = false;
            running.is_written = false;
            running.write();
        });
        std::future::ready(())
    })
    .detach();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(OFTEN).await;
            cx.update(look);
        }
    })
    .detach();
}

/// Writes what was counted, and sends the report of the day once somebody has the app in front.
fn look(cx: &mut App) {
    let today = today();
    let is_due = with(|running| {
        running.write();
        running.is_due(today)
    });
    if is_due != Some(true) || cx.active_window().is_none() {
        return;
    }
    let traits = all_traits(cx);
    let Some(report) = with(|running| {
        running.is_sending = true;
        running.report(&traits)
    }) else {
        return;
    };
    cx.background_spawn(async move {
        let answer = serde_json::to_string(&report)
            .map_err(io::Error::other)
            .and_then(|json| fetch::post(ADDRESS, &json));
        with(|running| {
            running.is_sending = false;
            // 400 is about this report, which would not be taken later either.
            if matches!(answer, Ok(200..=299 | 400)) {
                running.kept.sent(report, today);
                running.is_written = false;
                running.write();
            } else {
                running.not_before = Some(Instant::now() + LATER);
            }
        });
    })
    .detach();
}

/// Somebody switched it on or off. Off, nothing that was counted stays.
pub(crate) fn turn(on: bool) {
    let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(running) = running.as_mut().filter(|running| running.is_on != on) else {
        return;
    };
    running.is_on = on;
    running.kept = Kept::default();
    if on {
        running.kept = Kept {
            first_day: Some(today()),
            is_open: true,
            ..Kept::default()
        };
        running.computer = running
            .shared
            .as_deref()
            .and_then(|shared| computer(shared).ok());
        running.is_written = false;
        running.write();
    } else {
        running.computer = None;
        let _ = fs::remove_file(&running.path);
    }
}

/// Whether this copy could count, so that Settings has something to say about it.
pub(crate) fn is_there() -> bool {
    let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    running.is_some()
}

/// The last report, and what the next one has until now, as they are sent.
pub fn reports(cx: &App) -> Option<(Option<String>, String)> {
    let traits = all_traits(cx);
    let (last, next) = with(|running| (running.kept.last.clone(), running.report(&traits)))?;
    let shown = |report: &Report| serde_json::to_string_pretty(report).unwrap_or_default();
    Some((last.as_ref().map(shown), shown(&next)))
}

fn all_traits(cx: &App) -> Traits {
    use gpui_kit::component::ActiveTheme as _;

    let interface = cx.global::<Interface>();
    let mut traits = with(|running| running.traits).map_or_else(Vec::new, |own| own(cx));
    traits.extend([
        (
            "theme",
            if cx.theme().is_dark() {
                "dark"
            } else {
                "light"
            },
        ),
        (
            "size",
            match interface.interface_size {
                InterfaceSize::Compact => "compact",
                InterfaceSize::Standard => "standard",
                InterfaceSize::Large => "large",
            },
        ),
        (
            "screens",
            match cx.displays().len() {
                0 | 1 => "1",
                2 => "2",
                3 => "3",
                _ => "more",
            },
        ),
        (
            "memory_gb",
            match system::memory() >> 30 {
                ..6 => "4",
                ..12 => "8",
                ..20 => "16",
                ..28 => "24",
                ..40 => "32",
                ..56 => "48",
                ..80 => "64",
                _ => "more",
            },
        ),
    ]);
    traits
}

#[cfg(target_os = "macos")]
mod system {
    use objc2_foundation::NSProcessInfo;

    pub fn version() -> String {
        let version = NSProcessInfo::processInfo().operatingSystemVersion();
        format!("{}.{}", version.majorVersion, version.minorVersion)
    }

    pub fn memory() -> u64 {
        NSProcessInfo::processInfo().physicalMemory()
    }
}

#[cfg(target_os = "windows")]
mod system {
    use windows::System::Profile::AnalyticsInfo;
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    pub fn version() -> String {
        let version = AnalyticsInfo::VersionInfo()
            .and_then(|info| info.DeviceFamilyVersion())
            .ok()
            .and_then(|version| version.to_string().parse::<u64>().ok())
            .unwrap_or_default();
        // The four numbers are in one.
        let [major, minor, build] = [48, 32, 16].map(|by| (version >> by) as u16);
        format!("{major}.{minor}.{build}")
    }

    pub fn memory() -> u64 {
        // SAFETY: zeros are a valid value of it, and its size says which one it is.
        unsafe {
            let mut memory: MEMORYSTATUSEX = std::mem::zeroed();
            memory.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            GlobalMemoryStatusEx(&mut memory);
            memory.ullTotalPhys
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 1, day).unwrap()
    }

    #[test]
    fn a_name_has_only_what_the_receiver_takes() {
        assert_eq!(named(&["command", "folio::SaveAs"]), "command.save-as");
        assert_eq!(
            named(&["command", "sheet", "sheet::ExportCSV"]),
            "command.sheet.export-csv"
        );
        assert_eq!(named(&["open", "docx", "under_1s"]), "open.docx.under_1s");
        assert_eq!(
            named(&["template", "Notes & Tasks"]),
            "template.notes---tasks"
        );
        for (tag, code) in [("es-ES", "es"), ("FIL", "fil"), ("x", "und"), ("", "und")] {
            assert_eq!(language(Some(&tag.to_owned())), code);
        }
        assert_eq!(language(None), "und");
    }

    #[test]
    fn a_report_says_whether_it_is_the_first_and_leaves_what_came_later() {
        let mut kept = Kept {
            first_day: Some(day(1)),
            ..Kept::default()
        };
        kept.count("open.docx".to_owned());
        // A Friday.
        let first = kept.report("folio", "1.0.0", &Vec::new(), day(1));
        assert!(first.first && first.first_this_week && first.first_this_month);
        assert_eq!((first.age_weeks, first.days_used), (0, 1));
        kept.count("open.docx".to_owned());
        kept.count("open.xlsx".to_owned());
        kept.sent(first, day(1));
        assert_eq!(kept.counts.values().copied().collect::<Vec<_>>(), [1, 1]);

        let next = kept.report("folio", "1.0.0", &Vec::new(), day(2));
        assert!(!next.first && !next.first_this_week && !next.first_this_month);
        assert_eq!(next.days_used, 2);
        let next_age = next.age_weeks;
        kept.sent(next, day(2));
        assert!(kept.counts.is_empty());

        let monday = kept.report("folio", "1.0.0", &Vec::new(), day(4));
        assert!(monday.first_this_week && !monday.first_this_month);
        assert_eq!((next_age, monday.age_weeks), (0, 1));
        let later = kept.report("folio", "1.0.0", &Vec::new(), day(29) + Days::new(60));
        assert!(!later.first && later.first_this_month);
        assert_eq!((later.age_weeks, later.days_used), (13, 1));
    }

    #[test]
    fn apps_on_one_computer_have_one_number() {
        let folder = tempfile::tempdir().unwrap();
        let shared = folder.path().join("SynckHub Apps");
        let number = std::thread::scope(|scope| {
            let apps = [(); 8].map(|()| scope.spawn(|| computer(&shared).unwrap()));
            let numbers = apps.map(|app| app.join().unwrap());
            assert!(numbers.iter().all(|number| *number == numbers[0]));
            numbers[0].clone()
        });
        assert!(is_number(&number));
        assert_eq!(computer(&shared).unwrap(), number);
        fs::write(shared.join(COMPUTER), [0; 32]).unwrap();
        assert!(is_number(&computer(&shared).unwrap()));
    }

    #[test]
    fn a_report_goes_once_a_day() {
        let mut running = Running {
            app: "folio",
            version: "1.0.0",
            traits: |_| Vec::new(),
            path: PathBuf::new(),
            shared: None,
            computer: None,
            is_on: true,
            kept: Kept::default(),
            is_written: true,
            is_sending: false,
            not_before: None,
        };
        assert!(running.is_due(day(1)));
        running.kept.days.push(day(1));
        assert!(!running.is_due(day(1)) && running.is_due(day(2)));
    }
}
