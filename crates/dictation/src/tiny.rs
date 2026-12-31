//! TinyASR, which listens on every computer.
use std::{iter, thread};

use async_channel::{Receiver, Sender};
use languages::{language_name, person_languages};
use tinyasr::{Models, Options, Word};

use crate::{Event, Language, Problem};

mod packs;

use packs::{Files, PACKS, Pack, find};

/// More threads than this save little time and cost the computer more.
const THREADS: usize = 2;
/// Its larger steps keep more on the stack than Windows gives a thread.
const STACK: usize = 8 << 20;

/// What was said, or the end of it.
pub struct Said(Sender<Option<Vec<i16>>>);

impl Said {
    pub fn push(&self, samples: &[i16]) {
        _ = self.0.try_send(Some(samples.to_vec()));
    }

    pub fn finish(&self) {
        _ = self.0.try_send(None);
    }
}

pub fn start(tag: Option<&str>) -> Result<(Said, Receiver<Event>), Problem> {
    let (pack, language) = wanted(tag).ok_or(Problem::NoLanguage)?;
    let Some(files) = pack.files() else {
        return Err(pack.download().unwrap_or(Problem::Downloading));
    };
    let (said, hears) = async_channel::unbounded();
    let (tells, events) = async_channel::unbounded();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            if let Err(error) = listen(&files, language, &hears, &tells) {
                _ = tells.try_send(Event::Failed(Problem::Other(error)));
            }
        })
        .map_err(|error| Problem::Other(error.to_string()))?;
    Ok((Said(said), events))
}

/// Without a tag it is the language of the system.
fn wanted(tag: Option<&str>) -> Option<(&'static Pack, &'static str)> {
    match tag {
        Some(tag) => find(tag),
        None => find(person_languages().first()?),
    }
}

/// Until the end of what is said, or until nobody waits for it.
fn listen(
    files: &Files,
    language: &str,
    hears: &Receiver<Option<Vec<i16>>>,
    tells: &Sender<Event>,
) -> Result<(), String> {
    let mut models = Models::load_file(&files.speech, &files.voice)?;
    let threads = thread::available_parallelism().map_or(1, usize::from);
    models.set_threads(threads.min(THREADS));
    let mut session = tinyasr::Session::new(&models, code(language), Options::default())?;
    _ = tells.try_send(Event::Ready);
    let mut is_first = true;
    while let Ok(said) = hears.recv_blocking() {
        let mut samples = Vec::new();
        let mut is_over = false;
        // What came while it was busy goes together.
        for said in iter::once(said).chain(iter::from_fn(|| hears.try_recv().ok())) {
            match said {
                Some(said) => samples.extend(said.into_iter().map(|one| f32::from(one) / 32768.)),
                None => is_over = true,
            }
        }
        let mut heard = session.push(&samples);
        if is_over {
            heard.extend(session.finish());
        }
        for event in heard {
            _ = tells.try_send(match event {
                tinyasr::Event::Commit(words) => {
                    let text = written(words.iter(), is_first);
                    is_first &= words.is_empty();
                    Event::Phrase(text)
                }
                tinyasr::Event::Partial { open, tail } => {
                    Event::Hypothesis(written(open.iter().chain(&tail), is_first))
                }
                _ => continue,
            });
        }
        if is_over {
            _ = tells.try_send(Event::Finished);
            break;
        }
    }
    Ok(())
}

/// The words with the spaces between them, also the one after what is there.
fn written<'a>(words: impl Iterator<Item = &'a Word>, is_first: bool) -> String {
    let mut text = String::new();
    for word in words {
        if !word.join && !(is_first && text.is_empty()) {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    text
}

/// What TinyASR calls a language.
fn code(tag: &str) -> &str {
    match tag {
        "nb" => "no-Bokmål",
        "nn" => "no-Nynorsk",
        "ku" => "ku-Kurmanji",
        "ckb" => "ku-Sorani",
        _ => tag,
    }
}

/// Downloads the language, unless this computer has it.
pub fn prepare(tag: Option<&str>) {
    if let Some((pack, _)) = wanted(tag)
        && pack.files().is_none()
    {
        pack.download();
    }
}

/// Every language that it knows.
pub fn languages() -> Vec<Language> {
    let tags = PACKS.iter().flat_map(|pack| pack.languages);
    tags.map(|&tag| Language {
        tag: tag.into(),
        name: name(tag),
    })
    .collect()
}

fn name(tag: &str) -> String {
    match tag {
        // Computers name it like `ckb`, or as if there was one Kurdish.
        "ku" => "Kurdî (Kurmancî)".into(),
        // Windows does not know it.
        "yue" if cfg!(windows) => "廣東話".into(),
        _ => language_name(tag).unwrap_or_else(|| tag.into()),
    }
}

/// The tag among [languages] of one that was chosen.
pub fn own_tag(tag: &str) -> Option<&'static str> {
    find(tag).map(|(_, own)| own)
}
