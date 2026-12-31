//! The conversations with the assistant and the panel that shows them. Each is
//! about the topics that the person gave it, which are what an app opens, and
//! stays on the screen until they turn to another one, whatever they have in
//! front meanwhile.
use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::{component::Selectable as _, prelude::*, *};

use super::{
    About, AgentTools, AssistantSettings, Assistants, Attachment, Connection, Handler, Past,
    Question, Reach, Sent, Session, Subject, Talk, TalkEvent, header_button, kept, sidebar,
};
use crate::{
    dictation::{Dictation, Wanted},
    icons::regular,
    metrics,
    palette::Palette,
    settings_view::SettingsWorkspace,
};

/// Something that a conversation is about, such as a folio or a PDF.
pub trait Topic: Clone + 'static {
    fn is(&self, other: &Self) -> bool;
    fn shown(&self) -> About;
    /// As it is kept with the conversation, and back.
    fn kept(&self) -> Subject;
    fn recalled(kept: Subject) -> Option<Self>;
}

struct Chat<T> {
    talk: Entity<Talk>,
    /// Nothing for as long as it is about what is in front, which is until
    /// something is said or chosen.
    about: Vec<T>,
}

/// The conversations of this session. The last one is on the screen.
pub struct Chats<T> {
    open: Vec<Chat<T>>,
    /// All that are kept, read when they are to be listed.
    pub kept: Option<Vec<Past>>,
    /// They are listed in the place of the one on the screen.
    pub listed: bool,
    list: ScrollHandle,
}

impl<T> Default for Chats<T> {
    fn default() -> Self {
        Self {
            open: Vec::new(),
            kept: None,
            listed: false,
            list: ScrollHandle::new(),
        }
    }
}

impl<T> Chats<T> {
    fn shown(&self) -> &Chat<T> {
        self.open.last().expect("a conversation from the start on")
    }

    fn shown_mut(&mut self) -> &mut Chat<T> {
        self.open
            .last_mut()
            .expect("a conversation from the start on")
    }

    fn at_work(&self, cx: &App) -> Vec<PathBuf> {
        let talks = self.open.iter().map(|chat| chat.talk.read(cx));
        talks
            .filter(|talk| talk.conversation.working)
            .filter_map(|talk| talk.file.clone())
            .collect()
    }

    pub fn is_working(&self, cx: &App) -> bool {
        let mut open = self.open.iter();
        open.any(|chat| chat.talk.read(cx).conversation.working)
    }

    /// What a conversation that something was said in is about.
    pub fn about(&self, talk: EntityId) -> &[T] {
        let mut open = self.open.iter();
        open.find(|chat| chat.talk.entity_id() == talk)
            .map_or(&[], |chat| &chat.about)
    }
}

type On<W> = fn(&mut W, &mut Window, &mut Context<W>);

/// A window with an Agent panel.
pub trait ChatWorkspace: SettingsWorkspace<Settings: AssistantSettings> {
    type Topic: Topic;

    fn chats(&self) -> &Chats<Self::Topic>;
    fn chats_mut(&mut self) -> &mut Chats<Self::Topic>;
    /// Where the conversations are kept, on this computer and in no document.
    /// None for a window that keeps nothing.
    fn kept_talks(&self) -> Option<PathBuf>;

    /// What is in front that an assistant can work on.
    fn topic_in_front(&self, cx: &App) -> Option<Self::Topic>;
    /// All that is open.
    fn open_topics(&self, cx: &App) -> Vec<Self::Topic>;
    /// Learns where a topic is now, which someone may have saved elsewhere.
    /// Whether there still is one.
    fn follow_topic(&self, topic: &mut Self::Topic, cx: &App) -> bool;

    /// What is selected in front, with what is in it if that is to be sent.
    fn agent_context(
        &self,
        whole: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Attachment>;
    /// What the assistant left to the person in the conversation on the screen.
    fn questions(&self, _: &Context<Self>) -> Vec<Question> {
        Vec::new()
    }

    /// The proposals in front, and whether they can be decided there.
    fn proposals(&self, _: &App) -> Option<(Rc<dyn AgentTools>, bool)> {
        None
    }
    /// Has the last request of a conversation answered. It `is_front` when it
    /// is about what the person has in front.
    fn answer_talk(
        &mut self,
        talk: &Entity<Talk>,
        is_front: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    );

    fn agent_visible(&self, cx: &App) -> bool;
    fn set_up_assistants(&mut self, window: &mut Window, cx: &mut Context<Self>);

    /// From now on in this language, also while it listens.
    fn dictate_in(
        &mut self,
        tag: &str,
        dictation: &Entity<Dictation>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let change = |settings: &mut Self::Settings| {
            let assistants = settings.assistants_mut();
            let engine = assistants.dictation_engine;
            engine.prepare(Some(tag));
            let system = engine.of_system();
            assistants.dictation.turn_to(tag, system.as_deref());
        };
        self.change_settings(change, window, cx);
        let wanted = Wanted::now::<Self::Settings>(cx);
        dictation.update(cx, |dictation, cx| dictation.turn_to(wanted, cx));
    }

    /// The conversation on the screen.
    fn talk(&self) -> &Entity<Talk> {
        &self.chats().shown().talk
    }

    /// Puts a new conversation on the screen. One that was never used goes.
    fn start_talk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chats_mut().open.retain(|chat| {
            let talk = chat.talk.read(cx);
            !talk.conversation.entries.is_empty() || !talk.composer.read(cx).value().is_empty()
        });
        let talk = cx.new(|cx| Talk::new(window, cx));
        cx.observe(&talk, |workspace, talk, cx| {
            // Nothing listens out of sight.
            let dictation = talk.read(cx).dictation.clone();
            if dictation.read(cx).is_active(cx)
                && (talk != *workspace.talk() || !workspace.agent_visible(cx))
            {
                dictation.update(cx, Dictation::stop);
            }
            cx.notify();
        })
        .detach();
        cx.subscribe_in(
            &talk,
            window,
            |workspace, talk, event, window, cx| match event {
                TalkEvent::Send => workspace.ask_agent(window, cx),
                TalkEvent::Said => workspace.keep_talk(talk, cx),
            },
        )
        .detach();
        let chats = self.chats_mut();
        chats.open.push(Chat {
            talk,
            about: Vec::new(),
        });
        chats.listed = false;
        cx.notify();
    }

    fn new_talk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_talk(window, cx);
        self.chats_mut().kept = None;
        self.write_to_agent(window, cx);
    }

    fn write_to_agent(&self, window: &mut Window, cx: &mut Context<Self>) {
        let composer = &self.talk().read(cx).composer;
        composer.focus_handle(cx).focus(window, cx);
    }

    /// Shows a conversation again, where it stands or as it was kept.
    fn turn_to_talk(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let is_it = |chat: &Chat<_>| chat.talk.read(cx).file.as_ref() == Some(&file);
        if let Some(open) = self.chats().open.iter().position(is_it) {
            let chats = self.chats_mut();
            let chat = chats.open.remove(open);
            chats.open.push(chat);
        } else {
            match kept::recall(&file) {
                Ok((conversation, about)) => {
                    self.start_talk(window, cx);
                    let chat = self.chats_mut().shown_mut();
                    chat.talk
                        .update(cx, |talk, _| talk.resume(conversation, file));
                    chat.about = about.into_iter().filter_map(Topic::recalled).collect();
                }
                Err(error) => {
                    self.chats_mut().kept = None;
                    self.settings_error(&file, error, cx);
                    return;
                }
            }
        }
        self.chats_mut().listed = false;
        self.write_to_agent(window, cx);
        cx.notify();
    }

    fn list_talks(&mut self, cx: &mut Context<Self>) {
        let chats = self.chats_mut();
        chats.listed = !chats.listed;
        chats.kept = None;
        cx.notify();
    }

    fn keep_talk(&mut self, talk: &Entity<Talk>, cx: &mut Context<Self>) {
        self.follow_topics(cx);
        let Some(directory) = self.kept_talks() else {
            return;
        };
        let mut open = self.chats().open.iter();
        let Some(chat) = open.find(|chat| chat.talk == *talk) else {
            return;
        };
        let about = chat.about.iter().map(Topic::kept).collect();
        let (file, kept) = talk.update(cx, |talk, _| {
            let file = talk.file.get_or_insert_with(|| kept::new_file(&directory));
            (file.clone(), kept::keep(file, about, &talk.conversation))
        });
        self.chats_mut().kept = None;
        if let Err(error) = kept {
            self.settings_error(&file, error, cx);
        }
    }

    /// Deletes a conversation that nobody works on.
    fn forget_talk(&mut self, file: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.chats_mut().kept = None;
        if self.talk().read(cx).file.as_deref() == Some(file) {
            let listed = self.chats().listed;
            self.start_talk(window, cx);
            self.chats_mut().listed = listed;
        }
        self.chats_mut()
            .open
            .retain(|chat| chat.talk.read(cx).file.as_deref() != Some(file));
        if let Err(error) = crate::recovery::remove(file) {
            self.settings_error(file, error, cx);
        }
        cx.notify();
    }

    /// What the conversation on the screen is about.
    fn about(&self, cx: &App) -> Vec<Self::Topic> {
        match self.chats().shown().about.as_slice() {
            [] => self.topic_in_front(cx).into_iter().collect(),
            about => about.to_vec(),
        }
    }

    /// From now on the conversation on the screen is about these.
    fn choose_topics(&mut self, about: Vec<Self::Topic>, cx: &mut Context<Self>) {
        let chat = self.chats_mut().shown_mut();
        chat.about = about;
        let talk = chat.talk.clone();
        if talk.read(cx).file.is_some() {
            self.keep_talk(&talk, cx);
        }
        cx.notify();
    }

    /// What else is open, the one in front first.
    fn topics_beside(&self, about: &[Self::Topic], cx: &App) -> Vec<Self::Topic> {
        let mut beside: Vec<Self::Topic> = Vec::new();
        for topic in self
            .topic_in_front(cx)
            .into_iter()
            .chain(self.open_topics(cx))
        {
            if !about.iter().chain(&beside).any(|one| one.is(&topic)) {
                beside.push(topic);
            }
        }
        beside
    }

    /// Learns where the topics of the conversations are now. Called before one
    /// of them is closed as well, since nothing says it afterwards.
    fn follow_topics(&mut self, cx: &App) {
        let mut chats = std::mem::take(&mut self.chats_mut().open);
        for chat in &mut chats {
            chat.about.retain_mut(|topic| self.follow_topic(topic, cx));
        }
        self.chats_mut().open = chats;
    }

    fn is_front_among(&self, about: &[Self::Topic], cx: &App) -> bool {
        let front = self.topic_in_front(cx);
        front.is_some_and(|front| about.iter().any(|one| one.is(&front)))
    }

    /// Send what is in the composer: a new request, or something more for the
    /// assistant at work.
    fn ask_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_topics(cx);
        let about = self.about(cx);
        let used = cx
            .global::<Assistants>()
            .used(cx.global::<Self::Settings>().assistants());
        if used.is_none() || about.is_empty() {
            return;
        }
        let talk = self.talk().clone();
        let is_front = self.is_front_among(&about, cx);
        let context = match talk.read(cx).attach_context && is_front {
            true => self.agent_context(true, window, cx),
            false => None,
        };
        let Some(sent) = talk.update(cx, |talk, cx| talk.send(context, window, cx)) else {
            return;
        };
        self.chats_mut().listed = false;
        self.choose_topics(about, cx);
        if sent == Sent::Request {
            self.answer_talk(&talk, is_front, window, cx);
        }
    }

    /// The buttons that lead to the other conversations and to a new one, once
    /// there is something to leave behind.
    fn agent_actions(&self, p: Palette, cx: &Context<Self>) -> Div {
        let is_new = self.talk().read(cx).conversation.entries.is_empty();
        let on = |key, glyph, action: On<Self>| {
            let act =
                cx.listener(move |workspace, _: &(), window, cx| action(workspace, window, cx));
            let act = move |window: &mut Window, cx: &mut App| act(&(), window, cx);
            header_button(key, glyph, act, p, cx)
        };
        let list = on("agent-list", regular::HISTORY, |workspace, _, cx| {
            workspace.list_talks(cx)
        });
        let new = on("agent-new", regular::ADD, Self::new_talk);
        let listed = self.chats().listed;
        div()
            .flex()
            .items_center()
            .gap(metrics::S4)
            .when(!is_new || listed, |row| {
                row.child(list.selected(listed)).child(new)
            })
    }

    fn agent_panel(&mut self, p: Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        self.follow_topics(cx);
        let is_new = self.talk().read(cx).conversation.entries.is_empty();
        if self.chats().kept.is_none() && (is_new || self.chats().listed) {
            let kept = self.kept_talks().map(|directory| kept::past(&directory));
            self.chats_mut().kept = Some(kept.unwrap_or_default());
        }
        let talk = self.talk().clone();
        let kept = self.chats().kept.as_deref().unwrap_or_default();
        let about = self.about(cx);
        if about.is_empty() && is_new && kept.is_empty() {
            let composer = &talk.read(cx).composer;
            return sidebar(composer, Session::Unavailable, p, cx).into_any_element();
        }
        let is_front = self.is_front_among(&about, cx);
        let context = match is_front {
            true => self.agent_context(false, window, cx),
            false => None,
        };
        let on = |action: On<Self>| -> Handler {
            let act =
                cx.listener(move |workspace, _: &(), window, cx| action(workspace, window, cx));
            Rc::new(move |window, cx| act(&(), window, cx))
        };
        let on_file = |action: fn(&mut Self, PathBuf, &mut Window, &mut Context<Self>)| {
            let act = cx.listener(move |workspace, file: &PathBuf, window, cx| {
                action(workspace, file.clone(), window, cx);
            });
            Rc::new(move |file: PathBuf, window: &mut Window, cx: &mut App| act(&file, window, cx))
        };
        let proposals = self.proposals(cx).filter(|_| is_front);
        let decides = proposals.as_ref().is_some_and(|(_, decides)| *decides);
        let beside = self.topics_beside(&about, cx);
        let with_topics =
            |topics: Vec<Vec<Self::Topic>>| -> Rc<dyn Fn(usize, &mut Window, &mut App)> {
                let workspace = cx.weak_entity();
                Rc::new(move |index, window, cx| {
                    let _ = workspace.update(cx, |workspace, cx| {
                        workspace.choose_topics(topics[index].clone(), cx);
                        workspace.write_to_agent(window, cx);
                    });
                })
            };
        let thoughts = talk.clone();
        let talk = talk.read(cx);
        let reach = Reach {
            subjects: about.iter().map(Topic::shown).collect(),
            offers: beside.iter().map(Topic::shown).collect(),
            offers_front: !is_front && !about.is_empty() && self.topic_in_front(cx).is_some(),
            on_add: with_topics(
                beside
                    .iter()
                    .map(|one| about.iter().chain([one]).cloned().collect())
                    .collect(),
            ),
            // The assistant at work was given all of them.
            on_remove: (about.len() > 1 && !talk.conversation.working).then(|| {
                let without = |index| {
                    let mut left = about.clone();
                    left.remove(index);
                    left
                };
                with_topics((0..about.len()).map(without).collect())
            }),
        };
        let session = Session::Open(Box::new(Connection {
            assistants: cx.global::<Assistants>(),
            preferences: cx.global::<Self::Settings>().assistants(),
            conversation: &talk.conversation,
            composer: &talk.composer,
            dictation: &talk.dictation,
            scroll: match self.chats().listed {
                true => &self.chats().list,
                false => &talk.scroll,
            },
            editable: !about.is_empty(),
            decides,
            reach,
            context,
            attach_context: talk.attach_context,
            on_toggle_context: on(|workspace, _, cx| {
                workspace.talk().clone().update(cx, |talk, cx| {
                    talk.attach_context = !talk.attach_context;
                    cx.notify();
                });
            }),
            on_dictate: on(|workspace, window, cx| {
                let talk = workspace.talk().read(cx);
                let (dictation, composer) = (talk.dictation.clone(), talk.composer.clone());
                let wanted = Wanted::now::<Self::Settings>(cx);
                dictation.update(cx, |dictation, cx| match dictation.is_active(cx) {
                    true => dictation.stop(cx),
                    false => dictation.start(Rc::new(composer), wanted, window, cx),
                });
            }),
            on_language: {
                let workspace = cx.weak_entity();
                Rc::new(move |tag: String, window, cx| {
                    let _ = workspace.update(cx, |workspace, cx| {
                        let dictation = workspace.talk().read(cx).dictation.clone();
                        workspace.dictate_in(&tag, &dictation, window, cx);
                    });
                })
            },
            on_send: on(Self::ask_agent),
            on_stop: on(|workspace, window, cx| {
                let talk = workspace.talk().clone();
                talk.update(cx, |talk, cx| talk.stop(window, cx));
            }),
            on_set_up: on(Self::set_up_assistants),
            on_choice: {
                let workspace = cx.weak_entity();
                Rc::new(move |(provider, choice), window, cx| {
                    let _ = workspace.update(cx, |workspace, cx| {
                        workspace.change_settings(
                            |settings| settings.assistants_mut().choose(provider, choice),
                            window,
                            cx,
                        );
                    });
                })
            },
            on_toggle_thought: Rc::new(move |index, _, cx| {
                thoughts.update(cx, |talk, cx| {
                    talk.conversation.toggle_thought(index);
                    cx.notify();
                });
            }),
            past: kept,
            listed: self.chats().listed,
            at_work: self.chats().at_work(cx),
            on_go_back: on_file(Self::turn_to_talk),
            on_forget: on_file(|workspace, file, window, cx| {
                workspace.forget_talk(&file, window, cx)
            }),
            tools: proposals.map(|(tools, _)| tools),
            questions: self.questions(cx),
        }));
        sidebar(&talk.composer, session, p, cx).into_any_element()
    }
}
