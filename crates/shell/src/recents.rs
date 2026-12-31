use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use gpui_kit::{App, Global};
use serde::{Deserialize, Serialize};

use crate::{
    explorer::FileFilter,
    fs::{atomic_write, read_optional},
    profile::{Writer, receive},
};

struct RecentWrite {
    bytes: Vec<u8>,
    done: async_channel::Sender<io::Result<()>>,
}

#[derive(Deserialize, Serialize)]
#[serde(default, bound = "")]
pub struct Recent<F> {
    #[serde(skip)]
    filter: std::marker::PhantomData<F>,
    pub documents: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    order: Vec<PathBuf>,
    #[serde(skip)]
    path: Option<PathBuf>,
    #[serde(skip)]
    writer: Option<Writer<RecentWrite>>,
}

impl<F> Default for Recent<F> {
    fn default() -> Self {
        Self {
            filter: std::marker::PhantomData,
            documents: Vec::new(),
            folders: Vec::new(),
            order: Vec::new(),
            path: None,
            writer: None,
        }
    }
}

impl<F: 'static> Global for Recent<F> {}

impl<F: FileFilter + 'static> Recent<F> {
    pub fn load(directory: &Path) -> io::Result<Self> {
        read_optional(&directory.join("recent.json"))?
            .map(|text| serde_json::from_str(&text).map_err(Into::into))
            .transpose()
            .map(Option::unwrap_or_default)
    }

    pub fn initialize(directory: &Path, cx: &mut App) {
        if cx
            .try_global::<Self>()
            .is_some_and(|recent| recent.path.is_some())
        {
            return;
        }
        let mut recent = Self::load(directory).unwrap_or_default();
        recent.path = Some(directory.join("recent.json"));
        cx.set_global(recent);
        cx.on_app_quit(|cx| {
            if let Some(writer) = cx
                .try_global::<Self>()
                .and_then(|recent| recent.writer.as_ref())
            {
                writer.flush();
            }
            std::future::ready(())
        })
        .detach();
    }

    pub fn record(
        path: PathBuf,
        folder: bool,
        cx: &mut App,
    ) -> io::Result<Option<impl Future<Output = Option<io::Result<()>>> + use<F>>> {
        let executor = cx.background_executor().clone();
        let recent = cx.global_mut::<Self>();
        if !recent.note(path, folder) {
            return Ok(None);
        }
        let Some(profile) = &recent.path else {
            return Ok(None);
        };
        if recent.writer.is_none() {
            let profile = profile.clone();
            recent.writer = Some(Writer::new(move |job: RecentWrite| {
                let result = atomic_write(&profile, &job.bytes);
                let _ = job.done.try_send(result);
            })?);
        }
        let mut bytes = serde_json::to_vec_pretty(recent)?;
        bytes.push(b'\n');
        let (done, result) = async_channel::bounded(1);
        recent
            .writer
            .as_ref()
            .unwrap()
            .submit(RecentWrite { bytes, done }, |pending, next| {
                *pending = next;
            });
        Ok(Some(async move { receive(result, &executor).await }))
    }

    pub fn note(&mut self, path: PathBuf, folder: bool) -> bool {
        if self.order.first() == Some(&path) {
            return false;
        }
        let list = if folder {
            &mut self.folders
        } else {
            &mut self.documents
        };
        list.retain(|entry| entry != &path);
        list.insert(0, path.clone());
        list.truncate(12);
        self.order.retain(|entry| {
            entry != &path && (self.documents.contains(entry) || self.folders.contains(entry))
        });
        self.order.insert(0, path);
        true
    }

    /// The files and the folders, the last one first.
    pub fn paths(&self) -> &[PathBuf] {
        &self.order
    }

    pub fn explorer_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.order
            .iter()
            .filter(|path| {
                (self.folders.contains(path) && path.is_dir())
                    || (F::recent(path) && path.is_file())
            })
            .take(8)
    }
}

pub fn document_dialog_directory(folder: Option<&Path>) -> PathBuf {
    folder
        .map(Path::to_owned)
        .or_else(|| {
            std::env::var_os(if cfg!(target_os = "windows") {
                "USERPROFILE"
            } else {
                "HOME"
            })
            .map(PathBuf::from)
        })
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from(OsString::from(".")))
}
