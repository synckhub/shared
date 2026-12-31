//! Finds a newer installer, downloads and verifies it, and runs it when the
//! app quits. The installer waits for the app to close.
use std::{
    error::Error,
    fs::{self, File, OpenOptions},
    io::{Read as _, Write as _},
    os::windows::fs::OpenOptionsExt as _,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use ed25519_dalek::VerifyingKey;
use fetch::get;
use futures_lite::FutureExt as _;
use gpui_kit::{App, Global, Task};
use url::Url;
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

use super::{Event, Release, appcast, numbers};

const FIRST_CHECK: Duration = Duration::from_secs(60);
const CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);
const DOWNLOAD: &str = "download-";

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

struct Updater {
    check: async_channel::Sender<()>,
    staged: Option<Staged>,
    /// Open the app again after the installer.
    relaunch: bool,
    _checks: Task<()>,
}
impl Global for Updater {}

struct Staged {
    path: PathBuf,
    version: String,
    // Open, so nothing can write to or replace the verified file.
    _verified: File,
}

pub(super) fn start(release: Release, cx: &mut App) -> bool {
    let Some(key) = release.key.and_then(appcast::key) else {
        return false;
    };
    let Some(directory) = std::env::var_os("LOCALAPPDATA")
        .map(|local| PathBuf::from(local).join(release.name).join("updates"))
    else {
        return false;
    };
    let feed = test_feed().unwrap_or_else(|| Url::parse(release.feed).expect("release feed"));
    let (check, checks) = async_channel::bounded(1);
    let checks = cx.spawn(async move |cx| {
        let mut delay = FIRST_CHECK;
        loop {
            let timer = cx.background_executor().timer(delay);
            let asked = async {
                let _ = checks.recv().await;
            };
            timer.or(asked).await;
            delay = CHECK_INTERVAL;

            // A staged update is still compared with the feed: whoever quits
            // rarely gets the newest release at once.
            let staged = cx.update(|cx| {
                let staged = cx.global::<Updater>().staged.as_ref();
                staged.map(|staged| staged.version.clone())
            });
            let current = staged.clone().unwrap_or_else(|| release.version.into());
            let found = {
                let (feed, directory) = (feed.clone(), directory.clone());
                cx.background_executor()
                    .spawn(async move {
                        clean(&directory, release.version);
                        find(&feed, &current)
                    })
                    .await
            };
            let result = match found {
                Ok(Some(installer)) => {
                    cx.update(|cx| super::report(Event::Downloading, cx));
                    let directory = directory.clone();
                    cx.background_executor()
                        .spawn(async move { stage(&installer, &key, &directory).map(Some) })
                        .await
                }
                Ok(None) => Ok(None),
                Err(error) => Err(error),
            };
            if let Err(error) = &result {
                eprintln!("Could not update: {error}");
            }
            cx.update(|cx| {
                let event = match result {
                    Ok(Some(next)) => {
                        cx.global_mut::<Updater>().staged = Some(next);
                        Event::Ready
                    }
                    // The one already staged is still good.
                    _ if staged.is_some() => Event::Ready,
                    Ok(None) => Event::NotFound,
                    Err(_) => Event::Failed,
                };
                super::report(event, cx);
            });
        }
    });
    cx.set_global(Updater {
        check,
        staged: None,
        relaunch: false,
        _checks: checks,
    });
    cx.on_app_quit(|cx| {
        run_installer(cx);
        std::future::ready(())
    })
    .detach();
    true
}

/// A feed on this computer, for testing an update before it is published.
fn test_feed() -> Option<Url> {
    let url = Url::parse(&std::env::var("APP_UPDATE_FEED").ok()?).ok()?;
    (url.scheme() == "http" && url.host_str() == Some("localhost")).then_some(url)
}

pub(super) fn check(cx: &App) {
    let _ = cx.global::<Updater>().check.try_send(());
}

pub(super) fn install(cx: &mut App) {
    cx.global_mut::<Updater>().relaunch = true;
    cx.quit();
}

pub(super) fn discard(cx: &mut App) {
    cx.global_mut::<Updater>().staged = None;
}

fn run_installer(cx: &mut App) {
    let updater = cx.global_mut::<Updater>();
    let Some(staged) = updater.staged.take() else {
        return;
    };
    let mut installer = Command::new(&staged.path);
    installer.args(["/SUPPRESSMSGBOXES", "/SP-", "/NORESTART"]);
    // Whoever restarts is waiting, and sees the progress.
    installer.args(if updater.relaunch {
        ["/SILENT", "/RELAUNCH=1"]
    } else {
        ["/VERYSILENT", "/RELAUNCH=0"]
    });
    if let Err(error) = installer.spawn() {
        eprintln!("Could not start the installer: {error}");
    }
}

fn find(feed: &Url, current: &str) -> Result<Option<appcast::Installer>> {
    // Before the first release there is no feed.
    let Some(xml) = get(feed.as_str())? else {
        return Ok(None);
    };
    Ok(appcast::latest(&String::from_utf8(xml)?, current, feed)?)
}

fn stage(installer: &appcast::Installer, key: &VerifyingKey, directory: &Path) -> Result<Staged> {
    fs::create_dir_all(directory)?;
    let path = directory.join(format!("update-{}.exe", installer.version));
    // One an earlier run downloaded is as good, and may still be running.
    let verified = match verify(&path, installer, key) {
        Ok(verified) => verified,
        Err(_) => {
            let bytes = get(installer.url.as_str())?.ok_or("the installer is missing")?;
            installer.verify(&bytes, key)?;
            let mut download = tempfile::Builder::new()
                .prefix(DOWNLOAD)
                .tempfile_in(directory)?;
            download.write_all(&bytes)?;
            download.persist(&path)?;
            verify(&path, installer, key)?
        }
    };
    Ok(Staged {
        path,
        version: installer.version.clone(),
        _verified: verified,
    })
}

/// The file on disk is what will run, so it is what is verified, and it stays
/// open against changes until then.
fn verify(path: &Path, installer: &appcast::Installer, key: &VerifyingKey) -> Result<File> {
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    installer.verify(&bytes, key)?;
    Ok(file)
}

/// Removes unfinished downloads and the installers of versions already here.
/// One still in use stays until the next check.
fn clean(directory: &Path, running: &str) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let installed = name
            .strip_prefix("update-")
            .and_then(|name| name.strip_suffix(".exe"))
            .is_some_and(|version| numbers(version) <= numbers(running));
        if installed || name.starts_with(DOWNLOAD) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleaning_keeps_only_newer_installers() {
        let directory = tempfile::tempdir().unwrap();
        for name in [
            "update-1.2.9.exe",
            "update-1.2.10.exe",
            "update-1.3.0.exe",
            "download-x",
        ] {
            fs::write(directory.path().join(name), b"").unwrap();
        }
        clean(directory.path(), "1.2.10");
        let left: Vec<_> = fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["update-1.3.0.exe"]);
    }
}
