use crate::PageScrollbar;
use gpui_kit::{
    IntoElement,
    base::{ElementExt, InteractiveElementExt},
    prelude::*,
    *,
};

#[derive(IntoElement)]
pub struct PanelList {
    id: &'static str,
    list: Stateful<Div>,
    tracked: Option<ScrollHandle>,
}

impl PanelList {
    pub fn new(id: &'static str, list: Stateful<Div>) -> Self {
        Self {
            id,
            list,
            tracked: None,
        }
    }

    pub fn tracked(mut self, handle: &ScrollHandle) -> Self {
        self.tracked = Some(handle.clone());
        self
    }
}

impl RenderOnce for PanelList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scrollbar = window.use_keyed_state(self.id, cx, |_, _| {
            PageScrollbar::new(ScrollHandle::default())
        });
        let scrollbar = scrollbar.read(cx);
        let scrollbar = match self.tracked {
            Some(handle) => scrollbar.with_handle(handle),
            None => scrollbar.clone(),
        };
        div()
            .id(self.id)
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(Pixels::ZERO)
            .child(
                // Scrollable owns its handle. Use the same Kit bounce wrapper
                // directly so the sidebar can still scroll a specific row into view.
                base::ScrollBounce::new(
                    "panel-scroll-bounce",
                    scrollbar.handle(),
                    self.list
                        .overflow_y_scroll()
                        .lock_scroll_axis()
                        .track_scroll(scrollbar.handle()),
                )
                .enabled(true),
            )
            .child(scrollbar.overlay())
    }
}

// Reveal keyboard focus once as it moves through a scrolling list. Rows may
// contain several controls and need not be immediate children of the list.
#[derive(IntoElement)]
pub struct FocusRow {
    id: ElementId,
    row: Stateful<Div>,
    scroll: ScrollHandle,
    tab_stop: bool,
}

impl FocusRow {
    pub fn new(id: impl Into<ElementId>, row: Stateful<Div>, scroll: &ScrollHandle) -> Self {
        Self {
            id: id.into(),
            row,
            scroll: scroll.clone(),
            tab_stop: false,
        }
    }

    pub fn tab_stop(mut self) -> Self {
        self.tab_stop = true;
        self
    }
}

impl RenderOnce for FocusRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, cx| {
            (cx.focus_handle(), std::cell::Cell::new(false))
        });
        let (focus, _) = state.read(cx);
        let focus = focus.clone().tab_stop(self.tab_stop);
        self.row
            .test_support()
            .track_focus(&focus)
            .on_prepaint(move |bounds, window, cx| {
                let (focus, was_focused) = state.read(cx);
                let focused = focus.contains_focused(window, cx);
                let previously_focused = was_focused.replace(focused);
                if !focused || previously_focused {
                    return;
                }
                let viewport = self.scroll.bounds();
                let top = bounds.top() - viewport.top();
                let bottom = bounds.bottom() - viewport.bottom();
                let delta = if top < Pixels::ZERO {
                    top
                } else {
                    bottom.min(top).max(Pixels::ZERO)
                };
                if delta != Pixels::ZERO {
                    let scroll = self.scroll.clone();
                    window.defer(cx, move |window, _| {
                        scroll.set_offset(scroll.offset() - point(Pixels::ZERO, delta));
                        window.refresh();
                    });
                }
            })
    }
}
