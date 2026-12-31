//! Windows starts the app again for every document opened from Explorer. The
//! new process hands its paths to the one already running, so one process
//! owns the session and the unsaved drafts. A Mac does this itself.
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{self, Read as _, Write as _},
    mem::ManuallyDrop,
    os::windows::{
        fs::OpenOptionsExt as _,
        io::{AsRawHandle as _, FromRawHandle as _},
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::Duration,
};

use crate::app::Request;
use async_channel::Sender;
use sha2::{Digest as _, Sha256};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_PIPE_BUSY, ERROR_SUCCESS, INVALID_HANDLE_VALUE, LocalFree},
    Security::{
        Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT},
        EqualSid, GetTokenInformation, IsWellKnownSid, OWNER_SECURITY_INFORMATION, TOKEN_QUERY,
        TOKEN_USER, TokenUser, WinBuiltinAdministratorsSid,
    },
    Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, SECURITY_IDENTIFICATION,
    },
    System::{
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
            PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
        },
        Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken},
    },
    UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Tells the installer that the app is open, until the process ends.
pub fn mark_running(name: &str) {
    // SAFETY: a terminated name; the system closes the handle at exit.
    unsafe { CreateMutexW(null(), 0, wide(name).as_ptr()) };
}

/// Sends `request` to `requests`, here or in the process that already uses
/// this data `directory`. True if this process can end: another one has the
/// request, or nothing was open to close.
pub fn hand_over(directory: &Path, request: Request, requests: &Sender<Request>) -> bool {
    let id = Sha256::digest(directory.as_os_str().as_encoded_bytes());
    let name = format!(r"\\.\pipe\synckhub-app-{id:x}");
    let paths: Vec<_> = match request {
        Request::Close => {
            let _ = send(&name, None);
            return true;
        }
        Request::Open(paths) => paths
            .into_iter()
            .map(|path| match path.to_str() {
                // A link that the app opens is no path.
                Some(link) if link.contains("://") => path,
                _ => std::path::absolute(&path).unwrap_or(path),
            })
            .collect(),
    };
    if !listen(&name, requests.clone()) && send(&name, Some(&paths)).is_ok() {
        return true;
    }
    let _ = requests.try_send(Request::Open(paths));
    false
}

/// False if another process already listens.
fn listen(name: &str, requests: Sender<Request>) -> bool {
    // SAFETY: a terminated name and the default security: only this user and
    // administrators can write.
    let pipe = unsafe {
        CreateNamedPipeW(
            wide(name).as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            64 * 1024,
            0,
            null(),
        )
    };
    if pipe == INVALID_HANDLE_VALUE {
        return false;
    }
    let pipe = pipe as usize;
    std::thread::spawn(move || {
        let pipe = pipe as *mut std::ffi::c_void;
        // SAFETY: the handle stays open for the life of the process.
        let mut file = ManuallyDrop::new(unsafe { File::from_raw_handle(pipe) });
        while !requests.is_closed() {
            // SAFETY: as above. A client that connected first is no error,
            // and any other failure shows in the read.
            unsafe { ConnectNamedPipe(pipe, null_mut()) };
            let mut message = Vec::new();
            if file.read_to_end(&mut message).is_ok()
                && let Ok(paths) = serde_json::from_slice::<Option<Vec<OsString>>>(&message)
            {
                let _ = requests.try_send(match paths {
                    Some(paths) => Request::Open(paths.into_iter().map(PathBuf::from).collect()),
                    None => Request::Close,
                });
            }
            // SAFETY: as above.
            unsafe { DisconnectNamedPipe(pipe) };
        }
    });
    true
}

/// The paths to open, or none to close.
fn send(name: &str, paths: Option<&[PathBuf]>) -> io::Result<()> {
    let message = serde_json::to_vec(&paths.map(|paths| {
        paths
            .iter()
            .map(|path| path.as_os_str())
            .collect::<Vec<_>>()
    }))?;
    let mut tries = 0;
    let mut pipe = loop {
        match OpenOptions::new()
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(name)
        {
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && tries < 100 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            result => break result?,
        }
    };
    if !is_ours(&pipe) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    // SAFETY: lets the running app, which gets the request, come to the front.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    pipe.write_all(&message)
}

/// Whether this user, or an administrator, made the pipe. Its name is no
/// secret, so another person on this computer could make it first.
fn is_ours(pipe: &File) -> bool {
    let (mut owner, mut descriptor, mut token) = (null_mut(), null_mut(), null_mut());
    // The user's identifier follows the structure in the same buffer.
    let mut user = [0_u64; 32];
    let mut length = 0;
    // SAFETY: valid handles, and pointers to locals that outlive the calls.
    // `owner` points into `descriptor`, which is freed last.
    unsafe {
        let known = GetSecurityInfo(
            pipe.as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        ) == ERROR_SUCCESS
            && OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) != 0;
        let ours = known
            && GetTokenInformation(
                token,
                TokenUser,
                user.as_mut_ptr().cast(),
                size_of_val(&user) as u32,
                &mut length,
            ) != 0
            && (EqualSid(owner, (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid) != 0
                || IsWellKnownSid(owner, WinBuiltinAdministratorsSid) != 0);
        if !token.is_null() {
            CloseHandle(token);
        }
        LocalFree(descriptor);
        ours
    }
}

#[cfg(test)]
#[test]
fn later_processes_hand_their_requests_to_the_first() {
    let directory = tempfile::tempdir().unwrap();
    let (first, received) = async_channel::unbounded();
    let (second, other) = async_channel::unbounded();
    let agreement = directory.path().join("Señora 契約.folio");
    let opened = || match received.recv_blocking().unwrap() {
        Request::Open(paths) => paths,
        Request::Close => panic!("asked to close"),
    };
    // Nothing is open yet, and closing it opens nothing.
    assert!(hand_over(directory.path(), Request::Close, &second));
    assert!(!hand_over(directory.path(), Request::Open(vec![]), &first));
    assert!(opened().is_empty());
    for _ in 0..3 {
        let open = Request::Open(vec![agreement.clone()]);
        assert!(hand_over(directory.path(), open, &second));
    }
    for _ in 0..3 {
        assert_eq!(opened(), std::slice::from_ref(&agreement));
    }
    assert!(hand_over(directory.path(), Request::Close, &second));
    assert!(matches!(received.recv_blocking().unwrap(), Request::Close));
    assert!(other.is_empty());
}
