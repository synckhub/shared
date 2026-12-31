use fluent_bundle::FluentArgs;
use gpui_kit::{
    base::{FocusTrapElement, ScrollBounce},
    component::input::InputState,
    prelude::*,
    *,
};

use crate::{
    icons::regular,
    l10n::{tr, tr_args},
    metrics,
    palette::Palette,
    widgets::{icon, input},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Commands,
    Documents,
}

impl Kind {
    pub fn title(self) -> SharedString {
        match self {
            Self::Commands => tr("command-palette"),
            Self::Documents => tr("quick-open"),
        }
    }
}

pub fn empty_message(loading: bool, no_matches: bool) -> Option<SharedString> {
    if loading {
        Some(tr("searching"))
    } else {
        no_matches.then(|| tr("no-matches"))
    }
}

pub struct OverlayFrame<'a> {
    pub title: SharedString,
    pub anchored: bool,
    pub width: Pixels,
    pub focus: &'a FocusHandle,
    pub content: AnyElement,
}

pub fn overlay(
    frame: OverlayFrame<'_>,
    p: Palette,
    dismiss: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    key_down: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    modal("shell-overlay", frame.title)
        .absolute()
        .inset(Pixels::ZERO)
        .flex()
        .justify_center()
        .when(frame.anchored, |shade| {
            shade.items_start().pt(metrics::PICKER_TOP)
        })
        .when(!frame.anchored, |shade| shade.items_center())
        .child(
            div()
                .absolute()
                .inset(Pixels::ZERO)
                .occlude()
                .bg(black().opacity(0.30))
                .on_mouse_down(MouseButton::Left, dismiss),
        )
        .capture_key_down(key_down)
        .child(
            div()
                .max_w(relative(0.94))
                .w(frame.width)
                .rounded(metrics::RADIUS_CARD)
                .border(metrics::SEPARATOR)
                .border_color(p.border)
                .bg(p.paper)
                .shadow_lg()
                .occlude()
                .child(frame.content),
        )
        .focus_trap("overlay-focus", frame.focus)
}

pub fn modal(id: &'static str, title: SharedString) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Dialog)
        .aria_label(title)
        .a11y_synthetic_children(|tree| tree.parent_node().set_modal())
}

pub struct PickerView<'a> {
    pub title: SharedString,
    pub input: &'a Entity<InputState>,
    pub scroll: &'a ScrollHandle,
    pub empty: Option<SharedString>,
}

impl PickerView<'_> {
    pub fn render(
        self,
        rows: impl IntoIterator<Item = PickerRow>,
        p: Palette,
        cx: &App,
    ) -> impl IntoElement {
        let rows: Vec<_> = rows.into_iter().collect();
        let announcement = rows
            .iter()
            .position(|row| row.selected)
            .map(|index| {
                let mut args = FluentArgs::new();
                args.set("label", rows[index].label.as_ref());
                args.set("position", index + 1);
                args.set("count", rows.len());
                tr_args("picker-active-result", &args)
            })
            .or_else(|| self.empty.clone());
        let count = rows.len();
        let results = div()
            .id("picker-results")
            .test_support()
            .role(Role::ListBox)
            .aria_label(tr("picker-results"))
            .overflow_y_scroll()
            .track_scroll(self.scroll)
            .max_h(metrics::PICKER_RESULTS_MAX_HEIGHT)
            .flex()
            .flex_col()
            .p(metrics::S4)
            .gap(metrics::ROW_GAP)
            .when_some(self.empty, |results, message| {
                results.child(
                    div()
                        .px(metrics::S12)
                        .py(metrics::S8)
                        .text_color(p.muted)
                        .child(message),
                )
            })
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(index, row)| row.render(index, count, p, cx)),
            );
        div()
            .flex()
            .flex_col()
            .when_some(announcement, |view, announcement| {
                // Keep keyboard and accessibility focus on the editable input.
                view.child(
                    div()
                        .id("picker-announcement")
                        .absolute()
                        .role(Role::Status)
                        .aria_label(announcement.clone())
                        .aria_value(announcement)
                        .a11y_synthetic_children(|tree| {
                            tree.parent_node().set_live(accesskit::Live::Polite)
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics::S8)
                    .p(metrics::S12)
                    .border_b(metrics::SEPARATOR)
                    .border_color(p.border)
                    .child(
                        div()
                            .text_size(metrics::text(cx))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title.clone()),
                    )
                    .child(
                        input(self.input, cx)
                            .id("picker-input")
                            .aria_label(self.title.clone())
                            .prefix(icon(regular::SEARCH, metrics::ICON, p.muted)),
                    ),
            )
            .child(ScrollBounce::new("picker-scroll", self.scroll, results).enabled(true))
    }
}

type Choose = dyn Fn(&mut Window, &mut App);

pub struct PickerRow {
    pub id: ElementId,
    /// A sign to show before its name.
    pub symbol: Option<SharedString>,
    pub label: SharedString,
    pub hint: Option<SharedString>,
    pub selected: bool,
    pub choose: Box<Choose>,
}

impl PickerRow {
    fn render(self, index: usize, count: usize, p: Palette, cx: &App) -> impl Element {
        let choose: std::rc::Rc<Choose> = self.choose.into();
        let click = choose.clone();
        div()
            .id((self.id, "picker-result"))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(self.label.clone())
            .aria_selected(self.selected)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(count)
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                choose(window, cx)
            })
            .on_click(move |_, window, cx| click(window, cx))
            .w_full()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(metrics::row(cx))
            .px(metrics::CONTROL_PAD)
            .rounded(metrics::RADIUS)
            .cursor_pointer()
            .hover(|row| row.bg(p.hover))
            .text_size(metrics::text(cx))
            .when(self.selected, |row| row.bg(p.selection))
            .when_some(self.symbol, |row, symbol| {
                row.child(
                    div()
                        .w(metrics::S24)
                        .flex_shrink_0()
                        .text_size(metrics::text_title(cx))
                        .child(symbol),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w(Pixels::ZERO)
                    .truncate()
                    .child(self.label),
            )
            .when_some(self.hint, |row, hint| {
                row.aria_description(hint.clone()).child(
                    div()
                        .id(("picker-hint", index))
                        .test_support()
                        .aria_label(hint.clone())
                        .max_w(relative(0.5))
                        .truncate()
                        .text_color(p.muted)
                        .text_size(metrics::text_caption(cx))
                        .child(hint),
                )
            })
    }
}

pub fn fuzzy_score(query: &str, candidate: &str) -> Option<usize> {
    let mut remainder = candidate;
    let mut skipped = 0;
    for character in query.chars().filter(|character| !character.is_whitespace()) {
        let index = remainder.find(character)?;
        skipped += index;
        remainder = &remainder[index + character.len_utf8()..];
    }
    Some(skipped)
}

#[cfg(test)]
mod tests {
    use super::{PickerRow, modal};
    use crate::palette::Palette;
    use gpui_kit::{AccessibleAction, Element, Role, TestAppContext, accesskit::Node};

    #[gpui_kit::test]
    fn result_has_stable_identity_when_its_position_changes(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(crate::settings::Interface::default());
            let render = |position, selected| {
                PickerRow {
                    id: "document".into(),
                    symbol: None,
                    label: "Agreement".into(),
                    hint: Some("Matter".into()),
                    selected,
                    choose: Box::new(|_, _| {}),
                }
                .render(position, 4, Palette::interface(cx), cx)
            };
            let first = render(0, true);
            let moved = render(2, false);
            assert_eq!(first.id(), moved.id());
            for (row, selected, position) in [(first, true, 1), (moved, false, 3)] {
                assert_eq!(row.a11y_role(), Some(Role::ListBoxOption));
                let mut node = Node::new(Role::ListBoxOption);
                row.write_a11y_info(&mut node);
                assert_eq!(node.label(), Some("Agreement"));
                assert_eq!(node.description(), Some("Matter"));
                assert_eq!(node.is_selected(), Some(selected));
                assert_eq!(node.position_in_set(), Some(position));
                assert_eq!(node.size_of_set(), Some(4));
                assert!(node.supports_action(AccessibleAction::Click));
            }
        });
    }

    #[::core::prelude::v1::test]
    fn modal_exposes_its_name_and_dialog_role() {
        let dialog = modal("dialog", "Open document".into());
        assert_eq!(dialog.a11y_role(), Some(Role::Dialog));
        let mut node = Node::new(Role::Dialog);
        dialog.write_a11y_info(&mut node);
        assert_eq!(node.label(), Some("Open document"));
    }
}
