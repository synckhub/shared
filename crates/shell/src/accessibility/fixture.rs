//! Native accessibility checks run in debug builds with an isolated profile.
use std::{io, path::PathBuf, time::Duration};

use gpui_kit::{component::input::InputState, prelude::*, *};

use crate::{
    l10n::tr,
    metrics,
    palette::Palette,
    widgets::{ButtonLabel as _, button, input},
};

pub fn profile() -> io::Result<Option<PathBuf>> {
    let Some(path) = std::env::var_os("SHELL_AX_PROFILE") else {
        return Ok(None);
    };
    let path = PathBuf::from(path).canonicalize()?;
    let temporary = std::env::temp_dir().canonicalize()?;
    if path.parent() != Some(&temporary)
        || !path.is_dir()
        || !path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .starts_with("shell-ax-")
    {
        return Err(io::Error::other(
            "SHELL_AX_PROFILE must be a shell-ax-* directory directly in the system temporary directory",
        ));
    }
    Ok(Some(path))
}

pub fn dump_tree(window: AnyWindowHandle, profile: PathBuf, cx: &mut App) {
    cx.spawn(async move |cx| {
        let path = profile.join("accesskit.json");
        let mut previous = None;
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            let Ok(tree) = window.update(cx, |_, window, _| window.debug_a11y_tree_json()) else {
                break;
            };
            if let Some(tree) = tree
                && previous.as_ref() != Some(&tree)
            {
                if std::fs::write(&path, &tree).is_err() {
                    break;
                }
                previous = Some(tree);
            }
        }
    })
    .detach();
}

pub fn open(cx: &mut App, profile: PathBuf) {
    cx.set_activation_policy(ActivationPolicy::Accessory);
    gpui_kit::init(cx);
    cx.set_global(crate::settings::Interface::default());
    let opened = gpui_kit::open_window(
        WindowOptions {
            focus: false,
            show: true,
            titlebar: Some(TitlebarOptions {
                title: Some(tr("ax-fixture-title")),
                ..Default::default()
            }),
            ..Default::default()
        },
        cx,
        |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx));
            cx.new(|_| Smoke {
                input,
                pressed: false,
            })
        },
    );
    cx.spawn(async move |cx| {
        let (window, _) = opened.await.expect("open accessibility fixture");
        cx.update(|cx| dump_tree(window, profile, cx));
    })
    .detach();
}

struct Smoke {
    input: Entity<InputState>,
    pressed: bool,
}

impl Render for Smoke {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::component::Disableable as _;
        let p = Palette::interface(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(metrics::S8)
            .p(metrics::S24)
            .child(
                div()
                    .id("ax-heading")
                    .role(Role::Heading)
                    .aria_label(tr("ax-fixture-title"))
                    .aria_level(2)
                    .child(tr("ax-fixture-title")),
            )
            .child(
                button("ax-press", p, cx)
                    .accessibility_id("ax-press")
                    .label_text(tr("ax-fixture-press"), cx)
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.pressed = true;
                        cx.notify();
                    })),
            )
            .child(
                button("ax-disabled", p, cx)
                    .accessibility_id("ax-disabled")
                    .label_text(tr("ax-fixture-disabled"), cx)
                    .disabled(true),
            )
            .child(
                div()
                    .id("ax-tab-list")
                    .role(Role::TabList)
                    .aria_label(tr("document-tabs"))
                    .child(
                        div()
                            .id("ax-tab")
                            .role(Role::Tab)
                            .aria_label(tr("ax-fixture-tab"))
                            .aria_selected(true)
                            .child(tr("ax-fixture-tab")),
                    ),
            )
            .child(
                input(&self.input, cx)
                    .id("ax-input")
                    .accessibility_id("ax-input")
                    .aria_label(tr("ax-fixture-input")),
            )
            .child(
                div()
                    .id("ax-table")
                    .role(Role::Table)
                    .aria_label(tr("ax-fixture-table"))
                    .aria_row_count(2)
                    .aria_column_count(2)
                    .children((0..2).map(|row| {
                        div()
                            .id(row)
                            .role(Role::Row)
                            .aria_row_index(row)
                            .flex()
                            .gap(metrics::S8)
                            .children((0..2).map(move |col| {
                                let value = (row * 2 + col + 1).to_string();
                                div()
                                    .id(col)
                                    .role(Role::Cell)
                                    .aria_column_index(col)
                                    .aria_label(value.clone())
                                    .child(value)
                            }))
                    })),
            )
            .when(self.pressed, |view| {
                view.child(
                    div()
                        .id("ax-pressed")
                        .role(Role::Status)
                        .aria_label(tr("ax-fixture-pressed"))
                        .child(tr("ax-fixture-pressed")),
                )
            })
    }
}
