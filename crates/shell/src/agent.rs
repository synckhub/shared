//! The agent conversation and its sidebar. The app supplies context and edits.
use std::{fmt::Write as _, path::PathBuf, rc::Rc, time::Instant};

use fluent_bundle::FluentArgs;
use gpui_kit::{
    base::TestTextExt as _,
    component::{
        Disableable as _, Selectable as _, Sizable as _,
        button::Button,
        input::{Textarea, TextareaState},
        menu::{DropdownMenu as _, PopupMenuItem},
        speech::SpeechIndicator,
        text::TextView,
    },
    prelude::*,
    *,
};

use chrono::Utc;
use picker::picker;
use serde::{Deserialize, Serialize};

use crate::{
    changes::{change_card, decision_buttons},
    comments::CommentTime,
    dictation::{self, Dictation},
    icons::regular,
    l10n::{key, tr, tr_args},
    metrics,
    palette::{CommandFamily, Palette},
    scrollbar::{FocusRow, PanelList},
    widgets::{ButtonLabel, MenuTrigger as _, button, excerpt, icon, primary_button, tooltip},
    workspace::status_bar,
};

mod chats;
pub mod kept;
mod picker;
mod programs;
mod talk;
mod turn;
pub use ::agent::{
    Account, Action, Assistant, Choice, Event, Level, Message, Model, Problem, Provider, Served,
    serve_if_asked,
};
pub use chats::{ChatWorkspace, Chats, Topic};
pub use kept::{Past, Subject};
pub use programs::{Answer, AssistantSettings, Assistants, Connected, Preferences};
pub use talk::{Sent, Talk, TalkEvent, clock, ready};
pub use turn::{Turn, ask};

/// How a provider looks in the interface.
pub trait ProviderUi {
    fn name(self) -> SharedString;
    /// What to do about an account that is not signed in.
    fn signed_out(self) -> SharedString;
    fn glyph(self) -> &'static str;
}

impl ProviderUi for Provider {
    fn name(self) -> SharedString {
        tr(match self {
            Self::Claude => key("agent-claude"),
            Self::ChatGpt => key("agent-chatgpt"),
        })
    }

    fn signed_out(self) -> SharedString {
        let mut args = FluentArgs::new();
        args.set("command", self.sign_in_command());
        tr_args("agent-signed-out", &args)
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Claude => regular::CLAUDE,
            Self::ChatGpt => regular::CHATGPT,
        }
    }
}

/// Whose an account is, and on what plan.
pub fn account_label(account: &Account) -> SharedString {
    let email = account.email.clone();
    let mut label = email.unwrap_or_else(|| tr("agent-api-key").into());
    if let Some(plan) = &account.plan {
        let _ = write!(label, " · {plan}");
    }
    label.into()
}

#[derive(Deserialize, Serialize)]
pub struct Attachment {
    pub label: SharedString,
    pub text: SharedString,
}

#[derive(Deserialize, Serialize)]
pub enum Entry {
    User {
        text: SharedString,
        context: Option<Attachment>,
    },
    Reply(SharedString),
    /// What the assistant thinks on the way, shown whole when open.
    Thought {
        text: SharedString,
        open: bool,
    },
    Step {
        id: String,
        action: Action,
        state: StepState,
        /// Why it failed, in the words that the assistant was told.
        problem: Option<String>,
    },
    Activity(SharedString),
    Error(SharedString),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum StepState {
    Running,
    Done,
    Failed,
}

/// Said while the assistant works, which has not read it yet.
struct Waiting {
    message: Message,
    text: SharedString,
    context: Option<Attachment>,
}

#[derive(Default)]
pub struct Conversation {
    pub entries: Vec<Entry>,
    pub working: bool,
    waiting: Vec<Waiting>,
    /// How many messages were sent to an assistant at work.
    sent: u64,
    started: Option<Instant>,
}

fn spoken(text: &str, context: Option<&Attachment>) -> String {
    match context {
        Some(context) => format!("[{}: {}]\n{text}", context.label, context.text),
        None => text.to_owned(),
    }
}

impl Conversation {
    pub fn submit(&mut self, text: SharedString, context: Option<Attachment>) -> bool {
        if self.working || text.trim().is_empty() {
            return false;
        }
        self.entries.push(Entry::User { text, context });
        self.start();
        true
    }

    fn start(&mut self) {
        self.working = true;
        self.started = Some(Instant::now());
    }

    /// Say something more to the assistant while it works.
    pub fn add(&mut self, text: SharedString, context: Option<Attachment>) -> Option<Message> {
        if !self.working || text.trim().is_empty() {
            return None;
        }
        self.sent += 1;
        let message = Message {
            id: format!("00000000-0000-4000-8000-{:012x}", self.sent),
            text: spoken(&text, context.as_ref()),
        };
        self.waiting.push(Waiting {
            message: message.clone(),
            text,
            context,
        });
        Some(message)
    }

    /// Make a new request of what the assistant finished without reading.
    pub fn resume(&mut self) -> bool {
        if self.working || self.waiting.is_empty() {
            return false;
        }
        for Waiting { text, context, .. } in self.waiting.drain(..) {
            self.entries.push(Entry::User { text, context });
        }
        self.start();
        true
    }

    /// Take back what the assistant will not read.
    pub fn withdraw(&mut self) -> Vec<SharedString> {
        self.waiting.drain(..).map(|waiting| waiting.text).collect()
    }

    /// Take a part of the answer. A new paragraph opens nothing by itself.
    pub fn take(&mut self, event: Event) {
        match event {
            Event::Say(more) => match self.entries.last_mut() {
                Some(Entry::Reply(text)) => *text = format!("{text}{more}").into(),
                _ if more.trim().is_empty() => {}
                _ => {
                    let text = more.trim_start().to_owned().into();
                    self.entries.push(Entry::Reply(text));
                }
            },
            Event::Think(more) => match self.entries.last_mut() {
                Some(Entry::Thought { text, .. }) => {
                    // ChatGPT can put the title of a thought right after another.
                    let titles = text.ends_with("**") && more.starts_with("**");
                    let gap = if titles { "\n\n" } else { "" };
                    *text = format!("{text}{gap}{more}").into();
                }
                _ if more.trim().is_empty() => {}
                _ => self.entries.push(Entry::Thought {
                    text: more.trim_start().to_owned().into(),
                    open: false,
                }),
            },
            Event::Step { id, action } => match self.step(&id) {
                Some(known) => *known = action,
                None => self.entries.push(Entry::Step {
                    id,
                    action,
                    state: StepState::Running,
                    problem: None,
                }),
            },
            Event::Heard(id) => {
                let heard = self.waiting.iter().position(|sent| sent.message.id == id);
                if let Some(index) = heard {
                    let Waiting { text, context, .. } = self.waiting.remove(index);
                    self.entries.push(Entry::User { text, context });
                }
            }
            Event::StepDone { id, problem: why } => {
                let mut entries = self.entries.iter_mut().rev();
                let step = entries.find_map(|entry| match entry {
                    Entry::Step {
                        id: known,
                        state,
                        problem,
                        ..
                    } if *known == id => Some((state, problem)),
                    _ => None,
                });
                if let Some((state, problem)) = step {
                    *state = match why {
                        Some(_) => StepState::Failed,
                        None => StepState::Done,
                    };
                    *problem = why;
                }
            }
        }
    }

    /// Whether the next step does the same again, whose row then stands for both.
    fn goes_on(&self, index: usize) -> bool {
        let action = |index: usize| match self.entries.get(index) {
            Some(Entry::Step { action, .. }) => Some(action),
            _ => None,
        };
        action(index).is_some_and(|this| action(index + 1) == Some(this))
    }

    fn step(&mut self, wanted: &str) -> Option<&mut Action> {
        self.entries.iter_mut().rev().find_map(|entry| match entry {
            Entry::Step { id, action, .. } if id == wanted => Some(action),
            _ => None,
        })
    }

    /// Whether this finished step changed the document.
    pub fn edited(&self, event: &Event) -> bool {
        let Event::StepDone { id: done, problem } = event else {
            return false;
        };
        problem.is_none()
            && self.entries.iter().rev().any(
                |entry| matches!(entry, Entry::Step { id, action, .. } if id == done && action.edits()),
            )
    }

    pub fn toggle_thought(&mut self, index: usize) {
        if let Some(Entry::Thought { open, .. }) = self.entries.get_mut(index) {
            *open = !*open;
        }
    }

    pub fn finish(&mut self, last: Option<Entry>) {
        self.working = false;
        for entry in &mut self.entries {
            if let Entry::Step { state, .. } = entry
                && *state == StepState::Running
            {
                *state = StepState::Failed;
            }
        }
        self.entries.extend(last);
    }

    /// What was said up to and including the last request, after the app's
    /// guide. Every request is told all of it: the assistant keeps no history.
    pub fn prompt(&self, guide: &str) -> String {
        let mut prompt = format!("{guide}\n# The conversation so far, ending with the request\n");
        for entry in &self.entries {
            match entry {
                Entry::User { text, context } => {
                    let _ = writeln!(prompt, "\nUser:\n{}", spoken(text, context.as_ref()));
                }
                Entry::Reply(text) => {
                    let _ = writeln!(prompt, "\nYou:\n{text}");
                }
                Entry::Activity(text) | Entry::Error(text) => {
                    let _ = writeln!(prompt, "\n[{text}]");
                }
                // What came of them is in the document and the answer.
                Entry::Thought { .. } | Entry::Step { .. } => {}
            }
        }
        prompt
    }
}

/// Two amounts of dollars in a line are not a formula between two signs, which
/// would take the bold away from around them.
fn without_math(text: &SharedString) -> SharedString {
    if !text.contains('$') {
        return text.clone();
    }
    let mut escaped = String::with_capacity(text.len() + 8);
    let mut in_code = false;
    let mut before = None;
    for c in text.chars() {
        match c {
            '`' => in_code = !in_code,
            '\n' if before == Some('\n') => in_code = false,
            '$' if !in_code && before != Some('\\') => escaped.push('\\'),
            _ => {}
        }
        escaped.push(c);
        before = Some(c);
    }
    escaped.into()
}

pub fn composer(window: &mut Window, cx: &mut App) -> Entity<TextareaState> {
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(2, 5)
            .placeholder(tr("agent-placeholder"))
            .submit_on_enter(true)
    })
}

/// A button at the top of the panel.
pub fn header_button(
    key: &'static str,
    glyph: &'static str,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    p: Palette,
    cx: &App,
) -> Button {
    button(key, p, cx)
        .size(metrics::control_small(cx))
        .p(Pixels::ZERO)
        .child(icon(glyph, metrics::ICON, p.ink))
        .accessibility_label(tr(key))
        .tooltip(tr(key))
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// What a conversation is about, or can be.
pub struct About {
    pub name: SharedString,
    pub glyph: &'static str,
}

/// What the assistant reaches, above the composer.
pub struct Reach {
    pub subjects: Vec<About>,
    /// The other things that are open.
    pub offers: Vec<About>,
    /// The first of these is in front, so it is what one probably wants.
    pub offers_front: bool,
    pub on_add: On<usize>,
    /// Without it nothing can be taken away now.
    pub on_remove: Option<On<usize>>,
}

/// Proposal commands are implemented by the app whose document they edit.
pub trait AgentTools {
    fn proposals(&self, editable: bool, cx: &App) -> ProposedEdits;
    fn reveal(&self, id: usize, window: &mut Window, cx: &mut App);
    fn decide(&self, id: Option<usize>, accept: bool, window: &mut Window, cx: &mut App);
}

pub struct ProposedEdits {
    pub can_accept_all: bool,
    pub items: Vec<ProposedEdit>,
}

pub struct ProposedEdit {
    pub id: usize,
    pub title: SharedString,
    pub before: Option<AnyElement>,
    pub after: Option<AnyElement>,
    pub valid: bool,
}

/// Something that the assistant leaves to the person, below its answer.
pub struct Question {
    pub title: SharedString,
    pub detail: Option<SharedString>,
    pub no: Option<SharedString>,
    pub yes: SharedString,
    pub decide: On<bool>,
}

pub type Handler = Rc<dyn Fn(&mut Window, &mut App)>;
pub type On<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

pub enum Session<'a> {
    /// This app or tab has nothing to offer an assistant.
    Unavailable,
    Open(Box<Connection<'a>>),
}

pub struct Connection<'a> {
    pub assistants: &'a Assistants,
    pub preferences: &'a Preferences,
    pub conversation: &'a Conversation,
    pub composer: &'a Entity<TextareaState>,
    pub dictation: &'a Entity<Dictation>,
    pub scroll: &'a ScrollHandle,
    /// The assistant can be asked.
    pub editable: bool,
    /// Its edits can be decided on.
    pub decides: bool,
    pub reach: Reach,
    pub context: Option<Attachment>,
    pub attach_context: bool,
    pub on_toggle_context: Handler,
    pub on_dictate: Handler,
    pub on_language: On<String>,
    pub on_send: Handler,
    pub on_stop: Handler,
    /// Show where the assistants are connected.
    pub on_set_up: Handler,
    pub on_choice: On<(Provider, Choice)>,
    pub on_toggle_thought: On<usize>,
    /// All that are kept. They are there for as long as nothing is said in this
    /// one, and in its place when they are `listed`.
    pub past: &'a [Past],
    pub listed: bool,
    /// The files of those that an assistant works on.
    pub at_work: Vec<PathBuf>,
    pub on_go_back: On<PathBuf>,
    pub on_forget: On<PathBuf>,
    /// Without them its edits are made at once, and there is nothing to decide.
    pub tools: Option<Rc<dyn AgentTools>>,
    pub questions: Vec<Question>,
}

pub fn sidebar(
    disconnected_composer: &Entity<TextareaState>,
    session: Session<'_>,
    p: Palette,
    cx: &App,
) -> impl IntoElement {
    let scroll = div()
        .id("agent-conversation")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(Pixels::ZERO);
    let mut decide_all = None;
    let (body, connected) = match session {
        Session::Unavailable => (scroll.child(unavailable(p)), None),
        Session::Open(session) => {
            // While the assistant works on them, only the document shows them.
            let edits = (!session.conversation.working)
                .then(|| Some(session.tools.as_ref()?.proposals(session.decides, cx)))
                .flatten()
                .filter(|edits| !edits.items.is_empty());
            let is_new = session.conversation.entries.is_empty();
            let list = (session.listed || is_new).then(|| conversations(&session, p, cx));
            let body = if session.listed {
                scroll
                    .px(metrics::S12)
                    .py(metrics::S12)
                    .text_size(metrics::text(cx))
            } else {
                decide_all = edits
                    .as_ref()
                    .map(|edits| decide_all_row(&session, edits.can_accept_all, p, cx));
                let items = edits.map_or_else(Vec::new, |edits| edits.items);
                conversation(scroll, &session, items, p, cx)
            };
            let body = body.children(list.flatten());
            (body, Some(session))
        }
    };
    let field = connected
        .as_ref()
        .map_or(disconnected_composer, |session| session.composer);
    let editable = connected.as_ref().is_some_and(|session| session.editable);
    let used = connected
        .as_ref()
        .and_then(|session| session.assistants.used(session.preferences));
    let working_on = connected
        .as_ref()
        .filter(|session| session.conversation.working);
    let can_send = editable && used.is_some() && !field.read(cx).value().trim().is_empty();
    let send = connected.as_ref().map(|session| session.on_send.clone());
    let kind = if can_send { primary_button } else { button };
    let ink = if can_send { white() } else { p.muted };
    let send = kind("agent-send", p, cx)
        .size(metrics::control_small(cx))
        .p(Pixels::ZERO)
        .child(icon(regular::ARROW_UP, metrics::ICON, ink))
        .accessibility_label(tr("agent-send"))
        .tooltip(tr("agent-send"))
        .disabled(!can_send)
        .when_some(send, |button, send| {
            button.on_click(move |_, window, cx| send(window, cx))
        });
    let stop = working_on.map(|session| {
        let stop = session.on_stop.clone();
        button("agent-stop", p, cx)
            .size(metrics::control_small(cx))
            .p(Pixels::ZERO)
            .child(icon(regular::STOP, metrics::ICON, p.ink))
            .accessibility_label(tr("agent-stop"))
            .tooltip(tr("agent-stop"))
            .on_click(move |_, window, cx| stop(window, cx))
    });
    let state = match working_on {
        Some(session) => Some(working(session.conversation)),
        None => (editable && used.is_some()).then(|| tr("agent-ready")),
    };
    let on_escape = working_on.map(|session| session.on_stop.clone());
    let dictate = connected
        .as_ref()
        .filter(|session| editable && session.dictation.read(cx).is_possible(cx))
        .map(|session| dictate_button(session, p, cx));
    let language = connected
        .as_ref()
        .filter(|_| dictate.is_some())
        .and_then(|session| {
            let on_language = session.on_language.clone();
            let (dictation, preferences) = (session.dictation, session.preferences);
            // With one alone it is of no use until someone speaks.
            (preferences.dictation.chosen().len() > 1 || dictation.read(cx).is_active(cx))
                .then(|| dictation::language_button(None, preferences, on_language, p, cx))?
        });
    let problem = connected
        .as_ref()
        .and_then(|session| session.dictation.read(cx).problem.clone());
    let body = PanelList::new("agent-scroll", body);
    let body = if let Some(session) = &connected {
        body.tracked(session.scroll)
    } else {
        body
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(Pixels::ZERO)
        .child(body)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .p(metrics::S12)
                .gap(metrics::S8)
                .border_t(metrics::SEPARATOR)
                .border_color(p.border)
                .when_some(on_escape, |composer, stop| {
                    composer.capture_key_down(move |event, window, cx| {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            stop(window, cx);
                        }
                    })
                })
                .children(decide_all)
                .children(connected.as_ref().map(|session| reach_row(session, p, cx)))
                .children(
                    connected
                        .as_ref()
                        .filter(|_| editable)
                        .and_then(|session| context_chip(session, p, cx)),
                )
                .child(
                    Textarea::new(field)
                        .disabled(!editable)
                        .small()
                        .aria_label(tr("agent-placeholder"))
                        .accessibility_id("agent-composer")
                        .text_size(metrics::text(cx))
                        .line_height(metrics::text(cx) + metrics::S4)
                        .rounded(metrics::RADIUS),
                )
                .children(problem.map(|problem| dictation::problem(problem, p, cx)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(metrics::S8)
                        .child(
                            div().flex().flex_1().min_w(Pixels::ZERO).children(
                                connected
                                    .as_ref()
                                    .zip(used)
                                    .map(|(session, used)| picker(session, used, p, cx)),
                            ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_shrink_0()
                                .children(language)
                                .children(dictate)
                                .children(stop)
                                .child(send),
                        ),
                ),
        )
        // Level with the one under the page.
        .child(status_bar(p, state, cx))
}

/// Bars that move with the voice while it listens, and a stop sign under the
/// pointer.
fn dictate_button(session: &Connection<'_>, p: Palette, cx: &App) -> Button {
    let speech = &session.dictation.read(cx).speech;
    let status = speech.read(cx).status();
    let label = tr(match status.is_active() {
        true => key("dictation-stop"),
        false => key("dictation-start"),
    });
    let dictate = session.on_dictate.clone();
    button("agent-dictate", p, cx)
        .size(metrics::control_small(cx))
        .p(Pixels::ZERO)
        .map(|button| match status.is_capturing() {
            true => button
                .text_color(p.accent)
                .child(SpeechIndicator::new(speech).with_size(metrics::ICON)),
            false => button.child(icon(regular::MIC, metrics::ICON, p.ink)),
        })
        .selected(status.is_capturing())
        .disabled(status.is_active() && !status.is_capturing())
        .accessibility_label(label.clone())
        .tooltip(label)
        .on_click(move |_, window, cx| dictate(window, cx))
}

fn unavailable(p: Palette) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(metrics::S8)
        .p(metrics::S16)
        .child(icon(regular::CHAT_SPARKLE, metrics::RAIL_ICON, p.muted))
        .child(
            div()
                .id("agent-disconnected")
                .test_support()
                .font_weight(FontWeight::SEMIBOLD)
                .child(tr("agent-disconnected")),
        )
}

/// What the panel says when there is no assistant to ask.
fn set_up(session: &Connection<'_>, p: Palette, cx: &App) -> impl IntoElement + use<> {
    let open = session.on_set_up.clone();
    div()
        .flex()
        .flex_col()
        .gap(metrics::S12)
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(tr("agent-none")),
        )
        .child(
            primary_button("agent-set-up", p, cx)
                .self_start()
                .label_text(tr("agent-set-up"), cx)
                .on_click(move |_, window, cx| open(window, cx)),
        )
}

fn conversation(
    scroll: Stateful<Div>,
    session: &Connection<'_>,
    edits: Vec<ProposedEdit>,
    p: Palette,
    cx: &App,
) -> Stateful<Div> {
    let conversation = session.conversation;
    let working = conversation.working;
    let last = conversation.entries.len().saturating_sub(1);
    let entries = conversation
        .entries
        .iter()
        .enumerate()
        .filter(|(index, _)| !conversation.goes_on(*index))
        .map(|(index, entry)| {
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(metrics::S4)
                .child(conversation_entry(
                    index,
                    entry,
                    working && index == last,
                    session,
                    p,
                    cx,
                ))
        });
    scroll
        .px(metrics::S12)
        .py(metrics::S12)
        .gap(metrics::S12)
        .text_size(metrics::text(cx))
        .line_height(metrics::text(cx) + metrics::S6)
        .children(entries)
        .when(
            session.assistants.used(session.preferences).is_none(),
            |panel| panel.child(set_up(session, p, cx)),
        )
        .children(
            conversation
                .waiting
                .iter()
                .enumerate()
                .map(|(index, sent)| {
                    let note = tr("agent-waiting");
                    let (text, context) = (&sent.text, sent.context.as_ref());
                    request(index, text, context, Some(note), p, cx)
                }),
        )
        .children(proposals(session, edits, p, cx))
        .when(!working, |panel| panel.children(questions(session, p, cx)))
}

fn questions(
    session: &Connection<'_>,
    p: Palette,
    cx: &App,
) -> impl Iterator<Item = impl IntoElement> {
    session
        .questions
        .iter()
        .enumerate()
        .map(move |(index, question)| {
            let choice = |id: &'static str, label: &SharedString, answer: bool| {
                let decide = question.decide.clone();
                button((id, index), p, cx)
                    .label_text(label.clone(), cx)
                    .h(metrics::control_small(cx))
                    .on_click(move |_, window, cx| decide(answer, window, cx))
            };
            let title = div()
                .px(metrics::S4)
                .font_weight(FontWeight::SEMIBOLD)
                .child(question.title.clone());
            let row = change_card(("agent-question", index), title, None, None, p, cx)
                .children(
                    question
                        .detail
                        .clone()
                        .map(|detail| div().px(metrics::S4).text_color(p.muted).child(detail)),
                )
                .child(
                    div()
                        .flex()
                        .gap(metrics::S4)
                        .justify_end()
                        .children(question.no.as_ref().map(|no| choice("agent-no", no, false)))
                        .child(choice("agent-yes", &question.yes, true)),
                );
            FocusRow::new(("agent-question-focus", index), row, session.scroll)
        })
}

/// The conversations that are kept, the last one first.
fn conversations(session: &Connection<'_>, p: Palette, cx: &App) -> Option<Div> {
    let rows = session.past.iter().enumerate().map(|(index, past)| {
        FocusRow::new(
            ("agent-past-focus", index),
            past_row(index, past, session, p, cx),
            session.scroll,
        )
    });
    let list = div()
        .flex()
        .flex_col()
        .gap(metrics::S8)
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(tr("agent-past")),
        )
        .child(div().flex().flex_col().children(rows));
    (!session.past.is_empty()).then_some(list)
}

/// A conversation: what was asked first, about what, and when.
fn past_row(
    index: usize,
    past: &Past,
    session: &Connection<'_>,
    p: Palette,
    cx: &App,
) -> Stateful<Div> {
    let (go_back, forget) = (session.on_go_back.clone(), session.on_forget.clone());
    let (file, forgotten) = (past.file.clone(), past.file.clone());
    let is_at_work = session.at_work.contains(&past.file);
    let time = match is_at_work {
        true => tr("agent-at-work"),
        false => CommentTime::Date(past.time).label(Utc::now()),
    };
    let about: Vec<_> = past.about.iter().map(|one| one.name.as_ref()).collect();
    let about = about.join(", ");
    let group = SharedString::from(format!("agent-past-{index}"));
    div()
        .id(("agent-past-row", index))
        .group(group.clone())
        .flex()
        .items_center()
        .gap(metrics::S4)
        .child(
            button(("agent-past", index), p, cx)
                .flex_1()
                .min_w(Pixels::ZERO)
                .h_auto()
                .px(metrics::S4)
                .py(metrics::S4)
                .accessibility_label(past.title.clone())
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(past.title.clone()))
                        .child(
                            div()
                                .truncate()
                                .text_size(metrics::text_small(cx))
                                .text_color(p.muted)
                                .child(format!("{time} · {about}")),
                        ),
                )
                .on_click(move |_, window, cx| go_back(file.clone(), window, cx)),
        )
        .when(!is_at_work, |row| {
            row.child(
                button(("agent-forget", index), p, cx)
                    .size(metrics::control_small(cx))
                    .p(Pixels::ZERO)
                    .child(icon(regular::DELETE, metrics::ICON, p.muted))
                    .accessibility_label(tr("agent-forget"))
                    .tooltip(tr("agent-forget"))
                    .invisible()
                    .group_hover(group, |button| button.visible())
                    .on_click(move |_, window, cx| forget(forgotten.clone(), window, cx)),
            )
        })
}

/// That the assistant is at work, and for how long, always in sight.
fn working(conversation: &Conversation) -> SharedString {
    let started = conversation.started;
    let seconds = started.map_or(0, |started| started.elapsed().as_secs());
    let mut args = FluentArgs::new();
    args.set("time", format!("{}:{:02}", seconds / 60, seconds % 60));
    tr_args("agent-working", &args)
}

/// How much of a text the assistant works with is named in a line.
const EXCERPT: usize = 72;

/// A button as wide as the panel, with its label at the start.
pub fn wide_button(id: impl Into<ElementId>, label: SharedString, p: Palette, cx: &App) -> Button {
    button(id, p, cx)
        .w_full()
        .accessibility_label(label.clone())
        .child(
            div()
                .w_full()
                .truncate()
                .text_size(metrics::text_small(cx))
                .child(label.clone().test_text(label)),
        )
}

/// What the assistant can read and change, and what else it could.
fn reach_row(session: &Connection<'_>, p: Palette, cx: &App) -> impl IntoElement + use<> {
    let reach = &session.reach;
    let small = metrics::control_small(cx);
    let named = |one: &About| {
        div()
            .flex()
            .items_center()
            .gap(metrics::S4)
            .min_w(Pixels::ZERO)
            .text_size(metrics::text_small(cx))
            .child(crate::explorer::tree_icon(one.glyph, p.muted))
            .child(div().truncate().child(one.name.clone()))
    };
    let subjects = reach.subjects.iter().enumerate().map(|(index, one)| {
        let remove = reach.on_remove.clone().map(|remove| {
            button(("agent-leave-out", index), p, cx)
                .px(metrics::S4)
                .h(small)
                .child(icon(regular::DISMISS, metrics::SMALL_ICON, p.muted))
                .accessibility_label(tr("agent-leave-out"))
                .tooltip(tr("agent-leave-out"))
                .on_click(move |_, window, cx| remove(index, window, cx))
        });
        named(one)
            .id(("agent-subject", index))
            .test_support()
            .aria_label(one.name.clone())
            .max_w_full()
            .h(small)
            .pl(metrics::S8)
            .when(remove.is_none(), |chip| chip.pr(metrics::S8))
            .rounded(metrics::RADIUS)
            .bg(p.panel_step)
            .children(remove)
    });
    let front = reach.offers.first().filter(|_| reach.offers_front);
    let front = front.map(|one| {
        let add = reach.on_add.clone();
        let mut args = FluentArgs::new();
        args.set("name", one.name.to_string());
        let label = tr_args("agent-include-name", &args);
        button("agent-include-front", p, cx)
            .h(small)
            .max_w_full()
            .min_w(Pixels::ZERO)
            .px(metrics::S8)
            .border(metrics::SEPARATOR)
            .border_color(p.border)
            .accessibility_label(label.clone())
            .tooltip(label)
            .child(
                named(&About {
                    name: one.name.clone(),
                    glyph: regular::ADD,
                })
                .text_color(p.muted),
            )
            .on_click(move |_, window, cx| add(0, window, cx))
    });
    let others: Vec<_> = reach
        .offers
        .iter()
        .map(|one| one.name.clone())
        .enumerate()
        .skip(usize::from(reach.offers_front))
        .collect();
    let more = (!others.is_empty()).then(|| {
        let add = reach.on_add.clone();
        button("agent-include", p, cx)
            .menu_trigger()
            .size(small)
            .p(Pixels::ZERO)
            .child(icon(regular::ADD, metrics::ICON, p.muted))
            .accessibility_label(tr("agent-include"))
            .tooltip(tr("agent-include"))
            .dropdown_menu(move |menu, _, _| {
                others.iter().fold(menu, |menu, (index, name)| {
                    let (add, index) = (add.clone(), *index);
                    menu.item(
                        PopupMenuItem::new(name.clone())
                            .on_click(move |_, window, cx| add(index, window, cx)),
                    )
                })
            })
    });
    div()
        .id("agent-reach")
        .flex()
        .flex_wrap()
        .items_center()
        .gap(metrics::S4)
        .children(subjects)
        .children(front)
        .children(more)
        .when(reach.subjects.is_empty(), |row| {
            row.child(
                div()
                    .text_size(metrics::text_small(cx))
                    .text_color(p.muted)
                    .child(tr("agent-disconnected")),
            )
        })
}

fn context_chip(session: &Connection<'_>, p: Palette, cx: &App) -> Option<AnyElement> {
    let context = session.context.as_ref()?;
    let on_toggle = session.on_toggle_context.clone();
    let toggle = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        on_toggle(window, cx);
    };
    Some(if session.attach_context {
        let source = context.text.clone();
        div()
            .id("agent-context")
            .test_support()
            .flex()
            .items_center()
            .gap(metrics::S4)
            .self_start()
            .rounded(metrics::RADIUS)
            .pl(metrics::S8)
            .bg(p.panel_step)
            .text_size(metrics::text_small(cx))
            .child(context.label.clone())
            .tooltip(move |window, cx| tooltip(excerpt(&source, EXCERPT), cx).build(window, cx))
            .child(
                button("agent-remove-context", p, cx)
                    .px(metrics::S4)
                    .h(metrics::control_small(cx))
                    .child(icon(regular::DISMISS, metrics::ICON, p.muted))
                    .accessibility_label(tr("agent-remove-context"))
                    .on_click(toggle),
            )
            .into_any_element()
    } else {
        button("agent-add-context", p, cx)
            .self_start()
            .label_text(tr("agent-add-context"), cx)
            .on_click(toggle)
            .into_any_element()
    })
}

/// What the user said, and whether the assistant has yet to read it.
fn request(
    index: usize,
    text: &SharedString,
    context: Option<&Attachment>,
    waiting: Option<SharedString>,
    p: Palette,
    cx: &App,
) -> AnyElement {
    let note = |id: &'static str| {
        div()
            .id((id, index))
            .text_size(metrics::text_small(cx))
            .text_color(p.muted)
    };
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(metrics::S4)
        .p(metrics::S8)
        .bg(p.panel_step)
        .rounded(metrics::RADIUS)
        .child(text.clone())
        .when_some(context, |entry, context| {
            let source = context.text.clone();
            entry.child(
                note("agent-sent-context")
                    .child(context.label.clone())
                    .tooltip(move |window, cx| {
                        tooltip(excerpt(&source, EXCERPT), cx).build(window, cx)
                    }),
            )
        })
        .when_some(waiting, |entry, waiting| {
            entry.child(note("agent-waiting").test_support().child(waiting))
        })
        .into_any_element()
}

fn conversation_entry(
    index: usize,
    entry: &Entry,
    latest: bool,
    session: &Connection<'_>,
    p: Palette,
    cx: &App,
) -> AnyElement {
    match entry {
        Entry::User { text, context } => request(index, text, context.as_ref(), None, p, cx),
        Entry::Reply(text) => div()
            .flex()
            .flex_col()
            .gap(metrics::S4)
            .child(
                // A picture's address could carry the document's text to
                // whoever wrote it there, so none is loaded.
                TextView::markdown(("agent-reply", index), without_math(text))
                    .image_source(|_| ImageSource::Resource(Resource::Embedded("".into())))
                    .selectable(true),
            )
            .when(!latest, |reply| {
                let text = text.clone();
                reply.child(
                    button(("agent-copy", index), p, cx)
                        .self_start()
                        .size(metrics::control_small(cx))
                        .p(Pixels::ZERO)
                        .child(icon(regular::COPY, metrics::ICON, p.muted))
                        .accessibility_label(tr("agent-copy"))
                        .tooltip(tr("agent-copy"))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                        }),
                )
            })
            .into_any_element(),
        Entry::Thought { text, open } => {
            let toggle = session.on_toggle_thought.clone();
            let open = *open || latest;
            div()
                .flex()
                .flex_col()
                .text_color(p.muted)
                .child(
                    button(("agent-thought", index), p, cx)
                        .self_start()
                        .h(metrics::control_small(cx))
                        .px(Pixels::ZERO)
                        .child(icon(
                            if open {
                                regular::CHEVRON_DOWN
                            } else {
                                regular::CHEVRON_RIGHT
                            },
                            metrics::ICON,
                            p.muted,
                        ))
                        .label_text(
                            tr(if latest {
                                key("agent-thinking")
                            } else {
                                key("agent-thought")
                            }),
                            cx,
                        )
                        .selected(open)
                        .on_click(move |_, window, cx| toggle(index, window, cx)),
                )
                .when(open, |thought| {
                    thought.child(
                        div()
                            .pl(metrics::S12)
                            .border_l(metrics::SEPARATOR)
                            .border_color(p.border)
                            .text_size(metrics::text_small(cx))
                            .child(
                                TextView::markdown(
                                    ("agent-thought-text", index),
                                    without_math(text),
                                )
                                .image_source(|_| {
                                    ImageSource::Resource(Resource::Embedded("".into()))
                                })
                                .selectable(true),
                            ),
                    )
                })
                .into_any_element()
        }
        Entry::Step { action, state, .. } => step(index, action, *state, p),
        Entry::Activity(text) => {
            activity(text.clone(), regular::CHECKMARK, p.muted).into_any_element()
        }
        Entry::Error(text) => failure(text.clone(), p).into_any_element(),
    }
}

fn step(index: usize, action: &Action, state: StepState, p: Palette) -> AnyElement {
    let mut args = FluentArgs::new();
    args.set(
        "state",
        match state {
            StepState::Running => "running",
            StepState::Done => "done",
            StepState::Failed => "failed",
        },
    );
    let (label, glyph) = match action {
        Action::Read => (key("agent-step-read"), regular::DOCUMENT_TEXT),
        Action::Find(text) => {
            args.set("text", excerpt(text, EXCERPT));
            (key("agent-step-find"), regular::SEARCH)
        }
        Action::Replace { old, new } => {
            args.set("old", excerpt(old, EXCERPT));
            args.set("new", excerpt(new, EXCERPT));
            let label = if new.is_empty() {
                key("agent-step-remove")
            } else {
                key("agent-step-replace")
            };
            (label, regular::EDIT)
        }
        Action::Write { words } => {
            args.set("words", *words);
            (key("agent-step-write"), regular::EDIT)
        }
        Action::Set => (key("agent-step-set"), regular::SETTINGS),
        Action::Show(place) => {
            args.set("place", excerpt(place, EXCERPT));
            (key("agent-step-show"), regular::EYE)
        }
        Action::Change { count } => {
            args.set("count", *count);
            (key("agent-step-change"), regular::EDIT)
        }
        Action::Comment => (key("agent-step-comment"), regular::COMMENT),
        Action::Pages => (key("agent-step-pages"), regular::DOCUMENT_MULTIPLE),
        Action::Part { change, name } => {
            args.set("name", excerpt(name, EXCERPT));
            match change.as_str() {
                "add" => (key("agent-step-add-part"), regular::DOCUMENT_MULTIPLE),
                "delete" => (key("agent-step-delete-part"), regular::DOCUMENT_MULTIPLE),
                "rename" => (key("agent-step-rename-part"), regular::DOCUMENT_MULTIPLE),
                _ => (key("agent-step-move-part"), regular::DOCUMENT_MULTIPLE),
            }
        }
        Action::Ask => (key("agent-step-ask"), regular::DOCUMENT_TEXT),
        Action::Check => (key("agent-step-check"), regular::CHECKMARK_CIRCLE),
        Action::Query => (key("agent-step-query"), regular::DATABASE),
        Action::Look => (key("agent-step-look"), regular::EYE),
        Action::Open => (key("agent-step-open"), regular::EYE),
        Action::Adjust => (key("agent-step-adjust"), regular::SETTINGS),
        Action::SearchWeb(query) if query.is_empty() => (key("agent-step-web"), regular::SEARCH),
        Action::SearchWeb(query) => {
            args.set("query", excerpt(query, EXCERPT));
            (key("agent-step-search"), regular::SEARCH)
        }
        Action::ReadPage(url) => {
            let page = url.split_once("://").map_or(url.as_str(), |(_, page)| page);
            args.set("page", page.split('/').next().unwrap_or(page).to_owned());
            (key("agent-step-page"), regular::LINK)
        }
    };
    let label = tr_args(label, &args);
    let glyph = match state {
        StepState::Failed => regular::DISMISS,
        StepState::Running | StepState::Done => glyph,
    };
    div()
        .id(("agent-step", index))
        .test_support()
        .flex()
        .gap(metrics::S8)
        .items_start()
        .text_color(p.muted)
        .child(icon(glyph, metrics::ICON, p.muted))
        .child(
            div()
                .flex_1()
                .min_w(Pixels::ZERO)
                .line_clamp(2)
                .text_ellipsis()
                .child(label.clone()),
        )
        .tooltip(move |window, cx| tooltip(label.clone(), cx).build(window, cx))
        .into_any_element()
}

fn failure(text: SharedString, p: Palette) -> impl IntoElement {
    let color = CommandFamily::Red.color(p);
    activity(text, regular::DISMISS_CIRCLE, color)
}

fn activity(text: SharedString, glyph: &'static str, color: Hsla) -> impl IntoElement {
    div()
        .flex()
        .gap(metrics::S8)
        .items_start()
        .flex_shrink_0()
        .text_color(color)
        .child(icon(glyph, metrics::ICON, color))
        .child(div().min_w(Pixels::ZERO).child(text))
}

/// The decision on every suggestion, in sight however long the answer is.
fn decide_all_row(session: &Connection<'_>, all_valid: bool, p: Palette, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .text_size(metrics::text(cx))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(tr("agent-proposals")),
        )
        .children(
            session
                .tools
                .as_ref()
                .map(|tools| decide(tools, None, all_valid, session.decides, p, cx)),
        )
}

fn proposals(
    session: &Connection<'_>,
    edits: Vec<ProposedEdit>,
    p: Palette,
    cx: &App,
) -> impl Iterator<Item = impl IntoElement> {
    let editable = session.decides;
    let edits = session.tools.iter().zip([edits]);
    let edits = edits.flat_map(|(tools, edits)| edits.into_iter().map(move |edit| (tools, edit)));
    edits.map(move |(tools, item)| {
        let ProposedEdit {
            id,
            valid,
            title,
            before,
            after,
        } = item;
        let reveal = tools.clone();
        let title = wide_button(("agent-reveal", id), title, p, cx)
            .px(metrics::S4)
            .disabled(!editable || !valid)
            .on_click(move |_, window, cx| {
                reveal.reveal(id, window, cx);
            });
        let row = change_card(("agent-proposal", id), title, before, after, p, cx)
            .when(!valid, |card| {
                card.child(
                    div()
                        .text_color(CommandFamily::Red.color(p))
                        .child(tr("agent-stale-edit")),
                )
            })
            .child(decide(tools, Some(id), editable && valid, editable, p, cx));
        FocusRow::new(("agent-proposal-focus", id), row, session.scroll)
    })
}

fn decide(
    tools: &Rc<dyn AgentTools>,
    id: Option<usize>,
    can_accept: bool,
    can_reject: bool,
    p: Palette,
    cx: &App,
) -> impl IntoElement + use<> {
    let tools = tools.clone();
    decision_buttons(
        id,
        can_reject,
        can_accept,
        p,
        cx,
        move |accept, window, cx| {
            tools.decide(id, *accept, window, cx);
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{Action, Attachment, Conversation, Entry, Event, StepState, without_math};

    #[test]
    fn amounts_of_dollars_are_not_formulas() {
        let said = |text: &str| without_math(&text.to_owned().into()).to_string();
        assert_eq!(said("$2M, or **$5 each**"), "\\$2M, or **\\$5 each**");
        assert_eq!(said("`=$A$1` and \\$3"), "`=$A$1` and \\$3");
    }

    #[test]
    fn a_conversation_takes_the_answer_as_it_arrives() {
        let mut chat = Conversation::default();
        assert!(chat.submit("Longer terms".into(), None));
        assert!(!chat.submit("Too soon".into(), None));
        let step = |action| Event::Step {
            id: "1".into(),
            action,
        };
        let done = Event::StepDone {
            id: "1".into(),
            problem: None,
        };
        for event in [
            Event::Think("\n\n".into()),
            Event::Think("Hm".into()),
            Event::Say("\n\n".into()),
            Event::Say("On ".into()),
            Event::Say("it.".into()),
            step(Action::Write { words: 1 }),
            step(Action::Write { words: 9 }),
        ] {
            chat.take(event);
        }
        assert!(chat.edited(&done));
        chat.take(done);
        chat.take(Event::StepDone {
            id: "unknown".into(),
            problem: Some("Gone".into()),
        });
        chat.take(step(Action::Read));
        chat.take(Event::Step {
            id: "2".into(),
            action: Action::Read,
        });
        chat.take(Event::Say("Done.".into()));
        chat.take(Event::Say("\n\n".into()));
        chat.take(Event::Say("Bye.".into()));
        chat.finish(None);
        assert!(matches!(
            chat.entries.as_slice(),
            [
                Entry::User { .. },
                Entry::Thought { open: false, .. },
                Entry::Reply(first),
                Entry::Step { state: StepState::Done, .. },
                // It never finished.
                Entry::Step { state: StepState::Failed, .. },
                Entry::Reply(last),
            ] if first == "On it." && last == "Done.\n\nBye."
        ));
        // Both have one row.
        assert!(chat.goes_on(3) && !chat.goes_on(4));
        let prompt = chat.prompt("Guide");
        assert!(prompt.contains("User:\nLonger terms\n\nYou:\nOn it.\n"));
        assert!(!prompt.contains("Hm"));
        chat.toggle_thought(1);
        assert!(matches!(chat.entries[1], Entry::Thought { open: true, .. }));
    }

    #[test]
    fn what_is_said_meanwhile_waits_until_it_is_read() {
        let mut chat = Conversation::default();
        assert_eq!(chat.add("Nobody works".into(), None), None);
        assert!(chat.submit("Longer terms".into(), None));
        assert_eq!(chat.add(" ".into(), None), None);
        let context = Attachment {
            label: "Clause 2".into(),
            text: "Price".into(),
        };
        let first = chat.add("Shorter".into(), Some(context)).unwrap();
        let second = chat.add("In English".into(), None).unwrap();
        assert_eq!(first.text, "[Clause 2: Price]\nShorter");
        assert_ne!(first.id, second.id);
        assert_eq!(chat.entries.len(), 1);
        chat.take(Event::Heard(first.id));
        chat.take(Event::Heard("the request itself".into()));
        assert!(matches!(&chat.entries[1], Entry::User { text, .. } if text == "Shorter"));
        // The assistant ended without the second, which is the next request.
        assert!(!chat.resume());
        chat.finish(None);
        assert!(chat.resume());
        assert!(chat.working);
        assert!(matches!(&chat.entries[2], Entry::User { text, .. } if text == "In English"));
        chat.add("Too late".into(), None).unwrap();
        chat.finish(None);
        assert_eq!(chat.withdraw(), ["Too late"]);
        assert!(!chat.resume());
    }
}
