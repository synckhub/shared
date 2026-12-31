//! Speaking into a text of the app. The words go where the caret is, also when the
//! person types or moves it meanwhile. They are heard on this computer itself: by the
//! engine of macOS or by TinyASR.
mod several;
mod stand;

use std::{cell::RefCell, ops::Range, rc::Rc, time::Duration};

pub use ::dictation::Engine;
pub use ::dictation::{Edit, difference};
use ::dictation::{Event, Language, Places, Problem as Failure, Speaker};
use fluent_bundle::FluentArgs;
use gpui_kit::{
    base::TestSupportExt as _,
    component::{
        Disableable as _, Sizable as _,
        input::TextareaState,
        menu::{DropdownMenu as _, PopupMenuItem},
        speech::{
            RecognitionSession, SpeechError, SpeechEvent, SpeechRecognizer, SpeechSink,
            SpeechState, SpeechWaveform,
        },
    },
    prelude::*,
    *,
};
pub use several::{Open, Several, Texts};
pub use stand::Stand;

use crate::{
    agent::{AssistantSettings, Assistants, Preferences},
    icons::regular,
    interaction::floating_surface,
    l10n::{tr, tr_args},
    metrics,
    palette::{CommandFamily, Palette},
    statistics,
    widgets::{ButtonLabel as _, MenuTrigger as _, button, icon},
};

pub type Act = Rc<dyn Fn(&mut Window, &mut App)>;
pub type OnLanguage = Rc<dyn Fn(String, &mut Window, &mut App)>;

pub fn engine_name(engine: Engine) -> SharedString {
    tr(match engine {
        Engine::Apple => "dictation-apple",
        Engine::TinyAsr => "dictation-tiny-asr",
    })
}

/// Who listens, and for which language. Without one it is that of the system.
#[derive(Clone, Default)]
pub struct Wanted {
    pub engine: Engine,
    pub language: Option<String>,
}

impl Wanted {
    /// As the person has it in the settings.
    pub fn now<S: AssistantSettings>(cx: &App) -> Self {
        let preferences = cx.global::<S>().assistants();
        Self {
            engine: preferences.dictation_engine,
            language: preferences.dictation.current().map(Into::into),
        }
    }
}

/// By then a language has usually arrived. If not, the next try says so again.
const DOWNLOADING_SHOWN: Duration = Duration::from_secs(5);

/// Listens as is wanted at the time.
#[derive(Clone, Default)]
struct Listener {
    wanted: Rc<RefCell<Wanted>>,
    speaker: Rc<RefCell<Option<Speaker>>>,
}

impl Listener {
    fn part(&self) {
        if let Some(speaker) = &mut *self.speaker.borrow_mut() {
            speaker.part();
        }
    }
}

struct Session {
    speaker: Rc<RefCell<Option<Speaker>>>,
    _events: Task<()>,
}

impl RecognitionSession for Session {
    fn push_audio(&mut self, samples: &[i16], _: &mut App) {
        if let Some(speaker) = &*self.speaker.borrow() {
            speaker.push(samples);
        }
    }

    fn finish(&mut self, _: &mut App) {
        if let Some(speaker) = &*self.speaker.borrow() {
            speaker.finish();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.speaker.take();
    }
}

impl SpeechRecognizer for Listener {
    fn start(
        &self,
        sink: SpeechSink,
        cx: &mut App,
    ) -> Result<Box<dyn RecognitionSession>, SpeechError> {
        let wanted = self.wanted.borrow();
        let engine = match wanted.engine {
            Engine::Apple => "apple",
            Engine::TinyAsr => "tiny-asr",
        };
        statistics::count(&["dictation", engine]);
        let started = wanted.engine.start(wanted.language.as_deref());
        let (speaker, mut events) = started.map_err(SpeechError::recognizer)?;
        let events = cx.spawn(async move |cx| {
            while let Some(event) = events.next().await {
                cx.update(|cx| match event {
                    Event::Ready => sink.ready(cx),
                    Event::Hypothesis(text) => sink.hypothesis(text, cx),
                    Event::Phrase(text) => sink.phrase(text, cx),
                    // A line for each part, as `Places` reads it.
                    Event::Parted => sink.phrase("\n", cx),
                    Event::Finished => sink.finish(cx),
                    Event::Failed(problem) => sink.error(SpeechError::recognizer(problem), cx),
                });
            }
        });
        *self.speaker.borrow_mut() = Some(speaker);
        Ok(Box::new(Session {
            speaker: self.speaker.clone(),
            _events: events,
        }))
    }
}

/// A text that takes what is said.
pub trait Text {
    fn focus(&self, window: &mut Window, cx: &mut App);
    /// Calls [`Dictation::follow`] whenever the text or its selection changed.
    fn follow(&self, window: &mut Window, cx: &mut Context<Dictation>) -> Subscription;
    fn text(&self, cx: &App) -> String;
    fn selection(&self, cx: &App) -> Range<usize>;
    /// A character that is being composed would break off.
    fn is_composing(&self, cx: &App) -> bool;
    /// Puts it in the text, so that nothing breaks off.
    fn end_composing(&self, _: &mut Window, _: &mut App) {}
    /// Whether one is in a short entry, and not among sentences.
    fn is_terse(&self, _: &App) -> bool {
        false
    }
    /// Whether the text took it.
    fn write(&self, edit: Edit, window: &mut Window, cx: &mut App) -> bool;
    /// One after the other.
    fn take_back(&self, edits: Vec<Edit>, window: &mut Window, cx: &mut App) {
        for edit in edits {
            self.write(edit, window, cx);
        }
    }
}

impl Text for Entity<TextareaState> {
    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle(cx).focus(window, cx);
    }

    fn follow(&self, window: &mut Window, cx: &mut Context<Dictation>) -> Subscription {
        cx.observe_in(self, window, |dictation, _, window, cx| {
            dictation.follow(false, window, cx);
        })
    }

    fn text(&self, cx: &App) -> String {
        self.read(cx).value().into()
    }

    fn selection(&self, cx: &App) -> Range<usize> {
        self.read(cx).selected_range()
    }

    fn is_composing(&self, cx: &App) -> bool {
        self.read(cx).is_composing()
    }

    fn write(&self, edit: Edit, window: &mut Window, cx: &mut App) -> bool {
        self.update(cx, |input, cx| {
            input.set_selected_range(edit.range, cx);
            input.replace(edit.text, window, cx);
            input.set_selected_range(edit.selection, cx);
        });
        true
    }
}

struct Place {
    text: Rc<dyn Text>,
    places: Places,
    _changes: Subscription,
    _escape: Subscription,
}

/// No more words come. They are all there if it `is_whole`.
pub struct Ended {
    pub is_whole: bool,
}

pub struct Dictation {
    pub speech: Entity<SpeechState>,
    listener: Listener,
    /// Why the last one ended before its time.
    pub problem: Option<Problem>,
    /// Takes away a problem that solves itself.
    passing: Option<Task<()>>,
    place: Option<Place>,
    /// Go on in this language once the last words are there.
    turn_to: Option<Wanted>,
    _events: [Subscription; 2],
}

impl EventEmitter<Ended> for Dictation {}

/// The one that started last. There is one microphone, so another text ends it.
struct Latest(WeakEntity<Dictation>);

impl Global for Latest {}

impl Dictation {
    pub fn new(window: &mut Window, cx: &mut App) -> Entity<Self> {
        let listener = Listener::default();
        let speech = cx.new(|cx| SpeechState::new(cx).recognizer(listener.clone()));
        Self::hearing(speech, listener, window, cx)
    }

    fn hearing(
        speech: Entity<SpeechState>,
        listener: Listener,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| Self {
            _events: [
                cx.observe(&speech, |_, _, cx| cx.notify()),
                cx.subscribe_in(&speech, window, Self::heard),
            ],
            speech,
            listener,
            problem: None,
            passing: None,
            place: None,
            turn_to: None,
        })
    }

    /// Whether this computer can listen at all.
    pub fn is_possible(&self, cx: &App) -> bool {
        self.speech.read(cx).has_recognizer()
    }

    pub fn is_active(&self, cx: &App) -> bool {
        self.speech.read(cx).status().is_active()
    }

    /// The words go over what is selected.
    pub fn start(
        &mut self,
        text: Rc<dyn Text>,
        wanted: Wanted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_active(cx) {
            return;
        }
        let this = cx.weak_entity();
        let latest = cx.try_global::<Latest>().map(|latest| latest.0.clone());
        if let Some(latest) = latest.filter(|latest| *latest != this) {
            let _ = latest.update(cx, Self::leave);
        }
        cx.set_global(Latest(this));
        text.focus(window, cx);
        let places = Places::new(&text.text(cx), text.selection(cx));
        self.place = Some(Place {
            places,
            _changes: text.follow(window, cx),
            _escape: Self::stop_on_escape(window, cx),
            text,
        });
        self.turn_to = None;
        *self.listener.wanted.borrow_mut() = wanted;
        self.forget_problem(cx);
        self.speech.update(cx, SpeechState::start);
    }

    /// Before the text or what it is in gets the key. An open menu closes first.
    fn stop_on_escape(window: &Window, cx: &mut Context<Self>) -> Subscription {
        let (dictation, its) = (cx.weak_entity(), window.window_handle());
        cx.intercept_keystrokes(move |event, window, cx| {
            let keystroke = &event.keystroke;
            let is_in_menu = event
                .context_stack
                .iter()
                .any(|context| context.contains("PopupMenu"));
            if keystroke.key != "escape"
                || keystroke.modifiers.modified()
                || window.window_handle() != its
                || is_in_menu
            {
                return;
            }
            let _ = dictation.update(cx, |this, cx| {
                let is_composing = this
                    .place
                    .as_ref()
                    .is_some_and(|place| place.text.is_composing(cx));
                if this.is_active(cx) && !is_composing {
                    this.stop(cx);
                    cx.stop_propagation();
                }
            });
        })
    }

    /// While it listens, what was heard stays and it goes on in the other
    /// language.
    pub fn turn_to(&mut self, wanted: Wanted, cx: &mut Context<Self>) {
        if self.is_active(cx) {
            self.turn_to = Some(wanted);
            self.stop(cx);
        }
    }

    /// Keeps what was said. The last words may still be on their way.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.speech.update(cx, SpeechState::stop);
    }

    /// Takes away what was said and leaves what was typed.
    pub fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Place {
            text, mut places, ..
        }) = self.place.take()
        {
            places.look(&text.text(cx), text.selection(cx));
            text.take_back(places.take_back(), window, cx);
        }
        self.speech.update(cx, SpeechState::cancel);
        cx.notify();
    }

    /// Ends at once with the words that are there: the text is someone else's to
    /// write in.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.place = None;
        if self.is_active(cx) {
            self.speech.update(cx, SpeechState::cancel);
        }
    }

    pub fn forget_problem(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        self.passing = None;
        cx.notify();
    }

    /// Somebody else changed the text into this. Each edit is the place in the old text
    /// and in the new one.
    pub fn others_wrote(&mut self, edits: &[(Range<usize>, Range<usize>)], text: &str) {
        if let Some(place) = &mut self.place {
            place.places.follow(edits, text);
        }
    }

    /// The person may have typed or moved the caret, and what was heard may be more.
    pub fn follow(&mut self, is_last: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Place { text, places, .. }) = &mut self.place else {
            return;
        };
        if is_last {
            text.end_composing(window, cx);
        }
        if places.look(&text.text(cx), text.selection(cx)) {
            self.listener.part();
        }
        places.set_terse(text.is_terse(cx));
        if text.is_composing(cx) && !is_last {
            return;
        }
        let Some(edit) = places.write(&self.speech.read(cx).transcript()) else {
            return;
        };
        if text.write(edit, window, cx) {
            places.settle(&text.text(cx), text.selection(cx));
        } else {
            self.leave(cx);
        }
    }

    fn heard(
        &mut self,
        _: &Entity<SpeechState>,
        event: &SpeechEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SpeechEvent::Started => {}
            SpeechEvent::Partial(_) => self.follow(false, window, cx),
            SpeechEvent::Final(_) => {
                self.follow(true, window, cx);
                let place = self.place.take();
                match self.turn_to.take().zip(place) {
                    Some((wanted, place)) => self.start(place.text, wanted, window, cx),
                    None => cx.emit(Ended { is_whole: true }),
                }
            }
            SpeechEvent::Cancelled => {
                self.place = None;
                cx.emit(Ended { is_whole: false });
            }
            SpeechEvent::Error(error) => {
                self.place = None;
                self.problem = Some(Problem::new(error));
                let is_downloading = matches!(error, SpeechError::Recognizer(detail)
                    if matches!(detail.downcast_ref(), Some(Failure::Downloading)));
                if is_downloading {
                    self.passing = Some(cx.spawn(async |this, cx| {
                        cx.background_executor().timer(DOWNLOADING_SHOWN).await;
                        _ = this.update(cx, Self::forget_problem);
                    }));
                }
                cx.emit(Ended { is_whole: false });
            }
        }
        cx.notify();
    }
}

/// Where a Mac turns its dictation on and adds a language to it.
pub const SYSTEM_DICTATION: &str =
    "x-apple.systempreferences:com.apple.Keyboard-Settings.extension";

const SYSTEM_PRIVACY: &str = if cfg!(target_os = "windows") {
    "ms-settings:privacy-microphone"
} else {
    "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension"
};

#[derive(Clone)]
pub struct Problem {
    pub text: SharedString,
    /// The page of the system's settings where it is put right.
    pub settings: Option<&'static str>,
}

impl Problem {
    fn new(error: &SpeechError) -> Self {
        let failed = |detail: String| {
            let mut args = FluentArgs::new();
            args.set("detail", detail);
            (tr_args("dictation-failed", &args), None)
        };
        let denied = (tr("dictation-denied"), Some(SYSTEM_PRIVACY));
        let (text, settings) = match error {
            SpeechError::PermissionDenied => denied,
            SpeechError::NoInputDevice => (tr("dictation-no-microphone"), None),
            SpeechError::Unsupported => (tr("dictation-unavailable"), Some(SYSTEM_DICTATION)),
            SpeechError::Input(detail) => failed(detail.to_string()),
            SpeechError::Recognizer(detail) => match detail.downcast_ref() {
                Some(Failure::Downloading) => (tr("dictation-downloading"), None),
                Some(Failure::NoLanguage) => (tr("dictation-no-language"), None),
                Some(Failure::NoDownload) => (tr("dictation-no-download"), None),
                Some(Failure::Damaged) => (tr("dictation-damaged"), None),
                Some(Failure::Unavailable) => (tr("dictation-unavailable"), Some(SYSTEM_DICTATION)),
                Some(Failure::Denied) => denied,
                Some(Failure::Off) => (tr("dictation-off"), Some(SYSTEM_DICTATION)),
                Some(Failure::Other(_)) | None => failed(detail.to_string()),
            },
        };
        Self { text, settings }
    }
}

/// The language it listens for, with the others that it could listen for. In the bar it is as
/// wide as any other button there.
/// The language it listens for, with the short name of it.
fn language(preferences: &Preferences) -> Option<(String, SharedString)> {
    let languages = &preferences.dictation;
    let current = languages.current().map(str::to_owned);
    let current = current.or_else(|| preferences.dictation_engine.of_system())?;
    let short = languages.short(&current).into();
    Some((current, short))
}

/// As wide as what is in it, unless it has a `width`.
pub(crate) fn language_button(
    width: Option<Pixels>,
    preferences: &Preferences,
    on_language: OnLanguage,
    p: Palette,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    let engine = preferences.dictation_engine;
    let languages = preferences.dictation.clone();
    let (current, short) = language(preferences)?;
    let mut args = FluentArgs::new();
    args.set("language", short.as_ref());
    let label = tr_args("dictation-language", &args);
    let button = button("dictation-language", p, cx)
        .menu_trigger()
        .h(metrics::control_small(cx))
        .px(metrics::S4)
        .when_some(width, |button, width| button.w(width).px(Pixels::ZERO))
        .child(
            div()
                .flex()
                .items_center()
                .gap(metrics::S4)
                .text_size(metrics::text_small(cx))
                .child(short)
                .child(icon(regular::CHEVRON_DOWN, metrics::SMALL_ICON, p.muted)),
        )
        .accessibility_label(label.clone())
        .tooltip(label)
        .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, window, cx| {
            let known = cx.global::<Assistants>().dictation_languages(engine);
            let [own, others] = engine.choices(known, &languages);
            let item = {
                let (current, on_language) = (current.clone(), on_language.clone());
                move |language: &Language| {
                    let (tag, on_language) = (language.tag.clone(), on_language.clone());
                    PopupMenuItem::new(language.name.clone())
                        .checked(tag == current)
                        .on_click(move |_, window, cx| on_language(tag.clone(), window, cx))
                }
            };
            let menu = own.iter().fold(menu, |menu, one| menu.item(item(one)));
            if others.is_empty() {
                return menu;
            }
            menu.separator().submenu(
                tr("dictation-add-language"),
                window,
                cx,
                move |menu, _, _| {
                    let menu = menu.scrollable(true);
                    others.iter().fold(menu, |menu, one| menu.item(item(one)))
                },
            )
        });
    Some(button)
}

pub(crate) fn problem(problem: Problem, p: Palette, cx: &App) -> impl IntoElement + use<> {
    let open = problem.settings.map(|settings| {
        div().flex().justify_end().child(
            button("dictation-settings", p, cx)
                .label_text(tr("dictation-settings"), cx)
                .h(metrics::control_small(cx))
                .on_click(move |_, _, cx| cx.open_url(settings)),
        )
    });
    let red = CommandFamily::Red.color(p);
    div()
        .flex()
        .flex_col()
        .gap(metrics::S4)
        .child(
            div()
                .flex()
                .gap(metrics::S8)
                .items_start()
                .text_color(red)
                .child(icon(regular::DISMISS_CIRCLE, metrics::ICON, red))
                .child(div().min_w(Pixels::ZERO).child(problem.text)),
        )
        .children(open)
}

/// Of the [bar] without its bump, unless it tells of a problem.
pub fn bar_height(cx: &App) -> Pixels {
    metrics::control_small(cx) + 2. * (metrics::S2 + metrics::SEPARATOR)
}

/// What is done from the [bar].
pub struct On {
    /// Nothing while there is no place for the words.
    pub start: Option<Act>,
    pub hide: Act,
    pub language: OnLanguage,
}

/// Floats over what takes the words, where it `stand`s, and goes into that as the last thing. It
/// is one button until someone speaks.
pub fn bar(
    stand: &Stand,
    dictation: &Entity<Dictation>,
    preferences: &Preferences,
    act: On,
    p: Palette,
    cx: &App,
) -> impl IntoElement + use<> {
    let state = dictation.read(cx);
    let status = state.speech.read(cx).status();
    let iconed = |id: &'static str, glyph, label: &'static str, is_enabled: bool| {
        let icon = icon(glyph, metrics::ICON, p.ink);
        button(id, p, cx)
            .h(metrics::control_small(cx))
            .w(metrics::DICTATION_BUTTON_WIDTH)
            .p(Pixels::ZERO)
            .disabled(!is_enabled)
            .child(icon.when(!is_enabled, |icon| icon.opacity(0.4)))
            .accessibility_label(tr(label))
            .tooltip(tr(label))
    };
    let on = |act: fn(&mut Dictation, &mut Window, &mut Context<Dictation>)| {
        let dictation = dictation.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            dictation.update(cx, |dictation, cx| act(dictation, window, cx));
        }
    };
    let wave = status.is_active().then(|| {
        let wave = SpeechWaveform::new(&state.speech).with_size(metrics::DICTATION_WAVE_HEIGHT);
        wave.w(metrics::DICTATION_WAVE_WIDTH).into_any_element()
    });
    // The first and the last are of one width, so that the middle one is that of the bar.
    let is_long = language(preferences).is_some_and(|(_, short)| short.chars().count() > 3);
    let side = match is_long {
        true => metrics::DICTATION_LONG_LANGUAGE_WIDTH,
        false => metrics::DICTATION_BUTTON_WIDTH,
    };
    // Stop is where the one to start was: a click there starts and the next one stops.
    let main = if status.is_active() {
        iconed(
            "dictation-stop",
            regular::STOP,
            "dictation-stop",
            status.is_capturing(),
        )
        .on_click(on(|dictation, _, cx| dictation.stop(cx)))
    } else {
        let start = act.start;
        iconed(
            "dictation-start",
            regular::MIC,
            "dictation-start",
            start.is_some(),
        )
        .when_some(start, |button, start| {
            button.on_click(move |_, window, cx| start(window, cx))
        })
    };
    let delete = iconed(
        "dictation-delete",
        regular::DELETE,
        "dictation-delete-about",
        status.is_active(),
    )
    .w(side)
    .on_click(on(Dictation::cancel));
    let language = language_button(Some(side), preferences, act.language, p, cx);
    let row = div()
        .flex()
        .items_center()
        .gap(metrics::S4)
        .child(div().w(side).children(language))
        .child(main)
        .child(delete);
    let problem = state.problem.clone().map(|found| {
        div()
            .flex()
            .items_start()
            .gap(metrics::S8)
            .max_w(metrics::DICTATION_PROBLEM_WIDTH)
            .p(metrics::S4)
            .child(
                div()
                    .flex_1()
                    .min_w(Pixels::ZERO)
                    .child(problem(found, p, cx)),
            )
            .child(
                button("dictation-close", p, cx)
                    .size(metrics::control_mini())
                    .p(Pixels::ZERO)
                    .accessibility_label(tr("dictation-close"))
                    .tooltip(tr("dictation-close"))
                    .child(icon(regular::DISMISS, metrics::SMALL_ICON, p.ink))
                    .on_click(on(|dictation, _, cx| dictation.forget_problem(cx))),
            )
    });
    let bar = floating_surface(p)
        .id("dictation")
        .role(Role::Toolbar)
        .aria_label(tr("dictation-start"))
        .test_support()
        .occlude()
        .flex()
        .flex_col()
        .items_center()
        .gap(metrics::S4)
        .px(metrics::S4)
        .py(metrics::S2)
        .text_size(metrics::text(cx))
        .text_color(p.ink)
        .children(problem)
        .child(row);
    stand.hold(bar.into_any_element(), wave, act.hide, p)
}

/// Speech without a microphone or an engine.
#[cfg(any(test, feature = "test-support"))]
pub mod testing {
    use gpui_kit::component::speech::{AudioFormat, AudioInput, AudioSink};

    use super::*;

    /// Hears what the test says.
    #[derive(Clone, Default)]
    pub struct Ear(Rc<RefCell<Option<SpeechSink>>>);

    impl Ear {
        pub fn dictation(&self, window: &mut Window, cx: &mut App) -> Entity<Dictation> {
            let ear = self.clone();
            let speech = cx.new(|cx| SpeechState::new(cx).recognizer(ear.clone()).input(ear));
            Dictation::hearing(speech, Listener::default(), window, cx)
        }

        /// Everything so far, as it is understood by now.
        pub fn say(&self, words: &str, is_last: bool, cx: &mut App) {
            let sink = self.sink();
            if is_last {
                sink.phrase(words.to_owned(), cx);
                sink.finish(cx);
            } else {
                sink.hypothesis(words.to_owned(), cx);
            }
        }

        pub(super) fn sink(&self) -> SpeechSink {
            self.0.borrow().clone().expect("someone listens")
        }
    }

    struct Listening;

    impl RecognitionSession for Listening {
        fn push_audio(&mut self, _: &[i16], _: &mut App) {}
        fn finish(&mut self, _: &mut App) {}
    }

    impl SpeechRecognizer for Ear {
        fn start(
            &self,
            sink: SpeechSink,
            _: &mut App,
        ) -> Result<Box<dyn RecognitionSession>, SpeechError> {
            *self.0.borrow_mut() = Some(sink);
            Ok(Box::new(Listening))
        }
    }

    impl AudioInput for Ear {
        fn start(
            &self,
            _: AudioFormat,
            sink: AudioSink,
            cx: &mut App,
        ) -> Result<Subscription, SpeechError> {
            // Louder and softer, as a voice is.
            for loud in [
                0, 900, 4000, 9000, 2500, 12000, 6000, 1500, 7000, 3000, 500, 0,
            ] {
                sink.push([loud, -loud].repeat(800), cx);
            }
            Ok(Subscription::new(|| {}))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui_kit::{
        Context, Entity, Render, TestAppContext, Window, WindowOptions, component::input::Textarea,
        div, prelude::*, test::TestWindowExt as _,
    };

    use super::{DOWNLOADING_SHOWN, Engine, Failure, SpeechError, Wanted, testing::Ear};
    use crate::agent::{Talk, TalkEvent};

    struct Panel(Entity<Talk>);

    impl Render for Panel {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(Textarea::new(&self.0.read(cx).composer))
        }
    }

    #[gpui_kit::test]
    fn words_go_where_the_caret_is_and_typing_goes_on(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(crate::settings::Interface::default());
        });
        let ear = Ear::default();
        let hears = ear.clone();
        let opened = cx.update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                let dictation = hears.dictation(window, cx);
                let talk = cx.new(|cx| Talk::hearing(dictation, window, cx));
                cx.new(|_| Panel(talk))
            })
        });
        let (window, panel) = cx.foreground_executor().block_test(opened).unwrap();
        let talk = cx.read(|cx| panel.read(cx).0.clone());
        let sent = Rc::new(RefCell::new(0));
        let count = sent.clone();
        cx.update(|cx| {
            cx.subscribe(&talk, move |_, event, _| {
                *count.borrow_mut() += usize::from(matches!(event, TalkEvent::Send));
            })
            .detach();
        });
        let act = |cx: &mut TestAppContext,
                   act: &dyn Fn(&mut Talk, &mut Window, &mut Context<Talk>)| {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                talk.update(cx, |talk, cx| act(talk, window, cx));
                window.render_frame(cx);
            })
            .unwrap();
            cx.run_until_parked();
        };
        let say = |cx: &mut TestAppContext, words: &str, is_last: bool| {
            cx.update(|cx| ear.say(words, is_last, cx));
            cx.run_until_parked();
        };
        let holds =
            |cx: &TestAppContext| cx.read(|cx| talk.read(cx).composer.read(cx).value().to_string());

        let start = |cx: &mut TestAppContext| {
            act(cx, &|talk, window, cx| {
                let composer = Rc::new(talk.composer.clone());
                talk.dictation.update(cx, |dictation, cx| {
                    dictation.start(composer, Wanted::default(), window, cx)
                })
            });
        };

        // The words change as they are understood, and typing goes on behind.
        start(cx);
        say(cx, "Make it", false);
        say(cx, "Make this shorter.", true);
        assert_eq!(holds(cx), "Make this shorter.");
        cx.simulate_input(window, " Now");
        assert_eq!(holds(cx), "Make this shorter. Now");

        // Delete takes back only what was said since.
        start(cx);
        say(cx, "nonsense", false);
        assert_eq!(holds(cx), "Make this shorter. Now nonsense");
        act(cx, &|talk, window, cx| {
            talk.dictation
                .update(cx, |dictation, cx| dictation.cancel(window, cx))
        });
        assert_eq!(holds(cx), "Make this shorter. Now");

        // Typing goes on meanwhile, and Delete leaves what was typed.
        start(cx);
        say(cx, "and", false);
        cx.simulate_input(window, "!");
        say(cx, "and.\n", false);
        say(cx, "and.\nThen", false);
        assert_eq!(holds(cx), "Make this shorter. Now and! Then");
        act(cx, &|talk, window, cx| {
            talk.dictation
                .update(cx, |dictation, cx| dictation.cancel(window, cx))
        });
        assert_eq!(holds(cx), "Make this shorter. Now!");

        // Escape stops it and keeps what was said, also the last words.
        start(cx);
        say(cx, "Fast", false);
        cx.simulate_keystrokes(window, "escape");
        cx.read(|cx| {
            let speech = &talk.read(cx).dictation.read(cx).speech;
            assert!(!speech.read(cx).status().is_capturing());
        });
        say(cx, "Faster", true);
        assert_eq!(holds(cx), "Make this shorter. Now! Faster");
        act(cx, &|talk, window, cx| {
            talk.composer.update(cx, |input, cx| {
                input.set_value("Make this shorter. Now!", window, cx);
                input.set_selected_range(23..23, cx);
            });
        });

        // Sending waits for the last words.
        start(cx);
        say(cx, "in", false);
        act(cx, &|talk, window, cx| {
            assert!(talk.send(None, window, cx).is_none());
        });
        assert_eq!(*sent.borrow(), 0);
        say(cx, "in English", true);
        assert_eq!(*sent.borrow(), 1);
        assert_eq!(holds(cx), "Make this shorter. Now! in English");

        // Another language goes on after what was heard in the first.
        start(cx);
        say(cx, "please", false);
        act(cx, &|talk, _, cx| {
            let language = Some("es-ES".into());
            let engine = Engine::Apple;
            let wanted = Wanted { engine, language };
            talk.dictation
                .update(cx, |dictation, cx| dictation.turn_to(wanted, cx));
        });
        say(cx, "please", true);
        cx.read(|cx| {
            let dictation = talk.read(cx).dictation.read(cx);
            assert_eq!(
                dictation.listener.wanted.borrow().language.as_deref(),
                Some("es-ES")
            );
        });
        say(cx, "gracias", true);
        assert_eq!(
            holds(cx),
            "Make this shorter. Now! in English please gracias"
        );

        // That a language is on its way is not said for longer than that takes.
        start(cx);
        let sink = ear.sink();
        cx.update(|cx| sink.error(SpeechError::recognizer(Failure::Downloading), cx));
        cx.run_until_parked();
        let is_told =
            |cx: &TestAppContext| cx.read(|cx| talk.read(cx).dictation.read(cx).problem.is_some());
        assert!(is_told(cx));
        cx.executor().advance_clock(DOWNLOADING_SHOWN);
        cx.run_until_parked();
        assert!(!is_told(cx));
    }
}
