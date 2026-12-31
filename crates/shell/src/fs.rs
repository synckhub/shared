//! Files the shell and apps write: settings, recents, sessions.
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use publish::Publisher;
use serde::Serialize;

/// The app's data folder, named after the app.
pub fn data_directory(app: &str) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let parent = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(target_os = "windows")]
    let parent = std::env::var_os("APPDATA").map(PathBuf::from);
    parent.map(|parent| parent.join(app))
}

/// The folder that Folio and SynckHub PDF share. On Windows it stays on this computer, and does not
/// follow the person to another one.
pub fn shared_directory() -> Option<PathBuf> {
    const NAME: &str = "SynckHub Apps";
    #[cfg(target_os = "macos")]
    {
        data_directory(NAME)
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA").map(|parent| PathBuf::from(parent).join(NAME))
    }
}

pub fn read_optional(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn write_json(path: &Path, contents: &impl Serialize) -> io::Result<()> {
    let mut bytes = serde_json::to_vec_pretty(contents)?;
    bytes.push(b'\n');
    atomic_write(path, &bytes)
}

/// Private settings and session files use the same staged installation.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    Publisher::default()
        .replace(path, |file| file.write_all(bytes))?
        .checked()
}

pub fn reveal_on_disk(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("/usr/bin/open");
        command.arg("-R").arg(path);
        command
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut argument = std::ffi::OsString::from("/select,");
        argument.push(path);
        let mut command = std::process::Command::new("explorer.exe");
        command.arg(argument);
        command
    };
    command.spawn()?;
    Ok(())
}
