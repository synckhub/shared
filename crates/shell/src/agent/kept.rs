//! Conversations as they are kept on this computer, each in a file of its own.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use gpui_kit::SharedString;
use serde::{Deserialize, Serialize};

use super::{Conversation, Entry, StepState};
use crate::fs::write_json;

/// How many are kept. The ones that nobody went back to for longest go first.
const KEPT: usize = 200;

/// Something that a conversation is about, such as a file.
#[derive(Clone, Deserialize, Serialize)]
pub struct Subject {
    pub name: SharedString,
    /// Where it is, if it is a file.
    pub path: Option<PathBuf>,
}

#[derive(Deserialize, Serialize)]
struct Record<E> {
    about: Vec<Subject>,
    time: DateTime<Utc>,
    entries: E,
}

/// An earlier conversation, to go back to.
pub struct Past {
    pub file: PathBuf,
    /// The first thing that was asked.
    pub title: SharedString,
    pub about: Vec<Subject>,
    pub time: DateTime<Utc>,
}

/// A file for a new conversation.
pub fn new_file(directory: &Path) -> PathBuf {
    let started = Utc::now().format("%Y%m%d-%H%M%S%6f");
    directory.join(format!("{started}.json"))
}

pub fn keep(file: &Path, about: Vec<Subject>, conversation: &Conversation) -> io::Result<()> {
    let record = Record {
        about,
        time: Utc::now(),
        entries: &conversation.entries,
    };
    write_json(file, &record)
}

fn read(file: &Path) -> io::Result<Record<Vec<Entry>>> {
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}

/// The conversation of a file, where nobody works any more, and what it is
/// about.
pub fn recall(file: &Path) -> io::Result<(Conversation, Vec<Subject>)> {
    let Record {
        mut entries, about, ..
    } = read(file)?;
    for entry in &mut entries {
        if let Entry::Step { state, .. } = entry
            && *state == StepState::Running
        {
            *state = StepState::Failed;
        }
    }
    let conversation = Conversation {
        entries,
        ..Conversation::default()
    };
    Ok((conversation, about))
}

/// The earlier conversations, the last one first.
pub fn past(directory: &Path) -> Vec<Past> {
    let files = fs::read_dir(directory).into_iter().flatten().flatten();
    let mut past: Vec<_> = files
        .filter_map(|entry| {
            let file = entry.path();
            let record = read(&file).ok()?;
            let title = record.entries.iter().find_map(|entry| match entry {
                Entry::User { text, .. } => text.trim().lines().next(),
                _ => None,
            });
            Some(Past {
                title: title?.to_owned().into(),
                file,
                about: record.about,
                time: record.time,
            })
        })
        .collect();
    past.sort_by_key(|one| std::cmp::Reverse(one.time));
    for old in past.drain(KEPT.min(past.len())..) {
        let _ = fs::remove_file(old.file);
    }
    past
}
