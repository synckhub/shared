//! Updates of an installed release. The platform's updater looks for a newer
//! one, downloads it silently and checks its signature. It installs when the
//! app quits, or at once when the user restarts to update.
use std::time::Duration;

use fluent_bundle::FluentArgs;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Global, SharedString, Window,
    component::{Disableable as _, button::Button},
    prelude::*,
    *,
};

use crate::{
    l10n::{tr, tr_args},
    metrics,
    palette::Palette,
    picker::{OverlayFrame, overlay},
    widgets::{ButtonLabel as _, button, primary_button},
};

#[cfg(any(target_os = "windows", test))]
mod appcast;
#[cfg(target_os = "macos")]
#[path = "updates/macos.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "updates/windows.rs"]
mod platform;

/// The release that is running. On a Mac the bundle's `Info.plist` holds the
/// feed and the key, as Sparkle expects.
pub struct Release {
    pub name: &'static str,
    /// What it is called in the versions that Common asks for, and on the website.
    pub app: &'static str,
    pub version: &'static str,
    /// The release's Ed25519 key. A build without one does not update itself.
    pub key: Option<&'static str>,
    /// Where the newest Windows release is announced.
    pub feed: &'static str,
}

/// `Checking`, `Current`, `Failed` and an asked-for download answer the user.
/// Checks in the background say nothing until an update is ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Checking,
    Current,
    Failed,
    Downloading { asked: bool },
    Ready,
}

impl Status {
    /// The answer to show, if this state is one.
    pub fn message(self) -> Option<SharedString> {
        match self {
            Self::Checking => Some(tr("update-checking")),
            Self::Current => Some(tr("update-current")),
            Self::Failed => Some(tr("update-failed")),
            Self::Downloading { asked: true } => Some(tr("update-downloading")),
            Self::Idle | Self::Downloading { asked: false } | Self::Ready => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Downloading,
    Ready,
    NotFound,
    Failed,
}

fn after(current: Status, event: Event) -> Status {
    let asked = matches!(
        current,
        Status::Checking | Status::Downloading { asked: true }
    );
    match event {
        Event::Downloading => Status::Downloading { asked },
        Event::Ready => Status::Ready,
        Event::NotFound if asked => Status::Current,
        Event::Failed if asked => Status::Failed,
        Event::NotFound | Event::Failed => Status::Idle,
    }
}

struct Current {
    status: Entity<Status>,
    wanted: Entity<Wanted>,
    focus: FocusHandle,
    app: &'static str,
}
impl Global for Current {}

/// The versions that Common asks every copy to have. None that this copy
/// already has.
#[derive(Default, PartialEq)]
struct Wanted {
    /// Without it the app stops until it is updated.
    required: Option<String>,
    is_recommended: bool,
    /// Somebody wants to be asked later.
    is_later: bool,
}

const POLICY: &str = "https://common.synckhub.com/v1/client-policy";
const HOUR: Duration = Duration::from_secs(60 * 60);

/// The three numbers of a release's version.
fn numbers(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    let numbers = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(numbers)
}

fn wanted(policy: &serde_json::Value, app: &str, running: &str) -> Wanted {
    let newer = |field: &str| {
        let version = policy[format!("{app}_{field}_version")].as_str()?;
        (numbers(version)? > numbers(running)?).then(|| version.to_owned())
    };
    Wanted {
        required: newer("min_required"),
        is_recommended: newer("recommended").is_some(),
        is_later: false,
    }
}

/// Reads now and then which versions are asked for. Without an answer the last one stands.
fn follow(app: &'static str, running: &'static str, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            let policy = cx.background_executor().spawn(async {
                let policy = fetch::fetch(POLICY).ok()?;
                serde_json::from_slice::<serde_json::Value>(&policy).ok()
            });
            if let Some(policy) = policy.await {
                cx.update(|cx| {
                    let mut next = wanted(&policy, app, running);
                    let is_behind = next.required.is_some() || next.is_recommended;
                    cx.global::<Current>()
                        .wanted
                        .clone()
                        .update(cx, |wanted, cx| {
                            next.is_later = wanted.is_later;
                            if *wanted != next {
                                *wanted = next;
                                cx.notify();
                            }
                        });
                    let is_idle = status(cx).is_some_and(|status| {
                        matches!(
                            *status.read(cx),
                            Status::Idle | Status::Current | Status::Failed
                        )
                    });
                    if is_behind && is_idle {
                        platform::check(cx);
                    }
                });
            }
            cx.background_executor().timer(HOUR).await;
        }
    })
    .detach();
}

/// Somebody is asked for something: to update, or to restart into what is ready.
fn asks(cx: &App) -> bool {
    cx.try_global::<Current>().is_some_and(|current| {
        let wanted = current.wanted.read(cx);
        wanted.required.is_some() || wanted.is_recommended && !wanted.is_later && ready(cx)
    })
}

/// Gives the keyboard to the question when it appears.
pub fn watch<W: 'static>(window: &mut Window, cx: &mut Context<W>) {
    let Some(current) = cx.try_global::<Current>() else {
        return;
    };
    let (status, wanted) = (current.status.clone(), current.wanted.clone());
    fn changed<W: 'static>(window: &mut Window, cx: &mut Context<W>) {
        if asks(cx) {
            let focus = cx.global::<Current>().focus.clone();
            if !focus.contains_focused(window, cx) {
                focus.focus(window, cx);
            }
        }
        cx.notify();
    }
    cx.observe_in(&status, window, |_, _, window, cx| changed(window, cx))
        .detach();
    cx.observe_in(&wanted, window, |_, _, window, cx| changed(window, cx))
        .detach();
}

/// The question, over everything in the window. `update` looks for the update, or restarts
/// into the one that is ready.
pub(crate) fn question(update: Box<dyn Action>, p: Palette, cx: &App) -> Option<AnyElement> {
    if !asks(cx) {
        return None;
    }
    let current = cx.global::<Current>();
    let required = current.wanted.read(cx).required.clone();
    let status = *current.status.read(cx);
    let (title, about) = match &required {
        Some(version) => {
            let mut args = FluentArgs::new();
            args.set("version", version.as_str());
            (
                tr("update-required"),
                tr_args("update-required-about", &args),
            )
        }
        None => (tr("update-important"), tr("update-important-about")),
    };
    let label = match status {
        Status::Ready => tr("update-restart"),
        Status::Checking => tr("update-checking"),
        Status::Downloading { .. } => tr("update-downloading"),
        Status::Idle | Status::Current | Status::Failed => tr("check-for-updates"),
    };
    let is_busy = matches!(status, Status::Checking | Status::Downloading { .. });
    let first = primary_button("update-now", p, cx)
        .label_text(label, cx)
        .disabled(is_busy)
        .on_click(move |_, window, cx| window.dispatch_action(update.boxed_clone(), cx));
    let outlined = |button: Button| button.border(metrics::SEPARATOR).border_color(p.border);
    let second = if required.is_some() {
        let page = format!("https://synckhub.com/{}/", current.app);
        outlined(button("update-download", p, cx))
            .label_text(tr("update-download"), cx)
            .on_click(move |_, _, cx| cx.open_url(&page))
    } else {
        outlined(button("update-later", p, cx))
            .label_text(tr("update-later"), cx)
            .on_click(|_, _, cx| later(cx))
    };
    let content = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(metrics::DIALOG_GAP)
        .p(metrics::S16)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title.clone()))
        .child(div().text_center().text_color(p.muted).child(about))
        .child(div().flex().gap(metrics::S8).child(first).child(second));
    let frame = OverlayFrame {
        title,
        anchored: false,
        width: metrics::UPDATE_WIDTH,
        focus: &current.focus,
        content: content.into_any_element(),
    };
    Some(overlay(frame, p, |_, _, _| {}, |_, _, _| {}).into_any_element())
}

fn later(cx: &mut App) {
    fn set(is_later: bool, cx: &mut App) {
        cx.global::<Current>()
            .wanted
            .clone()
            .update(cx, |wanted, cx| {
                wanted.is_later = is_later;
                cx.notify();
            });
    }
    set(true, cx);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(HOUR).await;
        cx.update(|cx| set(false, cx));
    })
    .detach();
}

/// Looks for updates now and then, in a build that was released to update
/// itself.
pub fn start(release: Release, cx: &mut App) {
    let (app, version) = (release.app, release.version);
    if platform::start(release, cx) {
        let current = Current {
            status: cx.new(|_| Status::Idle),
            wanted: cx.new(|_| Wanted::default()),
            focus: cx.focus_handle(),
            app,
        };
        cx.set_global(current);
        follow(app, version, cx);
    }
}

/// None in a build that does not update itself.
pub fn status(cx: &App) -> Option<Entity<Status>> {
    cx.try_global::<Current>()
        .map(|current| current.status.clone())
}

/// Says in the `line` of a window's status bar how a check goes.
pub fn show<W: 'static>(
    status: &Entity<Status>,
    line: fn(&mut W) -> &mut Option<SharedString>,
    cx: &mut Context<W>,
) {
    let mut shown = None;
    cx.observe(status, move |window, status, cx| {
        let message = status.read(cx).message();
        let line = line(window);
        // Whatever else the status bar says stays.
        if message.is_some() || *line == shown {
            line.clone_from(&message);
        }
        shown = message;
        cx.notify();
    })
    .detach();
}

pub fn ready(cx: &App) -> bool {
    status(cx).is_some_and(|status| *status.read(cx) == Status::Ready)
}

/// The user asks for a check. One that is already running answers them.
pub fn check(cx: &mut App) {
    let Some(status) = status(cx) else { return };
    let next = match *status.read(cx) {
        Status::Idle | Status::Current | Status::Failed => Status::Checking,
        Status::Downloading { .. } => Status::Downloading { asked: true },
        Status::Checking | Status::Ready => return,
    };
    set(&status, next, cx);
    if next == Status::Checking {
        platform::check(cx);
    }
}

/// Install the update that is ready and open the app again. The user's work
/// is already saved: the app quits without another question.
pub fn install(cx: &mut App) {
    if ready(cx) {
        platform::install(cx);
    }
}

/// Another installer waits for the app to quit. Forget the update that is
/// ready, so that quitting does not start a second one.
#[cfg(target_os = "windows")]
pub fn discard(cx: &mut App) {
    if ready(cx) {
        platform::discard(cx);
        report(Event::Failed, cx);
    }
}

fn report(event: Event, cx: &mut App) {
    let name = match event {
        Event::Downloading => "found",
        Event::Ready => "ready",
        Event::NotFound => "none",
        Event::Failed => "failed",
    };
    crate::statistics::count(&["update", name]);
    if let Some(status) = status(cx) {
        let next = after(*status.read(cx), event);
        set(&status, next, cx);
    }
}

fn set(status: &Entity<Status>, next: Status, cx: &mut App) {
    status.update(cx, |status, cx| {
        if *status != next {
            *status = next;
            cx.notify();
        }
    });
}

#[cfg(test)]
mod tests {
    // The prelude of GPUI has another.
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn only_a_newer_version_is_wanted() {
        let policy = serde_json::json!({
            "pdf_min_required_version": "1.9.0",
            "pdf_recommended_version": "1.10.0",
            "folio_min_required_version": null,
            "folio_recommended_version": "soon",
        });
        let pdf = |running| wanted(&policy, "pdf", running);
        assert_eq!(pdf("1.8.5").required.as_deref(), Some("1.9.0"));
        assert!(pdf("1.9.0").required.is_none() && pdf("1.9.0").is_recommended);
        assert!(!pdf("1.10.0").is_recommended);
        assert!(wanted(&policy, "folio", "1.0.0") == Wanted::default());
        assert!(wanted(&policy, "none", "1.0.0") == Wanted::default());
    }

    #[test]
    fn only_a_check_the_user_asked_for_answers() {
        use Status::*;
        let asked = Downloading { asked: true };
        let background = Downloading { asked: false };
        assert_eq!(after(Checking, Event::Downloading), asked);
        assert_eq!(after(Checking, Event::NotFound), Current);
        assert_eq!(after(Checking, Event::Failed), Failed);
        assert_eq!(after(asked, Event::Failed), Failed);
        for quiet in [Idle, Current, Failed] {
            assert_eq!(after(quiet, Event::Downloading), background);
            assert_eq!(after(quiet, Event::NotFound), Idle);
            assert_eq!(after(quiet, Event::Failed), Idle);
        }
        for downloading in [asked, background] {
            assert_eq!(after(downloading, Event::Ready), Ready);
        }
        assert_eq!(after(background, Event::Failed), Idle);
        // An update that could not be installed is looked for again.
        assert_eq!(after(Ready, Event::Failed), Idle);
        for silent in [Idle, background, Ready] {
            assert_eq!(silent.message(), None);
        }
    }

    struct Shown;
    impl Render for Shown {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let update = Box::new(gpui_kit::NoAction);
            div()
                .size_full()
                .children(question(update, Palette::interface(cx), cx))
        }
    }

    #[gpui_kit::test]
    fn a_required_version_stays_and_a_recommended_one_waits(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(crate::settings::Interface::default());
            let current = Current {
                status: cx.new(|_| Status::Ready),
                wanted: cx.new(|_| Wanted::default()),
                focus: cx.focus_handle(),
                app: "folio",
            };
            cx.set_global(current);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            watch(window, cx);
            Shown
        });
        let want = |next: Wanted, cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|_, cx| {
                let wanted = cx.global::<Current>().wanted.clone();
                wanted.update(cx, |wanted, cx| {
                    *wanted = next;
                    cx.notify();
                });
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                let focus = cx.global::<Current>().focus.clone();
                (asks(cx), focus.contains_focused(window, cx))
            })
        };
        let recommended = || Wanted {
            is_recommended: true,
            ..Wanted::default()
        };
        assert_eq!(want(recommended(), cx), (true, true));
        cx.update(|_, cx| later(cx));
        cx.run_until_parked();
        assert!(!cx.update(|_, cx| asks(cx)));
        cx.executor().advance_clock(HOUR);
        cx.run_until_parked();
        assert!(cx.update(|_, cx| asks(cx)));
        let required = Wanted {
            required: Some("2.0.0".into()),
            is_later: true,
            ..Wanted::default()
        };
        assert_eq!(want(required, cx), (true, true));
    }
}
