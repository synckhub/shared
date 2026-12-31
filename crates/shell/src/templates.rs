//! The list of what a new document can start from.
use gpui_kit::{base::ScrollBounce, prelude::*, *};

use crate::{
    l10n::tr,
    metrics,
    palette::Palette,
    widgets::{ButtonLabel as _, button, icon},
};

#[derive(Clone)]
pub struct Template<T> {
    pub name: SharedString,
    pub description: Option<SharedString>,
    /// The sign of what it makes.
    pub glyph: &'static str,
    pub value: T,
}

pub struct Templates<T> {
    pub rows: Vec<Template<T>>,
    pub selected: usize,
    scroll: ScrollHandle,
}

impl<T: Clone> Templates<T> {
    pub fn new(rows: Vec<Template<T>>) -> Self {
        Self {
            rows,
            selected: 0,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn selected(&self) -> Option<Template<T>> {
        self.rows.get(self.selected).cloned()
    }

    pub fn step(&mut self, down: bool) {
        self.selected = if down {
            (self.selected + 1).min(self.rows.len().saturating_sub(1))
        } else {
            self.selected.saturating_sub(1)
        };
        self.scroll.scroll_to_item(self.selected);
    }

    pub fn render<C: Fn(&ClickEvent, &mut Window, &mut App) + 'static>(
        &self,
        title: SharedString,
        choose: impl Fn(Template<T>) -> C,
        cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        p: Palette,
        cx: &App,
    ) -> AnyElement {
        let rows = self.rows.iter().enumerate().map(|(index, template)| {
            let name = template.name.clone();
            let text = div()
                .flex()
                .flex_1()
                .min_w(Pixels::ZERO)
                .flex_col()
                .items_start()
                .gap(metrics::S2)
                .text_size(metrics::text(cx))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(name.clone()),
                )
                .children(template.description.clone().map(|description| {
                    div()
                        .max_w_full()
                        .text_color(p.muted)
                        .text_size(metrics::text_caption(cx))
                        .truncate()
                        .child(description)
                }));
            button(("template", index), p, cx)
                .h(metrics::row_double(cx))
                .w_full()
                .flex_shrink_0()
                .justify_start()
                .px(metrics::S12)
                .accessibility_label(name)
                .when(index == self.selected, |row| row.bg(p.selection))
                .when_some(template.description.clone(), |row, description| {
                    row.tooltip(description)
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .w_full()
                        .gap(metrics::ICON_GAP)
                        .child(icon(template.glyph, metrics::ICON, p.muted))
                        .child(text),
                )
                .on_click(choose(template.clone()))
        });
        let list = div()
            .id("template-list")
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap(metrics::ROW_GAP)
            .max_h(metrics::PICKER_RESULTS_MAX_HEIGHT)
            .overflow_y_scroll()
            .children(rows);
        div()
            .flex()
            .flex_col()
            .gap(metrics::DIALOG_GAP)
            .p(metrics::DIALOG_PAD)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(metrics::text_title(cx))
                    .child(title),
            )
            .child(ScrollBounce::new("template-scroll", &self.scroll, list).enabled(true))
            .child(
                div().flex().justify_end().child(
                    button("cancel-templates", p, cx)
                        .label_text(tr("cancel"), cx)
                        .on_click(cancel),
                ),
            )
            .into_any_element()
    }
}
