use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    base::{Scrollbar, ScrollbarHandle, ScrollbarMode},
    prelude::*,
    *,
};

/// GPUI Kit owns thumb painting, fade and drag tracking. Our track uses
/// page increments, while a thumb drag uses the full scroll range.
#[derive(Clone)]
pub struct PageScrollbar<H> {
    handle: H,
    dragging: Rc<Cell<bool>>,
}

impl<H> PageScrollbar<H> {
    pub fn new(handle: H) -> Self {
        Self {
            handle,
            dragging: Rc::default(),
        }
    }

    pub fn with_handle(&self, handle: H) -> Self {
        Self {
            handle,
            dragging: self.dragging.clone(),
        }
    }

    pub fn handle(&self) -> &H {
        &self.handle
    }
}

impl<H: ScrollbarHandle + Clone> PageScrollbar<H> {
    /// The same along the bottom.
    pub fn sideways(&self, id: impl Into<ElementId>) -> Div {
        div().size_full().relative().child(
            Scrollbar::horizontal(self)
                .id(id)
                .mode(ScrollbarMode::Scrolling)
                .viewport_from_layout(),
        )
    }

    pub fn overlay(&self) -> Div {
        div().absolute().inset(Pixels::ZERO).child(
            Scrollbar::vertical(self)
                .mode(ScrollbarMode::Scrolling)
                .viewport_from_layout(),
        )
    }
}

impl<H: ScrollbarHandle> ScrollbarHandle for PageScrollbar<H> {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.handle.viewport_bounds()
    }

    fn offset(&self) -> Point<Pixels> {
        self.handle.offset()
    }

    fn content_size(&self) -> Size<Pixels> {
        self.handle.content_size()
    }

    fn set_offset(&self, mut offset: Point<Pixels>) {
        if !self.dragging.get() {
            let page = |to: Pixels, at: Pixels, seen: Pixels, all: Pixels| {
                if to == at {
                    return at;
                }
                let end = (all - seen).max(Pixels::ZERO);
                (at + if to < at { -seen } else { seen }).clamp(-end, Pixels::ZERO)
            };
            let (at, seen, all) = (
                self.offset(),
                self.viewport_bounds().size,
                self.content_size(),
            );
            offset.x = page(offset.x, at.x, seen.width, all.width);
            offset.y = page(offset.y, at.y, seen.height, all.height);
            if offset == at {
                return;
            }
        }
        self.handle.set_offset(offset);
    }

    fn start_drag(&self) {
        self.dragging.set(true);
        self.handle.start_drag();
    }

    fn end_drag(&self) {
        self.dragging.set(false);
        self.handle.end_drag();
    }
}
