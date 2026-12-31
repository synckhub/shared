//! A conversation with its composer and the request being answered.
use std::{path::PathBuf, time::Duration};

use async_channel::{Receiver, Sender};
use gpui_kit::{
    component::input::{InputEvent, TextareaState},
    prelude::*,
    *,
};

use super::{
    Assistant, AssistantSettings, Assistants, Attachment, Choice, Conversation, Entry, Event,
    Message, composer,
};
use crate::{
    dictation::{Dictation, Ended},
    l10n::tr,
    metrics, statistics,
};

pub struct Talk {
    pub conversation: Conversation,
    pub composer: Entity<TextareaState>,
    pub dictation: Entity<Dictation>,
    /// Send it once the last words are there.
    sends: bool,
    pub scroll: ScrollHandle,
    pub attach_context: bool,
    /// Where it is kept, once something was said.
    pub file: Option<PathBuf>,
    turn: Option<Answering>,
}

pub enum TalkEvent {
    /// Someone wants to send what is in the composer.
    Send,
    /// There is more to keep.
    Said,
}

impl EventEmitter<TalkEvent> for Talk {}

/// A request being answered. Dropping it stops the assistant.
struct Answering {
    /// Takes what the user says meanwhile.
    messages: Sender<Message>,
    _task: Task<()>,
}

impl Talk {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dictation = Dictation::new(window, cx);
        Self::hearing(dictation, window, cx)
    }

    pub(crate) fn hearing(
        dictation: Entity<Dictation>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let composer = composer(window, cx);
        cx.subscribe(&composer, |_: &mut Self, _, event, cx| match event {
            InputEvent::PressEnter {
                shift: false,
                secondary: false,
            } => cx.emit(TalkEvent::Send),
            InputEvent::Change => cx.notify(),
            _ => {}
        })
        .detach();
        cx.observe(&dictation, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&dictation, |talk: &mut Self, _, ended: &Ended, cx| {
            if std::mem::take(&mut talk.sends) && ended.is_whole {
                cx.emit(TalkEvent::Send);
            }
        })
        .detach();
        Self {
            conversation: Conversation::default(),
            composer,
            dictation,
            sends: false,
            scroll: ScrollHandle::new(),
            attach_context: true,
            file: None,
            turn: None,
        }
    }

    /// Goes on with an earlier conversation.
    pub fn resume(&mut self, conversation: Conversation, file: PathBuf) {
        self.conversation = conversation;
        self.file = Some(file);
        self.scroll.scroll_to_bottom();
    }

    /// Change the conversation, and stay at its end unless the reader left it.
    pub fn change<T>(
        &mut self,
        change: impl FnOnce(&mut Conversation) -> T,
        cx: &mut Context<Self>,
    ) -> T {
        let left = self.scroll.max_offset().y + self.scroll.offset().y;
        let changed = change(&mut self.conversation);
        if left < metrics::S24 {
            self.scroll.scroll_to_bottom();
        }
        cx.notify();
        changed
    }

    /// Adds what came of an answer after its end.
    pub fn note(&mut self, entry: Entry, cx: &mut Context<Self>) {
        self.change(|chat| chat.entries.push(entry), cx);
        cx.emit(TalkEvent::Said);
    }

    /// Takes a part of the answer. Whether there was an edit in it.
    pub fn take(&mut self, events: Vec<Event>, cx: &mut Context<Self>) -> bool {
        if events
            .iter()
            .any(|one| matches!(one, Event::StepDone { .. }))
        {
            cx.emit(TalkEvent::Said);
        }
        self.change(
            |chat| {
                events.into_iter().fold(false, |edited, event| {
                    let edits = chat.edited(&event);
                    chat.take(event);
                    edited | edits
                })
            },
            cx,
        )
    }

    /// Take what is in the composer: a new request, or something more for the
    /// assistant at work. Whether there is a request to [begin](Self::begin).
    pub fn send(
        &mut self,
        context: Option<Attachment>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Sent> {
        if self.dictation.read(cx).is_active(cx) {
            self.sends = true;
            self.dictation.update(cx, Dictation::stop);
            return None;
        }
        let text = self.composer.read(cx).value();
        let chat = &mut self.conversation;
        let sent = if let Some(turn) = &self.turn {
            let message = chat.add(text, context)?;
            // One it can no longer take waits for the next request.
            let _ = turn.messages.try_send(message);
            Sent::Added
        } else if chat.submit(text, context) {
            Sent::Request
        } else {
            return None;
        };
        self.composer
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.attach_context = true;
        self.scroll.scroll_to_bottom();
        cx.emit(TalkEvent::Said);
        cx.notify();
        Some(sent)
    }

    /// The last request is being answered by the task that `answer` starts. It
    /// is given what the user says meanwhile.
    pub fn begin(&mut self, answer: impl FnOnce(Receiver<Message>) -> Task<()>) {
        let (say, messages) = async_channel::unbounded();
        self.turn = Some(Answering {
            messages: say,
            _task: answer(messages),
        });
    }

    pub fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.take().is_none() {
            return;
        }
        let stopped = Entry::Activity(tr("agent-stopped"));
        self.change(|chat| chat.finish(Some(stopped)), cx);
        self.take_back(window, cx);
        cx.emit(TalkEvent::Said);
    }

    /// The assistant is done. Whether it is to be asked again, since the user
    /// said something that it did not hear.
    pub fn finish(
        &mut self,
        last: Option<Entry>,
        failed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        statistics::count(&["assistant", if failed { "failed" } else { "answered" }]);
        self.change(|chat| chat.finish(last), cx);
        self.turn = None;
        cx.emit(TalkEvent::Said);
        if failed {
            self.take_back(window, cx);
            return false;
        }
        let again = self.conversation.resume();
        if again {
            self.scroll.scroll_to_bottom();
        }
        again
    }

    /// Return to the composer what the assistant did not read.
    fn take_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut unread = self.conversation.withdraw();
        if unread.is_empty() {
            return;
        }
        self.dictation.update(cx, Dictation::leave);
        self.composer.update(cx, |input, cx| {
            unread.push(input.value());
            input.set_value(unread.join("\n").trim_end().to_owned(), window, cx);
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Request,
    /// The assistant at work has it.
    Added,
}

/// The assistant to ask and how it is to work, once its program has answered.
pub async fn ready<S: AssistantSettings>(cx: &mut AsyncApp) -> Result<(Assistant, Choice), String> {
    loop {
        let ready = cx.update(|cx| {
            let preferences = cx.global::<S>().assistants();
            cx.global::<Assistants>()
                .ready(preferences)
                .map(|connected| {
                    let chosen = preferences.of(connected.assistant.provider);
                    let choice = chosen.offered(&connected.models);
                    (connected.assistant, choice)
                })
        });
        match ready {
            Ok(ready) => return Ok(ready),
            Err(Some(asking)) => {
                let _ = asking.recv().await;
            }
            Err(None) => return Err(tr("agent-none").into()),
        }
    }
}

/// Shows the time that a request has taken, for as long as it is held.
pub fn clock<V: 'static>(view: WeakEntity<V>, cx: &AsyncApp) -> Task<()> {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if view.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    })
}
