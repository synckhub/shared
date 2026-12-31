//! Speech to text on the computer itself. An app gives the microphone and shows
//! the words, and this has everything between them, so that dictation is the same
//! in every app.
#[cfg(target_os = "macos")]
mod apple;
mod places;
mod tiny;

use std::{fmt, mem};

use async_channel::{Receiver, Sender};
use languages::{language_name, person_languages};
pub use places::{Edit, Places, difference};
use serde::{Deserialize, Serialize};

/// What the microphone gives: 16-bit samples of one channel.
pub const SAMPLE_RATE: u32 = 16_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Engine {
    #[default]
    Apple,
    TinyAsr,
}

impl Engine {
    /// Only a Mac has a choice.
    pub const HERE: &[Self] = match cfg!(target_os = "macos") {
        true => &[Self::Apple, Self::TinyAsr],
        false => &[Self::TinyAsr],
    };

    /// The one that listens on this computer, whatever settings copied from a Mac
    /// say.
    pub fn here(self) -> Self {
        match cfg!(target_os = "macos") {
            true => self,
            false => Self::TinyAsr,
        }
    }

    /// Someone chose this language. The computer downloads what it lacks for it.
    /// Without one it is that of the system.
    pub fn prepare(self, tag: Option<&str>) {
        match self.here() {
            #[cfg(target_os = "macos")]
            Self::Apple => apple::prepare(tag.unwrap_or_default()),
            _ => tiny::prepare(tag),
        }
    }

    /// What it can hear, by name.
    pub async fn languages(self) -> Vec<Language> {
        let mut languages = match self.here() {
            #[cfg(target_os = "macos")]
            Self::Apple => apple::languages().await,
            _ => tiny::languages(),
        };
        languages.sort_by(|a, b| a.name.cmp(&b.name));
        languages
    }

    /// The languages to choose from, of which `chosen` already are. One that was
    /// chosen for the other engine keeps its tag: `es-MX` stands for the Spanish of
    /// TinyASR. One that this engine lacks can still be taken away.
    pub fn offered(self, known: &[Language], chosen: &[String]) -> Vec<Language> {
        let mut offered = known.to_vec();
        for tag in chosen {
            let own = match self.here() {
                Self::Apple => Some(tag.as_str()),
                Self::TinyAsr => tiny::own_tag(tag),
            };
            if offered.iter().any(|one| one.tag == *tag) {
                continue;
            }
            match offered.iter_mut().find(|one| own == Some(&one.tag)) {
                Some(one) => one.tag.clone_from(tag),
                None => offered.push(Language {
                    tag: tag.clone(),
                    name: language_name(tag).unwrap_or_else(|| tag.clone()),
                }),
            }
        }
        offered
    }

    /// The tag that stands for the language of the system.
    pub fn of_system(self) -> Option<String> {
        let tag = person_languages().into_iter().next()?;
        match self.here() {
            Self::Apple => Some(tag),
            Self::TinyAsr => tiny::own_tag(&tag).map(str::to_owned),
        }
    }

    /// Those that `languages` dictates in, or that of the system, and the others that
    /// could be added.
    pub fn choices(self, known: &[Language], languages: &Languages) -> [Vec<Language>; 2] {
        let own = match languages.chosen() {
            [] => self.of_system().into_iter().collect(),
            chosen => chosen.to_vec(),
        };
        let offered = self.offered(known, &own).into_iter();
        let (own, others) = offered.partition(|one| own.contains(&one.tag));
        [own, others]
    }

    /// Listens until the [Speaker] finishes or is dropped. Without a tag it hears
    /// the language of the system.
    pub fn start(self, tag: Option<&str>) -> Result<(Speaker, Events), Problem> {
        let (listens, now) = self.listen(tag)?;
        let (parts, next) = async_channel::unbounded();
        let speaker = Speaker {
            engine: self,
            tag: tag.map(str::to_owned),
            listens,
            before: Vec::new(),
            parts,
        };
        Ok((speaker, Events { now, next }))
    }

    fn listen(self, tag: Option<&str>) -> Result<(Listens, Receiver<Event>), Problem> {
        match self.here() {
            #[cfg(target_os = "macos")]
            Self::Apple => {
                let (session, events) = apple::start(tag.unwrap_or_default());
                Ok((Listens::Apple(session), events))
            }
            _ => tiny::start(tag).map(|(said, events)| (Listens::TinyAsr(said), events)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Language {
    /// Such as `es-MX`.
    pub tag: String,
    /// As this computer calls it.
    pub name: String,
}

/// Takes what is said. Dropped before it finishes, it takes back everything.
pub struct Speaker {
    engine: Engine,
    tag: Option<String>,
    listens: Listens,
    /// Those of the parts before, which may still tell their last words.
    before: Vec<Listens>,
    /// Where each part after the first is told.
    parts: Sender<Receiver<Event>>,
}

enum Listens {
    #[cfg(target_os = "macos")]
    Apple(apple::Session),
    TinyAsr(tiny::Said),
}

impl Speaker {
    pub fn push(&self, samples: &[i16]) {
        match &self.listens {
            #[cfg(target_os = "macos")]
            Listens::Apple(session) => session.push(samples),
            Listens::TinyAsr(said) => said.push(samples),
        }
    }

    /// The last words are still told.
    pub fn finish(&self) {
        self.listens.finish();
    }

    /// What was said until now is told to its end, as if it finished, and then
    /// [Event::Parted]. What is said from now on starts anew, and nothing is lost
    /// between them. False if that cannot be, and then it goes on as before.
    pub fn part(&mut self) -> bool {
        let Ok((listens, events)) = self.engine.listen(self.tag.as_deref()) else {
            return false;
        };
        _ = self.parts.try_send(events);
        let before = mem::replace(&mut self.listens, listens);
        before.finish();
        self.before.push(before);
        true
    }
}

impl Listens {
    fn finish(&self) {
        match self {
            #[cfg(target_os = "macos")]
            Self::Apple(session) => session.finish(),
            Self::TinyAsr(said) => said.finish(),
        }
    }
}

/// What a [Speaker] hears.
pub struct Events {
    now: Receiver<Event>,
    next: Receiver<Receiver<Event>>,
}

impl Events {
    /// The last one is [Event::Finished] or [Event::Failed].
    pub async fn next(&mut self) -> Option<Event> {
        let event = self.now.recv().await.ok()?;
        if event == Event::Finished
            && let Ok(next) = self.next.try_recv()
        {
            self.now = next;
            return Some(Event::Parted);
        }
        Some(event)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// It hears from now on. What was said before is not lost.
    Ready,
    /// What it thinks was said since the last phrase, in place of what it thought
    /// before.
    Hypothesis(String),
    /// This stays, with the space before it.
    Phrase(String),
    /// Everything before a [Speaker::part] is told.
    Parted,
    Finished,
    Failed(Problem),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The computer is downloading the language, usually for some seconds.
    Downloading,
    /// TinyASR does not know the language.
    NoLanguage,
    /// The older engine of macOS hears a language only once the person has added it to
    /// the dictation of the Mac.
    Unavailable,
    /// The language could not be downloaded, mostly because there is no internet.
    NoDownload,
    /// A language did not arrive as it was published.
    Damaged,
    /// The person did not let the app use the speech recognition of the Mac.
    Denied,
    /// The Mac's own dictation is off, which its older engine needs.
    Off,
    /// As the system says it.
    Other(String),
}

/// For logs. An app says it in its own words.
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Other(detail) => f.write_str(detail),
            problem => write!(f, "{problem:?}"),
        }
    }
}

impl std::error::Error for Problem {}

/// The languages that someone dictates in, as tags such as `es-ES`. Without
/// any it is the one of the system. An engine hears one at a time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Languages {
    chosen: Vec<String>,
    /// The one used last.
    last: Option<String>,
}

impl Languages {
    pub fn chosen(&self) -> &[String] {
        &self.chosen
    }

    pub fn turn(&mut self, tag: &str) {
        match self.chosen.iter().position(|one| one == tag) {
            Some(index) => drop(self.chosen.remove(index)),
            None => self.chosen.push(tag.to_owned()),
        }
    }

    pub fn current(&self) -> Option<&str> {
        let last = self.last.as_ref();
        last.filter(|last| self.chosen.contains(last))
            .or(self.chosen.first())
            .map(String::as_str)
    }

    /// Dictates in this one from now on. That of the `system`, which was there without
    /// being chosen, stays beside one that is added.
    pub fn turn_to(&mut self, tag: &str, system: Option<&str>) {
        if self.chosen.is_empty() {
            if system == Some(tag) {
                return;
            }
            self.chosen.extend(system.map(str::to_owned));
        }
        if !self.chosen.iter().any(|one| one == tag) {
            self.chosen.push(tag.to_owned());
        }
        self.last = Some(tag.to_owned());
    }

    /// `ES`, or `ES MX` beside another Spanish.
    pub fn short(&self, tag: &str) -> String {
        let bare = |tag: &str| tag.split('-').next().unwrap_or_default().to_uppercase();
        match self
            .chosen
            .iter()
            .filter(|one| bare(one) == bare(tag))
            .count()
        {
            0 | 1 => bare(tag),
            _ => tag.replace('-', " ").to_uppercase(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Engine, Language, Languages};

    #[test]
    fn the_person_turns_to_a_language() {
        let mut languages = Languages::default();
        languages.turn_to("en-US", Some("en-US"));
        assert_eq!(languages.current(), None);
        languages.turn_to("es-ES", Some("en-US"));
        assert_eq!(languages.chosen(), ["en-US", "es-ES"]);
        assert_eq!(languages.current(), Some("es-ES"));

        let mut languages = Languages::default();
        for tag in ["en-US", "es-ES", "es-MX"] {
            languages.turn(tag);
        }
        assert_eq!(languages.current(), Some("en-US"));
        languages.turn_to("es-ES", Some("en-US"));
        assert_eq!(languages.current(), Some("es-ES"));
        assert_eq!(languages.short("en-US"), "EN");
        assert_eq!(languages.short("es-ES"), "ES ES");
        // One that is taken away is not dictated in.
        languages.turn("es-ES");
        assert_eq!(languages.current(), Some("en-US"));
        assert_eq!(languages.short("es-MX"), "ES");
    }

    #[test]
    fn what_was_chosen_for_one_engine_stands_for_the_same_in_the_other() {
        let known = ["en", "es"].map(|tag| Language {
            tag: tag.into(),
            name: tag.into(),
        });
        let chosen = ["es-MX", "es-ES", "ca-ES"].map(String::from);
        let offered = Engine::TinyAsr.offered(&known, &chosen);
        let tags: Vec<_> = offered.iter().map(|one| one.tag.as_str()).collect();
        assert_eq!(tags, ["en", "es-MX", "es-ES", "ca-ES"]);
        let again = Engine::TinyAsr.offered(&known, &["es".into()]);
        assert_eq!(again, known);
        let mut languages = Languages::default();
        languages.turn("es");
        let [own, others] = Engine::TinyAsr.choices(&known, &languages);
        assert_eq!((&own[..], &others[..]), (&known[1..], &known[..1]));
    }
}
