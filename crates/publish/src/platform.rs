use std::{fs::File, io, path::Path};

#[cfg(target_family = "wasm")]
pub(super) use no_disk::*;
#[cfg(unix)]
pub(super) use unix::*;
#[cfg(target_os = "windows")]
pub(super) use windows::*;

#[cfg(unix)]
mod unix {
    use super::*;
    use std::{
        ffi::CString,
        os::unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    };

    pub(crate) fn open_entry(path: &Path) -> io::Result<File> {
        File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
    }

    pub(crate) fn file_id(file: &File, metadata: &std::fs::Metadata) -> Option<(u64, u128)> {
        let _ = file;
        (metadata.ino() != 0).then(|| (metadata.dev(), metadata.ino() as u128))
    }

    pub(crate) fn change_time(_: &File, metadata: &std::fs::Metadata) -> Option<i128> {
        Some(i128::from(metadata.ctime()) * 1_000_000_000 + i128::from(metadata.ctime_nsec()))
    }

    fn result(code: i32) -> io::Result<()> {
        if code == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub(crate) fn sync_file(file: &File) -> io::Result<()> {
        file.sync_all()
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn sync_file(file: &File) -> io::Result<()> {
        // F_FULLFSYNC also asks the storage device to flush its write cache.
        result(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_FULLFSYNC) })
    }

    pub fn sync_directory(path: &Path) -> io::Result<()> {
        let directory = File::open(path)?;
        directory.sync_all()?;
        sync_file(&directory)
    }

    /// The permissions, and the owner where this account may give files away.
    #[cfg(not(target_os = "macos"))]
    pub(crate) fn copy_access(from: &File, to: &File) -> io::Result<()> {
        let from = from.metadata()?;
        match std::os::unix::fs::fchown(to, Some(from.uid()), Some(from.gid())) {
            Err(error) if error.kind() != io::ErrorKind::PermissionDenied => return Err(error),
            _ => {}
        }
        to.set_permissions(from.permissions())
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn copy_access(from: &File, to: &File) -> io::Result<()> {
        result(unsafe {
            libc::fcopyfile(
                from.as_raw_fd(),
                to.as_raw_fd(),
                std::ptr::null_mut(),
                libc::COPYFILE_METADATA,
            )
        })
    }

    /// Until it is dropped, nobody else who asks for it gets it, in any process.
    pub(crate) fn turn_in(folder: &Path) -> io::Result<File> {
        let folder = File::open(folder)?;
        folder.lock()?;
        Ok(folder)
    }

    #[cfg(not(target_os = "macos"))]
    use libc::{RENAME_EXCHANGE as SWAP, RENAME_NOREPLACE as ONLY_NEW};
    #[cfg(target_os = "macos")]
    use std::os::unix::io::AsRawFd;

    #[cfg(target_os = "macos")]
    use libc::{RENAME_EXCL as ONLY_NEW, RENAME_SWAP as SWAP};

    fn rename(from: &Path, to: &Path, flags: u32) -> io::Result<()> {
        let from = CString::new(from.as_os_str().as_bytes())?;
        let to = CString::new(to.as_os_str().as_bytes())?;
        let (from, to) = (from.as_ptr(), to.as_ptr());
        #[cfg(target_os = "macos")]
        let done = unsafe { libc::renamex_np(from, to, flags) };
        #[cfg(not(target_os = "macos"))]
        let done = unsafe { libc::renameat2(libc::AT_FDCWD, from, libc::AT_FDCWD, to, flags) };
        result(done)
    }

    pub(crate) fn replace(target: &Path, draft: &Path, _backup: &Path) -> io::Result<()> {
        rename(draft, target, SWAP)
    }

    pub(crate) fn move_new(from: &Path, to: &Path) -> io::Result<()> {
        rename(from, to, ONLY_NEW)
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::{
        os::windows::{
            ffi::OsStrExt,
            fs::OpenOptionsExt,
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
        },
        ptr::{null, null_mut},
    };

    use sha2::{Digest, Sha256};
    use windows_sys::Win32::{
        Foundation::WAIT_FAILED,
        Storage::FileSystem::{
            FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_ID_INFO, FileBasicInfo, FileIdInfo, GetFileInformationByHandleEx,
            MOVEFILE_WRITE_THROUGH, MoveFileExW, ReplaceFileW,
        },
        System::Threading::{CreateMutexW, INFINITE, ReleaseMutex, WaitForSingleObject},
    };

    pub(crate) fn open_entry(path: &Path) -> io::Result<File> {
        File::options()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }

    pub(crate) fn file_id(file: &File, _: &std::fs::Metadata) -> Option<(u64, u128)> {
        let mut info = FILE_ID_INFO::default();
        let found = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                std::ptr::from_mut(&mut info).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        };
        (found != 0).then(|| {
            (
                info.VolumeSerialNumber,
                u128::from_le_bytes(info.FileId.Identifier),
            )
        })
    }

    pub(crate) fn change_time(file: &File, _: &std::fs::Metadata) -> Option<i128> {
        let mut info = FILE_BASIC_INFO::default();
        let found = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileBasicInfo,
                std::ptr::from_mut(&mut info).cast(),
                size_of::<FILE_BASIC_INFO>() as u32,
            )
        };
        (found != 0).then(|| i128::from(info.ChangeTime))
    }

    fn result(code: i32) -> io::Result<()> {
        if code == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub(crate) fn sync_file(file: &File) -> io::Result<()> {
        file.sync_all()
    }

    pub fn sync_directory(path: &Path) -> io::Result<()> {
        File::options()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?
            .sync_all()
    }

    // ReplaceFileW merges the destination's access control and attributes.
    pub(crate) fn copy_access(_: &File, _: &File) -> io::Result<()> {
        Ok(())
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain([0]).collect()
    }

    pub(crate) struct Turn(OwnedHandle);

    impl Drop for Turn {
        fn drop(&mut self) {
            unsafe { ReleaseMutex(self.0.as_raw_handle()) };
        }
    }

    /// Until it is dropped, nobody else who asks for it gets it, in any process. A folder cannot
    /// be locked here, so the lock has its name.
    pub(crate) fn turn_in(folder: &Path) -> io::Result<Turn> {
        let folder = folder.canonicalize()?;
        let hash = Sha256::digest(folder.as_os_str().as_encoded_bytes());
        let name = wide(Path::new(&format!("Local\\folio-publish-{hash:x}")));
        let mutex = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if mutex.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mutex = unsafe { OwnedHandle::from_raw_handle(mutex) };
        if unsafe { WaitForSingleObject(mutex.as_raw_handle(), INFINITE) } == WAIT_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Turn(mutex))
    }

    pub(crate) fn replace(target: &Path, draft: &Path, backup: &Path) -> io::Result<()> {
        let (target, draft, backup) = (wide(target), wide(draft), wide(backup));
        result(unsafe {
            ReplaceFileW(
                target.as_ptr(),
                draft.as_ptr(),
                backup.as_ptr(),
                0,
                null_mut(),
                null_mut(),
            )
        })
    }

    pub(crate) fn move_new(from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (wide(from), wide(to));
        result(unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) })
    }
}

/// A web page has no disk to write to.
#[cfg(target_family = "wasm")]
mod no_disk {
    use super::*;

    fn none<T>() -> io::Result<T> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub(crate) fn open_entry(_: &Path) -> io::Result<File> {
        none()
    }

    pub(crate) fn file_id(_: &File, _: &std::fs::Metadata) -> Option<(u64, u128)> {
        None
    }

    pub(crate) fn change_time(_: &File, _: &std::fs::Metadata) -> Option<i128> {
        None
    }

    pub(crate) fn sync_file(_: &File) -> io::Result<()> {
        none()
    }

    pub fn sync_directory(_: &Path) -> io::Result<()> {
        none()
    }

    pub(crate) fn copy_access(_: &File, _: &File) -> io::Result<()> {
        none()
    }

    pub(crate) fn turn_in(_: &Path) -> io::Result<File> {
        none()
    }

    pub(crate) fn replace(_: &Path, _: &Path, _: &Path) -> io::Result<()> {
        none()
    }

    pub(crate) fn move_new(_: &Path, _: &Path) -> io::Result<()> {
        none()
    }
}
