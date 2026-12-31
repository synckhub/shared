use std::{ffi::c_void, path::PathBuf, ptr::NonNull, sync::OnceLock};

use async_channel::Sender;
use libloading::Library;

use super::{Action, Availability, Error, Generation, Model, Request, Unsupported, Update};

const FILE: &str = "libLocalAI.dylib";
type Context = *mut c_void;
type Callback = unsafe extern "C" fn(Context, i32, *const u8, usize);
type Start = unsafe extern "C" fn(*const u8, usize, bool, Context, Callback) -> Context;

/// What is written in Swift, for the parts of macOS that offer nothing else.
/// The bundle provides the signed library. Cargo runs the same library from its
/// own build directory when running a binary outside a bundle.
pub(crate) fn library() -> Option<&'static Library> {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    let open = || {
        let path = bridge_path().unwrap_or_else(|| PathBuf::from(env!("LOCAL_AI_BUILD_LIBRARY")));
        unsafe { Library::new(path) }.ok()
    };
    LIBRARY.get_or_init(open).as_ref()
}

struct Bridge {
    availability: unsafe extern "C" fn() -> i32,
    start: Start,
    cancel_and_release: unsafe extern "C" fn(Context),
}

impl Bridge {
    fn load() -> Option<Self> {
        let library = library()?;
        unsafe {
            Some(Self {
                availability: *library.get(b"local_model_availability\0").ok()?,
                start: *library.get(b"local_model_start\0").ok()?,
                cancel_and_release: *library.get(b"local_model_cancel_and_release\0").ok()?,
            })
        }
    }
}

fn bridge_path() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    let macos = executable.parent()?;
    let contents = macos.parent()?;
    (macos.ends_with("MacOS") && contents.ends_with("Contents"))
        .then(|| contents.join("Frameworks").join(FILE))
}

fn availability(code: i32) -> Availability {
    match code {
        0 => Availability::Ready,
        1 => Availability::NeedsDownload,
        2 => Availability::Unsupported(Unsupported::EnableAppleIntelligence),
        3 => Availability::Unsupported(Unsupported::IneligibleMac),
        4 => Availability::Unsupported(Unsupported::OldMac),
        _ => Availability::Unsupported(Unsupported::Platform),
    }
}

pub(super) struct MacModel;

impl Model for MacModel {
    fn availability(&self) -> Availability {
        Bridge::load().map_or_else(
            || Availability::Unsupported(Unsupported::Platform),
            |bridge| availability(unsafe { (bridge.availability)() }),
        )
    }

    fn generate(&self, request: &Request<'_>) -> Result<Generation, Error> {
        let bridge = Bridge::load().ok_or(Error::Unavailable(self.availability()))?;
        let (sender, receiver) = async_channel::unbounded();
        let context = Box::into_raw(Box::new(sender));
        let prompt = request.prompt();
        // Swift copies the prompt before returning, and releases Rust's
        // callback context through the terminal event even on cancellation.
        let handle = unsafe {
            (bridge.start)(
                prompt.as_ptr(),
                prompt.len(),
                request.action == Action::Rewrite,
                context.cast(),
                receive,
            )
        };
        let Some(handle) = NonNull::new(handle) else {
            // A null handle guarantees Swift did not start or call back.
            drop(unsafe { Box::from_raw(context) });
            return Err(Error::Unavailable(self.availability()));
        };
        Ok(Generation::new(receiver, move || unsafe {
            (bridge.cancel_and_release)(handle.as_ptr());
        }))
    }
}

unsafe extern "C" fn receive(context: Context, status: i32, bytes: *const u8, len: usize) {
    let context = context.cast::<Sender<Update>>();
    if !bytes.is_null() {
        // The buffer is borrowed only for this call. Copy it before returning.
        let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
        if let Ok(text) = std::str::from_utf8(bytes) {
            let _ = unsafe { &*context }.try_send(Update::Text(text.to_owned()));
        }
    } else {
        // The terminal call is the last one and takes back the sender.
        let sender = unsafe { Box::from_raw(context) };
        let result = match status {
            0 => Ok(()),
            1..=5 => Err(Error::Unavailable(availability(status))),
            6 => Err(Error::TooLong),
            7 => Err(Error::Refused),
            9 => Err(Error::Cancelled),
            _ => Err(Error::Failed),
        };
        let _ = sender.try_send(Update::Done(result));
    }
}
