//! The engines of macOS, which only Swift reaches.
use std::{ffi::c_void, ptr::NonNull, slice};

use async_channel::{Receiver, Sender};

use crate::{Event, Language, Problem};

type Pointer = *mut c_void;
type Callback = unsafe extern "C" fn(Pointer, i32, *const u8, usize);

unsafe extern "C" {
    fn dictation_start(tag: *const u8, len: usize, context: Pointer, hear: Callback) -> Pointer;
    fn dictation_push(session: Pointer, samples: *const i16, count: usize);
    fn dictation_finish(session: Pointer);
    fn dictation_cancel_and_release(session: Pointer);
    fn dictation_prepare(tag: *const u8, len: usize);
    fn dictation_languages(context: Pointer, hear: Callback);
}

/// The session on the Swift side, which ends with it.
pub struct Session(NonNull<c_void>);

impl Session {
    pub fn push(&self, samples: &[i16]) {
        unsafe { dictation_push(self.0.as_ptr(), samples.as_ptr(), samples.len()) };
    }

    pub fn finish(&self) {
        unsafe { dictation_finish(self.0.as_ptr()) };
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { dictation_cancel_and_release(self.0.as_ptr()) };
    }
}

/// What Swift tells until its last event, which takes the context back.
fn told() -> (Pointer, Receiver<Event>) {
    let (tells, told) = async_channel::unbounded();
    (Box::into_raw(Box::new(tells)).cast(), told)
}

unsafe extern "C" fn hear(context: Pointer, event: i32, bytes: *const u8, len: usize) {
    let context = context.cast::<Sender<Event>>();
    let text = || match bytes.is_null() {
        true => String::new(),
        // Borrowed only for this call.
        false => String::from_utf8_lossy(unsafe { slice::from_raw_parts(bytes, len) }).into(),
    };
    let (event, is_last) = match event {
        0 => (Event::Ready, false),
        1 => (Event::Hypothesis(text()), false),
        2 => (Event::Phrase(text()), false),
        3 => (Event::Finished, true),
        4 => (Event::Failed(Problem::Downloading), true),
        5 => (Event::Failed(Problem::Unavailable), true),
        6 => (Event::Failed(Problem::Denied), true),
        7 => (Event::Failed(Problem::Off), true),
        _ => (Event::Failed(Problem::Other(text())), true),
    };
    _ = unsafe { &*context }.try_send(event);
    if is_last {
        drop(unsafe { Box::from_raw(context) });
    }
}

/// An empty tag is the language of the system.
pub fn start(tag: &str) -> (Session, Receiver<Event>) {
    let (context, told) = told();
    let session = unsafe { dictation_start(tag.as_ptr(), tag.len(), context, hear) };
    (Session(NonNull::new(session).unwrap()), told)
}

/// Downloads the language, unless this Mac has it or the newer engine lacks it.
pub fn prepare(tag: &str) {
    unsafe { dictation_prepare(tag.as_ptr(), tag.len()) };
}

/// What both engines know.
pub async fn languages() -> Vec<Language> {
    let (context, told) = told();
    unsafe { dictation_languages(context, hear) };
    let mut languages = Vec::new();
    while let Ok(Event::Phrase(line)) = told.recv().await {
        languages.extend(line.split_once('\t').map(|(tag, name)| Language {
            tag: tag.to_owned(),
            name: name.to_owned(),
        }));
    }
    languages
}
