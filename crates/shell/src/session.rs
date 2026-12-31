//! Debounced session checkpoints shared by every workspace.
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui_kit::{App, Context, Task};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::fs::{read_optional, write_json};

const CHECKPOINT_DELAY: Duration = Duration::from_millis(250);

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Folder {
    pub root: PathBuf,
    pub expanded: Vec<PathBuf>,
}

/// How the app ends, which says what is open when it starts again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Somebody quits: nothing.
    Quit,
    /// It starts again by itself, as for an update: all that was.
    Restart,
}

pub trait SessionWorkspace: Sized + 'static {
    type Snapshot: Default + PartialEq + Serialize;

    fn session(&mut self) -> &mut Persistence<Self::Snapshot>;
    /// Without an end it is for after a crash.
    fn session_snapshot(&self, end: Option<End>, cx: &App) -> Self::Snapshot;
    fn session_path(&self) -> PathBuf;
    fn session_error(&mut self, path: &Path, error: io::Error, cx: &mut Context<Self>);
}

pub struct Persistence<S> {
    written: Option<S>,
    failed: Option<S>,
    task: Option<Task<()>>,
    /// The end is written, and nothing after it counts.
    has_ended: bool,
}

impl<S> Default for Persistence<S> {
    fn default() -> Self {
        Self {
            written: None,
            failed: None,
            task: None,
            has_ended: false,
        }
    }
}

impl<S> Persistence<S> {
    pub fn enabled(&self) -> bool {
        self.written.is_some()
    }

    pub fn accept(&mut self, snapshot: S) {
        self.written = Some(snapshot);
        self.failed = None;
    }

    /// The app could not start again, and stays.
    pub fn go_on(&mut self) {
        self.has_ended = false;
    }
}

pub fn load<S: DeserializeOwned>(path: &Path) -> io::Result<Option<S>> {
    read_optional(path)?
        .map(|text| serde_json::from_str(&text).map_err(Into::into))
        .transpose()
}

pub fn watch<W: SessionWorkspace>(workspace: &mut W, cx: &mut Context<W>) {
    workspace.session().accept(W::Snapshot::default());
    cx.observe_self(|workspace, cx| {
        if workspace.session().task.is_some() {
            return;
        }
        // Coalesce bursts without postponing a checkpoint during continuous edits.
        workspace.session().task = Some(cx.spawn(async move |entity, cx| {
            cx.background_executor().timer(CHECKPOINT_DELAY).await;
            let _ = entity.update(cx, |workspace, cx| {
                workspace.session().task = None;
                checkpoint(workspace, false, cx);
            });
        }));
    })
    .detach();
    cx.on_app_quit(|workspace, cx| {
        checkpoint(workspace, true, cx);
        std::future::ready(())
    })
    .detach();
}

pub fn checkpoint<W: SessionWorkspace>(workspace: &mut W, closing: bool, cx: &mut Context<W>) {
    write(workspace, closing, None, cx);
}

/// Writes what the next start opens. The first end counts: the system asks once more whether the
/// app may quit when it restarts.
pub fn end<W: SessionWorkspace>(workspace: &mut W, end: End, cx: &mut Context<W>) {
    write(workspace, true, Some(end), cx);
    workspace.session().has_ended = true;
}

fn write<W: SessionWorkspace>(
    workspace: &mut W,
    closing: bool,
    end: Option<End>,
    cx: &mut Context<W>,
) {
    let persistence = workspace.session();
    if persistence.written.is_none() || persistence.has_ended {
        return;
    }
    if closing {
        persistence.task = None;
    }
    let snapshot = workspace.session_snapshot(end, cx);
    let persistence = workspace.session();
    if persistence.written.as_ref() == Some(&snapshot)
        || (!closing && persistence.failed.as_ref() == Some(&snapshot))
    {
        return;
    }
    let path = workspace.session_path();
    match write_json(&path, &snapshot) {
        Ok(()) => workspace.session().accept(snapshot),
        Err(error) => {
            workspace.session().failed = Some(snapshot);
            workspace.session_error(&path, error, cx);
        }
    }
}
