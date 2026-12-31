//! What the search panels of the apps have in common.
use std::ops::Range;

use gpui_kit::{
    component::{Disableable, Selectable, button::Button, input::InputState},
    prelude::*,
    *,
};

use super::Found;
use crate::{
    explorer::tree_icon,
    icons::regular,
    l10n::{key, tr, tr_args},
    metrics,
    palette::Palette,
    scrollbar::{FocusRow, PanelList},
    widgets::{ButtonLabel as _, button, icon, input},
};

/// A way to search that is on or off.
pub fn option(id: &'static str, label: SharedString, is_on: bool, p: Palette, cx: &App) -> Button {
    button(id, p, cx)
        .label_text(label, cx)
        .selected(is_on)
        .toggled(is_on)
        .when(is_on, |button| button.bg(p.selection))
}

pub fn note(text: SharedString, p: Palette, cx: &App) -> Div {
    div()
        .px(metrics::PANEL_PAD - metrics::S4)
        .py(metrics::S8)
        .text_size(metrics::text_small(cx))
        .text_color(p.muted)
        .child(text)
}

/// What to look for, where, and how.
pub fn controls(
    words: &Entity<InputState>,
    places: Div,
    options: impl IntoIterator<Item = Button>,
    cx: &App,
) -> Div {
    div()
        .flex_shrink_0()
        .px(metrics::CONTROL_PAD)
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .h(metrics::BAR)
                .items_center()
                .child(input(words, cx).id("search-input").cleanable(true)),
        )
        .child(places)
        .child(
            div()
                .py(metrics::S4)
                .flex()
                .flex_wrap()
                .gap_x(metrics::S4)
                .children(options),
        )
}

/// How far one is in what is in front, and the steps to the places around it.
pub fn progress<W: 'static>(
    found: Found,
    step: fn(&mut W, bool, &mut Window, &mut Context<W>),
    p: Palette,
    cx: &Context<W>,
) -> Div {
    let is_none = found.total == 0 && !found.searching;
    let count = if found.total > 0 {
        let mut args = fluent_bundle::FluentArgs::new();
        args.set("current", found.current);
        args.set("total", found.total);
        tr_args("find-count", &args)
    } else if found.searching {
        tr("search-running")
    } else {
        tr("search-none")
    };
    let control = |id, glyph, forward| {
        button(id, p, cx)
            .size(metrics::control_small(cx))
            .p(Pixels::ZERO)
            .tooltip(tr(id))
            .accessibility_label(tr(id))
            .disabled(is_none)
            .child(icon(glyph, metrics::SMALL_ICON, p.ink))
            .on_click(cx.listener(move |workspace, _, window, cx| {
                step(workspace, forward, window, cx);
            }))
    };
    div()
        .flex()
        .h(metrics::BAR)
        .items_center()
        .gap(metrics::S4)
        .child(
            div()
                .flex_1()
                .min_w(Pixels::ZERO)
                .px(metrics::S4)
                .text_size(metrics::text_small(cx))
                .text_color(p.muted)
                .truncate()
                .child(count),
        )
        .child(control(key("find-previous"), regular::CHEVRON_UP, false))
        .child(control(key("find-next"), regular::CHEVRON_DOWN, true))
}

/// A name or a text, with the words that were looked for marked in it.
pub fn row(
    id: SharedString,
    glyph: Option<&'static str>,
    text: SharedString,
    found: Option<Range<usize>>,
    p: Palette,
    cx: &App,
) -> Button {
    let highlight = HighlightStyle {
        background_color: Some(p.selection),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let words =
        StyledText::new(text.clone()).with_highlights(found.map(|found| (found, highlight)));
    button(id, p, cx)
        .w_full()
        .h(metrics::row(cx))
        .px(metrics::S4)
        .justify_start()
        .accessibility_label(text)
        .child(
            div()
                .size(metrics::ICON)
                .flex_shrink_0()
                .children(glyph.map(|glyph| tree_icon(glyph, p.ink))),
        )
        .child(
            div()
                .flex_1()
                .min_w(Pixels::ZERO)
                .text_left()
                .text_size(metrics::text(cx))
                .truncate()
                .child(words),
        )
}

/// What was found, a group for each file. The arrows go through it, and up
/// from the first goes back to the words.
pub fn results(
    groups: impl IntoIterator<Item = Vec<(SharedString, Button)>>,
    notes: impl IntoIterator<Item = SharedString>,
    input: &Entity<InputState>,
    focus: &FocusHandle,
    scroll: &ScrollHandle,
    p: Palette,
    cx: &App,
) -> AnyElement {
    let groups = groups.into_iter().map(|rows| {
        div()
            .pt(metrics::S8)
            .children(rows.into_iter().map(|(id, row)| {
                let row = div().id("search-row").child(row);
                FocusRow::new(id, row, scroll)
            }))
    });
    let list_focus = focus.clone();
    let input = input.clone();
    let list = div()
        .id("search-results")
        .track_focus(focus)
        .tab_index(0)
        .tab_stop(false)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.modifiers != Modifiers::none() {
                return;
            }
            match event.keystroke.key.as_str() {
                "up" => window.focus_prev(cx),
                "down" => window.focus_next(cx),
                _ => return,
            }
            if !list_focus.contains_focused(window, cx) {
                input.focus_handle(cx).focus(window, cx);
            }
            cx.stop_propagation();
            window.prevent_default();
        })
        .flex_1()
        .min_h(Pixels::ZERO)
        .px(metrics::S8)
        .pb(metrics::S8)
        .children(groups)
        .children(notes.into_iter().map(|text| note(text, p, cx)));
    PanelList::new("search-scroll", list)
        .tracked(scroll)
        .into_any_element()
}
