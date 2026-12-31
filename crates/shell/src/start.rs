//! The home page: what one can make, open, and had open before.

use std::{fs::Metadata, path::Path, time::SystemTime};

use chrono::{DateTime, Datelike, Local};
use fluent_bundle::FluentArgs;
use gpui_kit::{
    component::{
        button::{Button, ButtonCustomVariant, ButtonVariants as _},
        scroll::ScrollableElement,
    },
    prelude::*,
    *,
};

use crate::{
    explorer::FileFilter,
    icons::COLOR_FOLDER,
    l10n::{short_date, tr, tr_args},
    metrics,
    palette::Palette,
    recents::Recent,
    widgets::{CommandIcon, button, image, path_hint, path_label, picture, short_path},
    workspace::Workspace,
};

/// What a home page has of its own.
pub struct Home<'a> {
    pub title: SharedString,
    /// The SVG of the app's icon.
    pub logo: &'static [u8],
    /// The buttons at the top.
    pub rows: Vec<Vec<Button>>,
    /// The lines above what one had open before.
    pub actions: Vec<Button>,
    /// The sign of a file.
    pub sign: fn(&Path, Palette) -> CommandIcon,
    /// Where a file is, with a sign of who has it, if that is not its folder.
    pub place: &'a dyn Fn(&Path) -> Option<Place>,
}

pub struct Place {
    pub sign: Option<&'static str>,
    pub name: String,
}

/// The page around the buttons is grey, so grey would make them disappear in it.
fn blue_under_pointer(p: Palette, cx: &App) -> ButtonCustomVariant {
    ButtonCustomVariant::new(cx)
        .foreground(p.ink)
        .hover(p.paper.blend(p.selection.opacity(0.4)))
        .active(p.paper.blend(p.selection.opacity(0.8)))
}

/// A card that is a button. It has an outline under the pointer.
fn card_button(control: Button, p: Palette, cx: &App) -> Button {
    control
        .custom(blue_under_pointer(p, cx).color(p.accent_ink.opacity(0.6)))
        .outline()
        .border_color(p.paper)
        .flex_1()
        .min_w(metrics::START_TILE_MIN_WIDTH)
        .rounded(metrics::RADIUS_CARD)
        .bg(p.paper)
}

/// A button that says all there is to say, so it has no hint when one points at it.
fn control(action: Box<dyn Action>, label: &SharedString, p: Palette, cx: &App) -> Button {
    button(SharedString::from(action.name()), p, cx)
        .custom(blue_under_pointer(p, cx))
        .accessibility_label(label.clone())
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}

fn tile_name(label: SharedString) -> Div {
    div()
        .max_w_full()
        .min_w(Pixels::ZERO)
        .truncate()
        .child(label)
}

/// A large button, for what most people come for.
pub fn tile(
    action: Box<dyn Action>,
    sign: CommandIcon,
    label: SharedString,
    p: Palette,
    cx: &App,
) -> Button {
    card_button(control(action, &label, p, cx), p, cx)
        .h(metrics::START_TILE_HEIGHT)
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(metrics::S12)
                .text_size(metrics::text(cx))
                .child(picture(sign, metrics::START_TILE_ICON, cx))
                .child(tile_name(label)),
        )
}

/// A large button for what makes several things, with a line for each.
pub fn sum_tile(
    action: Box<dyn Action>,
    parts: impl IntoIterator<Item = (CommandIcon, SharedString)>,
    label: SharedString,
    p: Palette,
    cx: &App,
) -> Button {
    let line = |(sign, name)| {
        div()
            .max_w_full()
            .flex()
            .items_center()
            .gap(metrics::S8)
            .child(picture(sign, metrics::START_PART_ICON, cx))
            .child(tile_name(name))
    };
    card_button(control(action, &label, p, cx), p, cx)
        .h(metrics::START_TILE_HEIGHT)
        .child(
            div()
                .max_w_full()
                .flex()
                .flex_col()
                .gap(metrics::S8)
                .text_size(metrics::text(cx))
                .children(parts.into_iter().map(line)),
        )
}

/// One of a lower row.
pub fn low_tile(
    action: Box<dyn Action>,
    sign: CommandIcon,
    label: SharedString,
    p: Palette,
    cx: &App,
) -> Button {
    card_button(control(action, &label, p, cx), p, cx)
        .h(metrics::START_LOW_TILE_HEIGHT)
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .gap(metrics::S12)
                .text_size(metrics::text(cx))
                .child(picture(sign, metrics::START_FILE_ICON, cx))
                .child(tile_name(label)),
        )
}

/// A line of the list, whose sign and name are under those of the files.
pub fn action(
    action: Box<dyn Action>,
    sign: CommandIcon,
    label: SharedString,
    p: Palette,
    cx: &App,
) -> Button {
    control(action, &label, p, cx)
        .w_full()
        .h(metrics::row(cx) + metrics::S4)
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(metrics::S12)
                .text_size(metrics::text(cx))
                .child(
                    div()
                        .w(metrics::START_FILE_ICON)
                        .flex()
                        .justify_center()
                        .child(picture(sign, metrics::ICON, cx)),
                )
                .child(tile_name(label)),
        )
}

/// When a file was changed: `Today, 18:27`.
pub fn changed_text(changed: SystemTime) -> SharedString {
    let changed = DateTime::<Local>::from(changed);
    let days = (Local::now().date_naive() - changed.date_naive()).num_days();
    let mut args = FluentArgs::new();
    args.set("time", changed.format("%H:%M").to_string());
    match days {
        0 => tr_args("today-at", &args),
        1 => tr_args("yesterday-at", &args),
        _ => short_date(changed.day(), changed.month(), changed.year().to_string()),
    }
}

fn heading(title: &str, cx: &App) -> Div {
    div()
        .px(metrics::S4)
        .text_size(metrics::text(cx))
        .font_weight(FontWeight::SEMIBOLD)
        .child(tr(title))
}

fn card(p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .p(metrics::S4)
        .rounded(metrics::RADIUS_CARD)
        .bg(p.paper)
}

fn recent_row<W: Workspace, F: FileFilter>(
    index: usize,
    path: &Path,
    file: &Metadata,
    (sign, place): (fn(&Path, Palette) -> CommandIcon, Option<Place>),
    p: Palette,
    cx: &Context<W>,
) -> Button {
    let quiet = || div().text_size(metrics::text_small(cx)).text_color(p.muted);
    let (sign, changed) = if file.is_dir() {
        let folder = CommandIcon {
            glyph: COLOR_FOLDER,
            ink: p.ink,
        };
        (folder, None)
    } else {
        (sign(path, p), file.modified().ok())
    };
    let name = F::recent_name(path);
    let opened = path.to_owned();
    let is_elsewhere = place.is_some();
    let place = place.unwrap_or_else(|| Place {
        sign: None,
        name: short_path(path.parent().unwrap_or(path)),
    });
    button(("start-recent", index), p, cx)
        .custom(blue_under_pointer(p, cx))
        .w_full()
        .h(metrics::row_double(cx))
        .accessibility_label(name.clone())
        .on_click(cx.listener(move |workspace, _, window, cx| {
            workspace.open_path(opened.clone(), window, cx)
        }))
        .child(
            div()
                .id(("start-recent-path", index))
                .size_full()
                .flex()
                .items_center()
                .gap(metrics::S12)
                .when(!is_elsewhere, |row| path_hint(row, path))
                .child(picture(sign, metrics::START_FILE_ICON, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w(Pixels::ZERO)
                        .flex()
                        .flex_col()
                        .text_size(metrics::text(cx))
                        .child(
                            div()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis_middle()
                                .child(name),
                        )
                        .child(
                            quiet()
                                .flex()
                                .items_center()
                                .gap(metrics::S4)
                                .children(place.sign.map(|glyph| {
                                    let sign = CommandIcon { glyph, ink: p.ink };
                                    picture(sign, metrics::SMALL_ICON, cx)
                                }))
                                .child(path_label(&place.name, relative(0.8).into()).flex_1()),
                        ),
                )
                .children(
                    changed.map(|changed| quiet().flex_shrink_0().child(changed_text(changed))),
                ),
        )
}

pub fn start_screen<W: Workspace, F: FileFilter + 'static>(
    home: Home<'_>,
    recent: &Recent<F>,
    p: Palette,
    cx: &Context<W>,
) -> impl IntoElement + use<W, F> {
    let recent: Vec<_> = recent
        .paths()
        .iter()
        .filter_map(|path| Some((path, path.metadata().ok()?)))
        .enumerate()
        .map(|(index, (path, file))| {
            recent_row::<W, F>(index, path, &file, (home.sign, (home.place)(path)), p, cx)
        })
        .collect();
    let has_actions = !home.actions.is_empty();
    let nothing = (recent.is_empty() && !has_actions).then(|| {
        div()
            .p(metrics::S12)
            .text_color(p.muted)
            .child(tr("no-recent"))
    });
    // Four that do not fit become two and two, never three and one.
    let row = |buttons: Vec<Button>| {
        let mut buttons = buttons.into_iter().peekable();
        let mut pairs = Vec::new();
        while buttons.peek().is_some() {
            pairs.push(buttons.by_ref().take(2).collect::<Vec<_>>());
        }
        div()
            .flex()
            .flex_wrap()
            .gap(metrics::S12)
            .children(pairs.into_iter().map(|pair| {
                let between = metrics::S12 * (pair.len() - 1);
                div()
                    .flex()
                    .gap(metrics::S12)
                    .flex_grow(pair.len() as f32)
                    .flex_basis(between)
                    .min_w(metrics::START_TILE_MIN_WIDTH * pair.len() + between)
                    .children(pair)
            }))
    };
    div()
        .id("start-scroll")
        .size_full()
        .overflow_y_scrollbar()
        .bg(p.surround)
        .text_size(metrics::text(cx))
        .px(metrics::S32)
        .py(metrics::START_LOGO)
        .child(
            div()
                .mx_auto()
                .w_full()
                .max_w(metrics::START_MAX_WIDTH)
                .flex()
                .flex_col()
                .gap(metrics::S32)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics::S12)
                        .child(image("logo", home.logo, metrics::START_LOGO, cx))
                        .child(
                            div()
                                .text_size(metrics::text_title(cx) + metrics::S4)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(home.title),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(metrics::S12)
                        .children(home.rows.into_iter().map(row)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(metrics::S8)
                        .child(heading(
                            if has_actions {
                                "home-open"
                            } else {
                                "home-recent"
                            },
                            cx,
                        ))
                        .child(
                            card(p)
                                .children(home.actions)
                                .when(has_actions && !recent.is_empty(), |card| {
                                    card.child(
                                        div()
                                            .m(metrics::S4)
                                            .pt(metrics::S8)
                                            .px(metrics::S4)
                                            .border_t(metrics::SEPARATOR)
                                            .border_color(p.border)
                                            .text_size(metrics::text_small(cx))
                                            .text_color(p.muted)
                                            .child(tr("home-recent")),
                                    )
                                })
                                .children(nothing)
                                .children(recent),
                        ),
                ),
        )
}
