use object::{Object, ObjectKind, read::ReadCache};
use std::{
    fs::{self, File, Metadata},
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    modified: SystemTime,
    size: u64,
    #[cfg(target_os = "macos")]
    file_id: (u64, u64),
}

impl Identity {
    fn read(path: &Path) -> Option<Self> {
        Self::from_metadata(&fs::metadata(path).ok()?)
    }

    fn from_metadata(metadata: &Metadata) -> Option<Self> {
        if !metadata.is_file() {
            return None;
        }
        #[cfg(target_os = "macos")]
        use std::os::unix::fs::MetadataExt;
        #[cfg(target_os = "macos")]
        if metadata.mode() & 0o111 == 0 {
            return None;
        }
        Some(Self {
            modified: metadata.modified().ok()?,
            size: metadata.len(),
            #[cfg(target_os = "macos")]
            file_id: (metadata.dev(), metadata.ino()),
        })
    }
}

pub struct Installation {
    path: PathBuf,
    running: Identity,
}

impl Installation {
    pub fn running() -> Option<Self> {
        let path = std::env::current_exe().ok()?;
        #[cfg(target_os = "macos")]
        bundle_at(&path)?;
        Self::at(path)
    }

    fn at(path: PathBuf) -> Option<Self> {
        let running = Identity::read(&path)?;
        Some(Self { path, running })
    }

    pub fn update(&self, previous: Option<&Update>) -> Option<Update> {
        let identity = Identity::read(&self.path)?;
        if identity == self.running {
            return None;
        }
        if let Some(previous) = previous.filter(|previous| previous.identity == identity) {
            return Some(previous.clone());
        }

        let file = File::open(&self.path).ok()?;
        if Identity::from_metadata(&file.metadata().ok()?)? != identity
            || !complete_executable(file, identity.size)
            || Identity::read(&self.path)? != identity
        {
            return None;
        }
        Some(Update {
            path: self.path.clone(),
            identity,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Update {
    pub path: PathBuf,
    identity: Identity,
}

impl Update {
    pub fn still_installed(&self) -> bool {
        Identity::read(&self.path) == Some(self.identity)
    }
}

pub fn watch<W: 'static>(
    installation: Installation,
    window: &gpui_kit::Window,
    cx: &gpui_kit::Context<W>,
    changed: fn(&mut W, Option<Update>, &mut gpui_kit::Context<W>),
) {
    cx.spawn_in(window, async move |entity, cx| {
        let mut installation = installation;
        let mut previous = None;
        loop {
            let background = cx.background_executor();
            background.timer(std::time::Duration::from_secs(10)).await;
            (installation, previous) = background
                .spawn(async move {
                    let update = installation.update(previous.as_ref());
                    (installation, update)
                })
                .await;
            if !matches!(
                cx.update(|_, cx| entity.update(cx, |workspace, cx| {
                    changed(workspace, previous.clone(), cx);
                })),
                Ok(Ok(()))
            ) {
                break;
            }
        }
    })
    .detach();
}

fn within_file((offset, size): (u64, u64), len: u64) -> bool {
    offset.checked_add(size).is_some_and(|end| end <= len)
}

#[cfg(target_os = "macos")]
fn complete_executable(file: File, len: u64) -> bool {
    use object::{
        FileKind, LittleEndian, ObjectSegment,
        read::macho::{FatArch, MachOFatFile32, MachOFatFile64, MachOFile64},
    };

    fn complete_image<'data>(image: impl Object<'data>, len: u64) -> bool {
        image.kind() == ObjectKind::Executable
            && image.entry() != 0
            && image.segments().any(|segment| segment.file_range().1 != 0)
            && image
                .segments()
                .all(|segment| within_file(segment.file_range(), len))
    }

    fn complete_slices(file: &ReadCache<File>, len: u64, arches: &[impl FatArch]) -> bool {
        !arches.is_empty()
            && arches.iter().all(|arch| {
                let (offset, size) = arch.file_range();
                within_file((offset, size), len)
                    && MachOFile64::<LittleEndian, _>::parse(file.range(offset, size))
                        .is_ok_and(|image| complete_image(image, size))
            })
    }

    let file = ReadCache::new(file);
    match FileKind::parse(&file) {
        Ok(FileKind::MachO64) => MachOFile64::<LittleEndian, _>::parse(&file)
            .is_ok_and(|image| complete_image(image, len)),
        Ok(FileKind::MachOFat32) => {
            MachOFatFile32::parse(&file).is_ok_and(|fat| complete_slices(&file, len, fat.arches()))
        }
        Ok(FileKind::MachOFat64) => {
            MachOFatFile64::parse(&file).is_ok_and(|fat| complete_slices(&file, len, fat.arches()))
        }
        _ => false,
    }
}

#[cfg(target_os = "windows")]
fn complete_executable(file: File, len: u64) -> bool {
    use object::{
        FileKind, LittleEndian as LE,
        pe::{IMAGE_DIRECTORY_ENTRY_SECURITY, IMAGE_FILE_EXECUTABLE_IMAGE},
        read::pe::{ImageNtHeaders, ImageOptionalHeader, PeFile, PeFile32, PeFile64},
    };

    fn complete_pe<'data, Pe: ImageNtHeaders>(
        image: PeFile<'data, Pe, &'data ReadCache<File>>,
        len: u64,
    ) -> bool {
        let header = image.nt_headers();
        image.kind() == ObjectKind::Executable
            && header
                .file_header()
                .characteristics
                .get(LE)
                .contains(IMAGE_FILE_EXECUTABLE_IMAGE)
            && header.optional_header().address_of_entry_point() != 0
            && !image.section_table().is_empty()
            && image.section_table().iter().all(|section| {
                within_file(
                    (
                        section.pointer_to_raw_data.get(LE).into(),
                        section.size_of_raw_data.get(LE).into(),
                    ),
                    len,
                )
            })
            && image
                .data_directories()
                .get(IMAGE_DIRECTORY_ENTRY_SECURITY)
                .is_none_or(|directory| {
                    // This directory gives a file offset, outside the mapped sections.
                    let (offset, size) = directory.address_range();
                    within_file((offset.into(), size.into()), len)
                })
    }

    let file = ReadCache::new(file);
    match FileKind::parse(&file) {
        Ok(FileKind::Pe32) => PeFile32::parse(&file).is_ok_and(|image| complete_pe(image, len)),
        Ok(FileKind::Pe64) => PeFile64::parse(&file).is_ok_and(|image| complete_pe(image, len)),
        _ => false,
    }
}

#[cfg(target_os = "macos")]
fn bundle_at(executable: &Path) -> Option<&Path> {
    let bundle = executable.ancestors().nth(3)?;
    (bundle.extension()? == "app"
        && executable.parent()?.strip_prefix(bundle).ok()? == Path::new("Contents/MacOS"))
    .then_some(bundle)
}

#[cfg(target_os = "macos")]
pub fn relaunch(executable: &Path) -> std::io::Result<()> {
    use std::{
        io,
        os::unix::process::CommandExt,
        process::{self, Command, Stdio},
    };

    let bundle =
        bundle_at(executable).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut command = Command::new("/bin/sh");
    command
        .args([
            "-c",
            "pid=$1; shift; while kill -0 \"$pid\" 2>/dev/null; do /bin/sleep 0.1; done; \
             exec /usr/bin/open -n \"$@\"",
            "restart",
        ])
        .arg(process::id().to_string())
        .process_group(0);
    #[cfg(debug_assertions)]
    if let Some(trigger) = std::env::var_os("APP_RESTART_CLICK") {
        command.arg("-g");
        for (name, value) in [
            ("HOME=", std::env::var_os("HOME")),
            ("APP_RESTART_CLICK=", Some(trigger)),
        ] {
            if let Some(value) = value {
                let mut assignment = std::ffi::OsString::from(name);
                assignment.push(value);
                command.arg("--env").arg(assignment);
            }
        }
    }
    command
        .arg(bundle)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

impl Update {
    /// An update already installed at `path`, for apps' tests.
    #[doc(hidden)]
    pub fn at(path: PathBuf) -> Self {
        Self {
            identity: Identity::read(&path).unwrap(),
            path,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_only_complete_replacements() {
        let temporary = tempfile::tempdir().unwrap();
        let executable = std::env::current_exe().unwrap();
        let installed = temporary.path().join(executable.file_name().unwrap());
        let size = fs::copy(&executable, &installed).unwrap();
        let installation = Installation::at(installed.clone()).unwrap();
        assert!(installation.update(None).is_none());

        fs::remove_file(&installed).unwrap();
        assert!(installation.update(None).is_none());
        fs::copy(&executable, &installed).unwrap();
        File::options()
            .write(true)
            .open(&installed)
            .unwrap()
            .set_len(size / 2)
            .unwrap();
        assert!(installation.update(None).is_none());

        fs::copy(executable, &installed).unwrap();
        File::options()
            .write(true)
            .open(&installed)
            .unwrap()
            .set_modified(SystemTime::now() + std::time::Duration::from_secs(2))
            .unwrap();
        let update = installation.update(None).unwrap();
        assert!(update.still_installed());
        fs::remove_file(installed).unwrap();
        assert!(installation.update(Some(&update)).is_none());
        assert!(!update.still_installed());
    }
}
