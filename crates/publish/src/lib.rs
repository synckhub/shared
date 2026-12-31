//! Durable, conflict-preserving publication of regular files.

use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

mod l10n;
mod platform;

#[cfg(test)]
mod tests;

/// The version of the open file, captured from the same handle as its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileIdentity {
    Metadata {
        volume: u64,
        file: u128,
        modified: std::time::SystemTime,
        size: u64,
        changed: Option<i128>,
    },
    Content([u8; 32]),
}

impl FileIdentity {
    fn metadata(file_handle: &File) -> io::Result<Option<Self>> {
        let metadata = file_handle.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        Ok(platform::file_id(file_handle, &metadata)
            .zip(metadata.modified().ok())
            .map(|((volume, file), modified)| Self::Metadata {
                volume,
                file,
                modified,
                size: metadata.len(),
                changed: platform::change_time(file_handle, &metadata),
            }))
    }

    pub fn read(path: &Path) -> io::Result<Option<Self>> {
        file_identity(path)
    }

    pub fn same_file(self, other: Self) -> bool {
        match (self, other) {
            (
                Self::Metadata { volume, file, .. },
                Self::Metadata {
                    volume: other_volume,
                    file: other_file,
                    ..
                },
            ) => (volume, file) == (other_volume, other_file),
            _ => self == other,
        }
    }

    // The swap itself can change ctime. Check it before publication, and use
    // the file ID, modification time and size to identify the displaced file.
    fn same_after_swap(self, other: Self) -> bool {
        match (self, other) {
            (
                Self::Metadata { modified, size, .. },
                Self::Metadata {
                    modified: other_modified,
                    size: other_size,
                    ..
                },
            ) => self.same_file(other) && modified == other_modified && size == other_size,
            _ => self == other,
        }
    }

    pub fn from_file(file: &File) -> io::Result<Self> {
        if let Some(identity) = Self::metadata(file)? {
            return Ok(identity);
        }
        digest(file).map(Self::Content)
    }
}

pub fn read_version(path: &Path) -> io::Result<(Vec<u8>, FileIdentity)> {
    let mut file = platform::open_entry(path)?;
    let before = FileIdentity::metadata(&file)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    if before != FileIdentity::metadata(&file)? {
        return Err(io::Error::from(io::ErrorKind::Interrupted));
    }
    let identity = before.unwrap_or_else(|| FileIdentity::Content(Sha256::digest(&bytes).into()));
    Ok((bytes, identity))
}

fn entry(path: &Path) -> io::Result<Option<File>> {
    match platform::open_entry(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn file_identity(path: &Path) -> io::Result<Option<FileIdentity>> {
    entry(path)?
        .as_ref()
        .map(FileIdentity::from_file)
        .transpose()
}

/// Puts a file that is ready in the place of the one that was observed, or where there was none.
/// Nothing happens if that is another one now. What the file is then is given. It is not certain
/// that it is on the disk, so this is for what can be written again.
pub fn replace_observed(
    target: &Path,
    ready: &Path,
    expected: Option<FileIdentity>,
) -> io::Result<Option<FileIdentity>> {
    let identity = file_identity(ready)?.ok_or(io::ErrorKind::NotFound)?;
    let _turn = platform::turn_in(parent(target)).ok();
    if file_identity(target)? != expected {
        return Ok(None);
    }
    if let Some(expected) = expected {
        let backup = ready.with_extension("old");
        platform::replace(target, ready, &backup)?;
        let displaced = if cfg!(unix) { ready } else { &backup };
        let there = file_identity(displaced)?;
        if !there.is_some_and(|there| expected.same_after_swap(there)) {
            // Somebody was faster by a moment.
            platform::replace(target, displaced, &ready.with_extension("mine"))?;
            return Ok(None);
        }
        fs::remove_file(displaced)?;
    } else if let Err(error) = platform::move_new(ready, target) {
        return match error.kind() {
            io::ErrorKind::AlreadyExists => Ok(None),
            _ => Err(error),
        };
    }
    let now = file_identity(target)?;
    let now = now.filter(|now| identity.same_after_swap(*now));
    Ok(Some(now.unwrap_or(identity)))
}

fn digest(mut file: &File) -> io::Result<[u8; 32]> {
    let position = file.stream_position()?;
    file.rewind()?;
    let mut digest = Sha256::new();
    let copied = io::copy(&mut file, &mut digest);
    file.seek(io::SeekFrom::Start(position))?;
    copied?;
    Ok(digest.finalize().into())
}

pub enum Publish {
    Changed {
        actual: Option<FileIdentity>,
        draft: RefusedDraft,
    },
    Written {
        identity: FileIdentity,
        conflict: Option<PathBuf>,
        cleanup_error: Option<io::Error>,
    },
}

/// A complete stage from a refused save. Dropping this handle leaves the
/// journal for restart. Retire it only after the draft is safe elsewhere.
pub struct RefusedDraft {
    _lock: File,
    log: PathBuf,
    record: PublishRecord,
}

impl RefusedDraft {
    pub fn retire(self) -> io::Result<()> {
        fs::remove_file(self.record.stage.join("draft"))?;
        finish_record(&self.log, &self.record)
    }
}

#[derive(Serialize, Deserialize)]
struct PublishRecord {
    #[serde(with = "native_path")]
    target: PathBuf,
    expected: Option<FileIdentity>,
    #[serde(with = "native_path")]
    stage: PathBuf,
    draft_id: Option<(u64, u128)>,
}

// JSON's PathBuf representation requires Unicode. A save journal must retain
// the actual native names, including non-Unicode names on macOS.
mod native_path {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::{
        ffi::OsString,
        path::{Path, PathBuf},
    };

    pub(super) fn serialize<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        #[cfg(target_family = "wasm")]
        return path.serialize(serializer);
        #[cfg(not(target_family = "wasm"))]
        path.as_os_str().serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<PathBuf, D::Error> {
        #[cfg(target_family = "wasm")]
        return PathBuf::deserialize(deserializer);
        #[cfg(not(target_family = "wasm"))]
        OsString::deserialize(deserializer).map(PathBuf::from)
    }
}

/// Create a directory and persist each newly created ancestor.
pub fn create_directories(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Ok(()) => sync_directory(parent(path)),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            create_directories(parent(path))?;
            create_directories(path)
        }
        Err(error) => Err(error),
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub fn sync_directory(path: &Path) -> io::Result<()> {
    platform::sync_directory(path)
}

const STAGE_PREFIX: &str = ".folio-publish-";

/// Takes away what writers left in a folder when they were killed. For folders of which every
/// file is written again anyway, so that nobody needs a draft of one.
pub fn clear_stages(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let is_stage = entry
            .file_name()
            .to_string_lossy()
            .starts_with(STAGE_PREFIX);
        // Another program can be writing there now.
        let age = entry.metadata().and_then(|of| of.modified());
        let is_old = age.is_ok_and(|then| then.elapsed().is_ok_and(|age| age.as_secs() > 60));
        if is_stage && is_old {
            _ = match entry.file_type()?.is_dir() {
                true => fs::remove_dir_all(entry.path()),
                false => fs::remove_file(entry.path()),
            };
        }
    }
    Ok(())
}

/// The default journal is beside the destination. Desktop apps can supply a
/// profile directory to find pending publications in any folder on restart.
#[derive(Clone, Copy, Default)]
pub struct Publisher<'a> {
    journal: Option<&'a Path>,
}

impl<'a> Publisher<'a> {
    pub fn new(journal: &'a Path) -> Self {
        Self {
            journal: Some(journal),
        }
    }

    pub fn write(
        self,
        target: &Path,
        expected: Option<&FileIdentity>,
        write: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> io::Result<Publish> {
        self.write_at(target, expected, write, |_point| {
            #[cfg(feature = "test-support")]
            TEST_CHECKPOINT.with(|hook| {
                if let Some(hook) = hook.get() {
                    hook(_point);
                }
            });
            Ok(())
        })
    }

    fn write_at(
        self,
        target: &Path,
        expected: Option<&FileIdentity>,
        write: impl FnOnce(&mut File) -> io::Result<()>,
        mut checkpoint: impl FnMut(Checkpoint) -> io::Result<()>,
    ) -> io::Result<Publish> {
        let staged = StagedWrite::new(target)?;
        self.install(staged, expected, write, &mut checkpoint)
    }

    /// Write a file after observing its current generation.
    pub fn replace(
        self,
        target: &Path,
        write: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> io::Result<Publish> {
        create_directories(parent(target))?;
        let expected = file_identity(target)?;
        self.write(target, expected.as_ref(), write)
    }

    pub fn recover(
        directory: &Path,
        mut draft: impl FnMut(&Path, &Path, Option<FileIdentity>, Vec<u8>) -> io::Result<()>,
        mut conflict: impl FnMut(&Path, &Path),
        mut error: impl FnMut(&Path, io::Error),
    ) {
        recover_publishes(directory, &mut draft, &mut conflict, &mut error);
    }
}

fn journal(directory: &Path, record: &PublishRecord) -> io::Result<(File, PathBuf)> {
    let mut file = tempfile::Builder::new()
        .prefix(STAGE_PREFIX)
        .tempfile_in(directory)?;
    file.as_file().try_lock().map_err(io::Error::from)?;
    serde_json::to_writer(&mut file, record)?;
    platform::sync_file(file.as_file())?;
    let path = file.path().with_extension("publish");
    let file = file.persist_noclobber(&path).map_err(|error| error.error)?;
    platform::sync_directory(directory)?;
    Ok((file, path))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Checkpoint {
    Write,
    Sync,
    Check,
    Replace,
    DirectorySync,
    Finished,
}

#[cfg(feature = "test-support")]
thread_local! {
    static TEST_CHECKPOINT: std::cell::Cell<Option<fn(Checkpoint)>> = const { std::cell::Cell::new(None) };
}

/// Observe a real publication from an integration test on the current thread.
#[cfg(feature = "test-support")]
pub fn with_checkpoints<T>(hook: fn(Checkpoint), run: impl FnOnce() -> T) -> T {
    struct Reset(Option<fn(Checkpoint)>);
    impl Drop for Reset {
        fn drop(&mut self) {
            TEST_CHECKPOINT.set(self.0);
        }
    }
    let _reset = Reset(TEST_CHECKPOINT.replace(Some(hook)));
    run()
}

/// A private checkpoint can be prepared on a worker and dropped if a newer
/// checkpoint wins. Installation uses the same publication as document saves.
pub struct StagedWrite {
    target: PathBuf,
    file: File,
    stage: tempfile::TempDir,
    digest: Option<[u8; 32]>,
}

impl StagedWrite {
    fn new(target: &Path) -> io::Result<Self> {
        let target = std::path::absolute(target)?;
        let mut builder = tempfile::Builder::new();
        builder.prefix(STAGE_PREFIX);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let stage = builder.tempdir_in(parent(&target))?;
        let mut options = File::options();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let file = options.open(stage.path().join("draft"))?;
        Ok(Self {
            target,
            file,
            stage,
            digest: None,
        })
    }

    pub fn stage(
        target: &Path,
        write: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> io::Result<Self> {
        create_directories(parent(target))?;
        let mut staged = Self::new(target)?;
        write(&mut staged.file)?;
        staged.digest = Some(digest(&staged.file)?);
        platform::sync_file(&staged.file)?;
        Ok(staged)
    }

    pub fn commit(self) -> io::Result<()> {
        let expected = file_identity(&self.target)?;
        Publisher::default()
            .install(self, expected.as_ref(), |_| Ok(()), &mut |_| Ok(()))?
            .checked()
    }
}

impl Publish {
    /// A caller with another durable copy can discard an unpublished stage.
    pub fn checked(self) -> io::Result<()> {
        match self {
            Self::Changed { draft, .. } => {
                draft.retire()?;
                Err(io::ErrorKind::AlreadyExists.into())
            }
            Self::Written { cleanup_error, .. } => cleanup_error.map_or(Ok(()), Err),
        }
    }
}

impl Publisher<'_> {
    fn install(
        self,
        staged: StagedWrite,
        expected: Option<&FileIdentity>,
        write: impl FnOnce(&mut File) -> io::Result<()>,
        checkpoint: &mut impl FnMut(Checkpoint) -> io::Result<()>,
    ) -> io::Result<Publish> {
        let StagedWrite {
            target,
            stage,
            mut file,
            digest: prepared_digest,
        } = staged;
        let parent = parent(&target);
        let directory = std::path::absolute(self.journal.unwrap_or(parent))?;
        create_directories(&directory)?;
        let draft = stage.path().join("draft");
        let backup = stage.path().join("original");
        let record = PublishRecord {
            target: target.clone(),
            expected: expected.copied(),
            stage: stage.path().to_owned(),
            draft_id: platform::file_id(&file, &file.metadata()?),
        };
        let (lock, log) = journal(&directory, &record)?;
        let stage = stage.keep();
        let prepared = (|| {
            let existing = entry(&target)?;
            let observed = existing.as_ref().map(FileIdentity::from_file).transpose()?;
            let matched = observed.as_ref() == expected;
            let digest = if let Some(digest) = prepared_digest {
                digest
            } else {
                if matched && let Some(existing) = existing {
                    platform::copy_access(&existing, &file)?;
                }
                #[cfg(unix)]
                if expected.is_none() {
                    use std::os::unix::fs::PermissionsExt as _;
                    file.set_permissions(fs::Permissions::from_mode(
                        fs::metadata(parent)?.permissions().mode() & 0o666,
                    ))?;
                }
                checkpoint(Checkpoint::Write)?;
                write(&mut file)?;
                let digest = digest(&file)?;
                checkpoint(Checkpoint::Sync)?;
                platform::sync_file(&file)?;
                digest
            };
            let mut ready = File::create_new(stage.join("ready"))?;
            ready.write_all(&digest)?;
            platform::sync_file(&ready)?;
            platform::sync_directory(&stage)?;
            platform::sync_directory(parent)?;
            Ok::<_, io::Error>((matched, FileIdentity::from_file(&file)?))
        })();
        drop(file);
        let (matched, identity) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                fs::remove_file(&draft)?;
                finish_record(&log, &record)?;
                return Err(error);
            }
        };

        checkpoint(Checkpoint::Check)?;
        // Between this look and the swap no other writer of ours puts a file there. Some disks
        // have no locks; what is displaced there is kept as a conflict.
        let turn = platform::turn_in(parent).ok();
        let actual = file_identity(&target)?;
        let refused = |actual, lock, log, record| Publish::Changed {
            actual,
            draft: RefusedDraft {
                _lock: lock,
                log,
                record,
            },
        };
        if !matched || actual.as_ref() != expected {
            return Ok(refused(actual, lock, log, record));
        }
        checkpoint(Checkpoint::Replace)?;
        let installed = match expected {
            Some(_) => platform::replace(&target, &draft, &backup),
            None => match platform::move_new(&draft, &target) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    return Ok(refused(file_identity(&target)?, lock, log, record));
                }
                result => result,
            },
        };
        if let Err(error) = installed {
            // Whatever this leaves is for the next start to recover.
            let _ = withdraw(&log, &record);
            return Err(error);
        }

        let identity = file_identity(&target)
            .ok()
            .flatten()
            .filter(|actual| identity.same_after_swap(*actual))
            .unwrap_or(identity);
        drop(turn);
        let mut conflict = None;
        let cleanup = (|| {
            checkpoint(Checkpoint::DirectorySync)?;
            platform::sync_directory(parent)?;
            platform::sync_directory(&stage)?;
            let displaced = if cfg!(unix) { &draft } else { &backup };
            if expected.is_some() {
                conflict = preserve_displaced(displaced, &record)?;
            }
            finish_record(&log, &record)?;
            checkpoint(Checkpoint::Finished)
        })();
        drop(lock);
        Ok(Publish::Written {
            identity,
            conflict,
            cleanup_error: cleanup.err(),
        })
    }
}

/// Take back a stage that the system refused to install. The caller still has
/// its content, as when writing the stage fails.
fn withdraw(log: &Path, record: &PublishRecord) -> io::Result<()> {
    let backup = record.stage.join("original");
    restore_original(&backup, &record.target)?;
    let staged = record.stage.join("draft");
    let id = match entry(&staged)? {
        Some(file) => platform::file_id(&file, &file.metadata()?),
        None => None,
    };
    // Keep the old file, and anything that is not the stage we wrote.
    if entry(&backup)?.is_some() || id.is_none() || id != record.draft_id {
        return Ok(());
    }
    fs::remove_file(&staged)?;
    finish_record(log, record)
}

/// ReplaceFileW can fail after naming the old file as the backup. Fill an empty
/// destination only, so a newer writer is safe.
fn restore_original(backup: &Path, target: &Path) -> io::Result<()> {
    if cfg!(target_os = "windows") && backup.is_file() && !target.try_exists()? {
        match platform::move_new(backup, target) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            result => result?,
        }
    }
    Ok(())
}

fn finish_record(log: &Path, record: &PublishRecord) -> io::Result<()> {
    remove_optional(&record.stage.join("ready"))?;
    match fs::remove_dir(&record.stage) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    platform::sync_directory(record.target.parent().unwrap())?;
    remove_optional(log)?;
    platform::sync_directory(log.parent().unwrap())
}

fn remove_optional(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn preserve_displaced(path: &Path, record: &PublishRecord) -> io::Result<Option<PathBuf>> {
    match file_identity(path) {
        Ok(None) => return Ok(None),
        Ok(Some(identity))
            if record
                .expected
                .is_some_and(|expected| identity.same_after_swap(expected)) =>
        {
            fs::remove_file(path)?;
            return Ok(None);
        }
        // Unreadable and non-regular entries also belong to the other writer.
        _ => {}
    }
    let target = &record.target;
    let stem = target.file_stem().unwrap_or_default();
    let extension = target.extension();
    let mut when = chrono::Local::now();
    loop {
        let suffix = l10n::conflict_suffix(&when.format("%Y-%m-%d %H-%M-%S%.3f").to_string());
        let mut name = stem.to_os_string();
        name.push(" ");
        name.push(&suffix);
        if let Some(extension) = extension {
            name.push(".");
            name.push(extension);
        }
        // Leave room for the suffix on file systems with a 255-unit limit.
        // For ordinary filenames, preserve the native stem exactly.
        if name.len() > 255 {
            let short: String = stem.to_string_lossy().chars().take(40).collect();
            name = short.into();
            name.push(" ");
            name.push(&suffix);
            if let Some(extension) = extension.filter(|extension| extension.len() < 32) {
                name.push(".");
                name.push(extension);
            }
        }
        let conflict = target.with_file_name(name);
        match platform::move_new(path, &conflict) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                when += chrono::TimeDelta::milliseconds(1);
            }
            result => {
                result?;
                return Ok(Some(conflict));
            }
        }
    }
}

/// Recover only recorded transactions, and skip transactions still held open
/// by another instance. The caller durably records draft bytes before we remove
/// their staged copy. The journal path is a stable key for retrying the import.
fn recover_publishes(
    directory: &Path,
    draft: &mut impl FnMut(&Path, &Path, Option<FileIdentity>, Vec<u8>) -> io::Result<()>,
    conflict: &mut impl FnMut(&Path, &Path),
    error: &mut impl FnMut(&Path, io::Error),
) {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        Err(e) => return error(directory, e),
    };
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(e) => {
                error(directory, e);
                continue;
            }
        };
        if path.extension().is_none_or(|ext| ext != "publish")
            || !path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .starts_with(STAGE_PREFIX)
        {
            continue;
        }
        let result = recover_publish(&path, draft, conflict);
        if let Err(e) = result {
            error(&path, e);
        }
    }
}

fn recover_publish(
    log: &Path,
    draft: &mut impl FnMut(&Path, &Path, Option<FileIdentity>, Vec<u8>) -> io::Result<()>,
    conflict: &mut impl FnMut(&Path, &Path),
) -> io::Result<()> {
    let lock = File::options().read(true).write(true).open(log)?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(error) => return Err(error.into()),
    }
    let record: PublishRecord = serde_json::from_reader(&lock)?;
    if !record.target.is_absolute()
        || record.stage.parent() != record.target.parent()
        || !record
            .stage
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(STAGE_PREFIX))
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let parent = record.target.parent().unwrap();
    // Commit either namespace state that survived the crash before cleanup.
    platform::sync_directory(parent)?;
    let staged = record.stage.join("draft");
    let backup = record.stage.join("original");
    match entry(&staged) {
        Ok(None) => {}
        Ok(Some(file)) if file.metadata()?.is_file() => {
            let id = platform::file_id(&file, &file.metadata()?);
            let mut bytes = Vec::new();
            let possibly_ours = id == record.draft_id || id.is_none() || record.draft_id.is_none();
            let complete = if possibly_ours {
                let ready = fs::read(record.stage.join("ready")).map_err(|error| {
                    if error.kind() == io::ErrorKind::NotFound {
                        io::ErrorKind::InvalidData.into()
                    } else {
                        error
                    }
                })?;
                if ready.len() != 32 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                (&file).read_to_end(&mut bytes)?;
                Sha256::digest(&bytes)[..] == ready
            } else {
                false
            };
            drop(file);
            if complete {
                restore_original(&backup, &record.target)?;
                draft(log, &record.target, record.expected, bytes)?;
                fs::remove_file(&staged)?;
            } else if id.is_some() && id == record.draft_id {
                return Err(io::ErrorKind::InvalidData.into());
            } else if let Some(copy) = preserve_displaced(&staged, &record)? {
                conflict(&record.target, &copy);
            }
        }
        _ => {
            if let Some(copy) = preserve_displaced(&staged, &record)? {
                conflict(&record.target, &copy);
            }
        }
    }
    if let Some(copy) = preserve_displaced(&backup, &record)? {
        conflict(&record.target, &copy);
    }
    finish_record(log, &record)
}
