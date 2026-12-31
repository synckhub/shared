//! A change someone decides on, proposed by an assistant or tracked: the same
//! card wherever it shows.
use gpui_kit::{component::Disableable as _, prelude::*, *};

use crate::{
    l10n::{key, tr},
    metrics,
    palette::{CommandFamily, Palette},
    widgets::{ButtonLabel, button},
};

/// What a change takes away, in red, and what it brings, in green. `title` says
/// where it is.
pub fn change_card(
    id: impl Into<ElementId>,
    title: impl IntoElement,
    before: Option<AnyElement>,
    after: Option<AnyElement>,
    p: Palette,
    cx: &App,
) -> Stateful<Div> {
    let line = |id: &'static str, sign: &'static str, family: CommandFamily, text: AnyElement| {
        div()
            .id(id)
            .flex()
            .gap(metrics::S4)
            .text_color(family.color(p))
            .child(div().flex_shrink_0().child(sign))
            .child(div().min_w(Pixels::ZERO).child(text))
    };
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(metrics::S4)
        .p(metrics::S8)
        .rounded(metrics::RADIUS)
        .border(metrics::SEPARATOR)
        .border_color(p.border)
        .bg(p.ribbon)
        .text_size(metrics::text_small(cx))
        .child(title)
        .child(
            div()
                .px(metrics::S4)
                .children(before.map(|text| line("change-removed", "−", CommandFamily::Red, text)))
                .children(after.map(|text| line("change-added", "+", CommandFamily::Green, text))),
        )
}

/// Reject and Accept for the change with this `id`, or for all of them.
pub fn decision_buttons(
    id: Option<usize>,
    can_reject: bool,
    can_accept: bool,
    p: Palette,
    cx: &App,
    decide: impl Fn(&bool, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let [reject, accept] = match id {
        Some(_) => [key("review-reject"), key("review-accept")],
        None => [key("reject-all-changes"), key("accept-all-changes")],
    };
    div().flex().gap(metrics::S4).justify_end().children(
        [(false, reject, can_reject), (true, accept, can_accept)].map(
            |(accept, label, enabled)| {
                let decide = decide.clone();
                button((label, id.unwrap_or(usize::MAX)), p, cx)
                    .label_text(tr(label), cx)
                    .h(metrics::control_small(cx))
                    .disabled(!enabled)
                    .on_click(move |_, window, cx| decide(&accept, window, cx))
            },
        ),
    )
}
