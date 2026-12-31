//! What is known of the assistants on this computer, once for the whole app,
//! and which of them the user works with.
use std::convert::Infallible;

use async_channel::Receiver;
use dictation::{Engine, Language, Languages};
use gpui_kit::{App, AppContext as _, Global};
use serde::{Deserialize, Serialize};

use super::{Account, Assistant, Choice, Model, Problem, Provider};

/// A program that is ready to be asked.
#[derive(Clone, Debug)]
pub struct Connected {
    pub assistant: Assistant,
    pub account: Account,
    pub models: Vec<Model>,
}

/// What a program last answered. None until it has once.
pub type Answer = Option<Result<Connected, Problem>>;

#[derive(Default)]
struct Link {
    answer: Answer,
    /// Closes when the program being asked has answered.
    asking: Option<Receiver<Infallible>>,
}

#[derive(Default)]
pub struct Assistants {
    links: [Link; 2],
    /// What each engine of this computer can take dictation in.
    languages: Option<Vec<(Engine, Vec<Language>)>>,
    asking_languages: bool,
    /// Tests and pictures have assistants of their own.
    live: bool,
}

impl Global for Assistants {}

/// How the user wants the assistants to work.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The one used last.
    pub last: Provider,
    off: Vec<Provider>,
    claude: Choice,
    chatgpt: Choice,
    pub dictation: Languages,
    pub dictation_engine: Engine,
}

/// Where an app keeps how the assistants work.
pub trait AssistantSettings: Global {
    fn assistants(&self) -> &Preferences;
    fn assistants_mut(&mut self) -> &mut Preferences;
}

impl Preferences {
    pub fn is_on(&self, provider: Provider) -> bool {
        !self.off.contains(&provider)
    }

    pub fn turn(&mut self, provider: Provider, on: bool) {
        self.off.retain(|&off| off != provider);
        if !on {
            self.off.push(provider);
        }
    }

    pub fn of(&self, provider: Provider) -> &Choice {
        match provider {
            Provider::Claude => &self.claude,
            Provider::ChatGpt => &self.chatgpt,
        }
    }

    /// Work with this one from now on.
    pub fn choose(&mut self, provider: Provider, choice: Choice) {
        self.last = provider;
        match provider {
            Provider::Claude => self.claude = choice,
            Provider::ChatGpt => self.chatgpt = choice,
        }
    }
}

impl Assistants {
    pub fn initialize(cx: &mut App) {
        if cx.has_global::<Self>() {
            return;
        }
        cx.set_global(Self::default());
        // A task that is cancelled now is never dropped, nor the program it uses.
        cx.on_app_quit(|_| {
            ::agent::stop_all();
            std::future::ready(())
        })
        .detach();
    }

    /// Let `look` start the programs.
    pub fn go_live(cx: &mut App) {
        Self::initialize(cx);
        cx.global_mut::<Self>().live = true;
    }

    pub fn answer(&self, provider: Provider) -> &Answer {
        &self.links[provider as usize].answer
    }

    pub fn set(&mut self, provider: Provider, answer: Result<Connected, Problem>) {
        self.links[provider as usize].answer = Some(answer);
    }

    pub fn dictation_languages(&self, engine: Engine) -> &[Language] {
        let mut engines = self.languages.iter().flatten();
        engines
            .find(|(one, _)| *one == engine.here())
            .map_or(&[], |(_, languages)| languages)
    }

    /// Someone may have added a language to the system meanwhile.
    pub fn look_for_languages(renew: bool, cx: &mut App) {
        let this = cx.global::<Self>();
        if !this.live || this.asking_languages || (this.languages.is_some() && !renew) {
            return;
        }
        cx.global_mut::<Self>().asking_languages = true;
        let asked = cx.background_spawn(async {
            let mut languages = Vec::new();
            for engine in Engine::HERE {
                languages.push((*engine, engine.languages().await));
            }
            languages
        });
        cx.spawn(async move |cx| {
            let languages = asked.await;
            cx.update_global(|this: &mut Self, _| {
                this.languages = Some(languages);
                this.asking_languages = false;
            });
        })
        .detach();
    }

    pub fn connected(&self, provider: Provider) -> Option<&Connected> {
        self.answer(provider).as_ref()?.as_ref().ok()
    }

    /// Those the user can choose from. One that has yet to answer is among
    /// them, so nobody waits for it to start writing.
    pub fn offered(&self, preferences: &Preferences) -> Vec<Provider> {
        let offered = |provider: &Provider| {
            preferences.is_on(*provider) && !matches!(self.answer(*provider), Some(Err(_)))
        };
        Provider::ALL.into_iter().filter(offered).collect()
    }

    /// The one that answers the next request: the last one used, or else the
    /// other. None when there is something to set up first.
    pub fn used(&self, preferences: &Preferences) -> Option<Provider> {
        let offered = self.offered(preferences);
        let last = offered.contains(&preferences.last);
        last.then_some(preferences.last)
            .or_else(|| offered.first().copied())
    }

    /// The one to ask. If it is still being connected, what closes when it is
    /// worth trying again.
    pub fn ready(
        &self,
        preferences: &Preferences,
    ) -> Result<Connected, Option<Receiver<Infallible>>> {
        let provider = self.used(preferences).ok_or(None)?;
        let link = &self.links[provider as usize];
        match &link.answer {
            Some(Ok(connected)) => Ok(connected.clone()),
            _ => Err(link.asking.clone()),
        }
    }

    /// Connect the assistants while they can be seen, and look again at those
    /// with a problem when the user comes back to the app. `settings` tells that
    /// it is their page that is open.
    pub fn look_for<S: AssistantSettings>(returning: bool, settings: bool, cx: &mut App) {
        if settings {
            Self::look_for_languages(returning, cx);
        }
        let renew: fn(&Answer) -> bool = match (returning, settings) {
            (false, _) => |answer| answer.is_none(),
            (true, false) => |answer| !matches!(answer, Some(Ok(_))),
            // They may have signed in to another account.
            (true, true) => |_| true,
        };
        let preferences = cx.global::<S>().assistants().clone();
        Self::look(renew, &preferences, cx);
    }

    /// Ask the programs in use whose last answer is one to `renew`. That answer
    /// stands until the new one comes.
    fn look(renew: fn(&Answer) -> bool, preferences: &Preferences, cx: &mut App) {
        for provider in Provider::ALL {
            // Reading it first: a change of the global draws the window again.
            let this = cx.global::<Self>();
            let link = &this.links[provider as usize];
            if !this.live
                || !preferences.is_on(provider)
                || link.asking.is_some()
                || !renew(&link.answer)
            {
                continue;
            }
            let (asked, asking) = async_channel::bounded(1);
            cx.global_mut::<Self>().links[provider as usize].asking = Some(asking);
            cx.spawn(async move |cx| {
                let answer = connect(provider).await;
                cx.update_global(|this: &mut Self, _| {
                    this.links[provider as usize] = Link {
                        answer: Some(answer),
                        asking: None,
                    };
                });
                drop(asked);
            })
            .detach();
        }
    }
}

/// Find the provider's program, the account it is signed in to and the models
/// that account may use.
async fn connect(provider: Provider) -> Result<Connected, Problem> {
    let assistant = Assistant::find(provider).ok_or(Problem::NotInstalled)?;
    let (account, models) = assistant.account().await?;
    Ok(Connected {
        assistant,
        account,
        models,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_one_used_answers_unless_it_cannot() {
        let mut programs = Assistants::default();
        let mut chosen = Preferences::default();
        // Nobody waits for a program to start writing.
        assert_eq!(programs.used(&chosen), Some(Provider::Claude));
        chosen.choose(Provider::ChatGpt, Choice::default());
        assert_eq!(programs.used(&chosen), Some(Provider::ChatGpt));
        programs.set(Provider::ChatGpt, Err(Problem::SignedOut));
        assert_eq!(programs.used(&chosen), Some(Provider::Claude));
        chosen.turn(Provider::Claude, false);
        assert_eq!(programs.used(&chosen), None);
        assert!(matches!(programs.ready(&chosen), Err(None)));
        chosen.turn(Provider::Claude, true);
        assert_eq!(programs.offered(&chosen), [Provider::Claude]);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    async fn quitting_stops_the_programs_that_say_whose_account_it_is(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use std::{fs, os::unix::fs::PermissionsExt as _, thread, time::Duration};

        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().display();
        let program = dir.path().join("assistant");
        let script = format!(
            "#!/bin/sh\n(sleep 1; echo late > '{folder}'/late.$$) & echo > '{folder}'/started.$$; wait"
        );
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let here = |name: &str| {
            let files = fs::read_dir(dir.path()).unwrap();
            let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
            names.filter(|file| file.starts_with(name)).count()
        };
        cx.update(Assistants::initialize);
        for provider in Provider::ALL {
            let (program, tools) = (program.clone(), program.clone());
            let assistant = Assistant {
                provider,
                program,
                tools,
            };
            cx.spawn(async move |_| assistant.account().await).detach();
        }
        cx.run_until_parked();
        // Claude's program is started twice, and Codex's once.
        let start = std::time::Instant::now();
        while here("started") < 3 {
            assert!(start.elapsed().as_secs() < 20);
            thread::sleep(Duration::from_millis(5));
        }
        cx.quit();
        thread::sleep(Duration::from_millis(1300));
        assert_eq!(here("late"), 0);
    }
}
