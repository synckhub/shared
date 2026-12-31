use gpui_kit::base::TestSupportExt as _;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ClickEvent, DispatchPhase, Div, HitboxBehavior,
    MouseButton, PinchEvent, Pixels, Point, Role, ScrollEvent, Window, canvas, div, point,
    prelude::*, size,
};
use std::rc::Rc;

use crate::{
    l10n::tr,
    metrics,
    palette::Palette,
    widgets::{button, icon},
};

pub fn locks_tool(event: &ClickEvent) -> bool {
    event.click_count() == 2
}

pub fn lock_indicator() -> Div {
    div().child(tr("tool-locked"))
}

pub fn selection_toolbar(
    p: Palette,
    controls: impl IntoIterator<Item = AnyElement>,
) -> impl IntoElement {
    floating_surface(p)
        .id("selection-toolbar")
        .role(Role::Toolbar)
        .aria_label(tr("selection-actions"))
        .test_support()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(metrics::S2)
        .p(metrics::S4)
        .children(controls)
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Goes first into what can be zoomed. Tells how many times larger it gets, and
/// around which place, when two fingers spread on it or the wheel turns with the
/// key of the zoom, which is what a trackpad sends on Windows.
pub fn zoom_gestures(
    zoom: impl Fn(f32, Point<Pixels>, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let zoom = Rc::new(zoom);
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            let (pinch, over) = (zoom.clone(), hitbox.clone());
            window.on_mouse_event(move |event: &PinchEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && over.should_handle_scroll(window) {
                    pinch(1. + event.delta, event.position, window, cx);
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && event.modifiers.secondary(cx)
                    && hitbox.should_handle_scroll(window)
                {
                    let by = f32::from(event.delta.pixel_delta(window.line_height()).y);
                    zoom((by * 0.008).exp(), event.position, window, cx);
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .inset(Pixels::ZERO)
}

/// The rule between two groups of a selection toolbar.
pub fn toolbar_divider(p: Palette) -> Div {
    div()
        .w(metrics::SEPARATOR)
        .h(metrics::ICON)
        .mx(metrics::S2)
        .bg(p.border)
}

pub fn selection_icon(
    id: &'static str,
    glyph: &'static str,
    label: gpui::SharedString,
    p: Palette,
    cx: &App,
) -> gpui_kit::component::button::Button {
    button(id, p, cx)
        .size(metrics::control(cx))
        .p(Pixels::ZERO)
        .accessibility_label(label.clone())
        .tooltip(label)
        .child(icon(glyph, metrics::ICON, p.ink))
}

pub fn floating_surface(p: Palette) -> Div {
    div()
        .bg(p.panel)
        .border(metrics::SEPARATOR)
        .border_color(p.border)
        .rounded(metrics::RADIUS_POPOVER)
        .shadow_md()
}

#[derive(Clone, Copy)]
pub enum OverlayPlacement {
    Above,
    AboveSelection,
    Below,
    Beside,
}

/// Lay out the overlay at its natural size and keep it inside the visible
/// document. The anchor is resolved after the document has laid out.
pub fn floating_overlay(
    placement: OverlayPlacement,
    anchor: impl FnOnce(Bounds<Pixels>, &App) -> Option<Bounds<Pixels>> + 'static,
    content: AnyElement,
) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let visible = bounds.intersect(&window.content_mask().bounds);
            let anchor = anchor(bounds, cx)?;
            let gap = metrics::S6;
            if !visible.intersects(&anchor)
                || visible.size.width <= 2. * gap
                || visible.size.height <= 2. * gap
            {
                return None;
            }
            let mut element = div()
                .max_w(visible.size.width - 2. * gap)
                .child(content)
                .into_any_element();
            let measured = element.layout_as_root(
                size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                window,
                cx,
            );
            let (x, y) = match placement {
                OverlayPlacement::AboveSelection => {
                    let above = anchor.top() - measured.height - gap;
                    let below = anchor.bottom() + gap;
                    let y = if above >= visible.top() + gap {
                        above
                    } else if below + measured.height <= visible.bottom() - gap {
                        below
                    } else {
                        return None;
                    };
                    (anchor.left(), y)
                }
                OverlayPlacement::Above => {
                    let above = anchor.top() - measured.height - gap;
                    let y = if above >= visible.top() + gap {
                        above
                    } else {
                        anchor.bottom() + gap
                    };
                    (anchor.left(), y)
                }
                OverlayPlacement::Below => {
                    let below = anchor.bottom() + gap;
                    let above = anchor.top() - measured.height - gap;
                    let fits = below + measured.height <= visible.bottom() - gap;
                    let y = if fits || above < visible.top() + gap {
                        below
                    } else {
                        above
                    };
                    (anchor.left(), y)
                }
                OverlayPlacement::Beside => {
                    let right = anchor.right() + gap;
                    let x = if right + measured.width <= visible.right() - gap {
                        right
                    } else {
                        anchor.left() - measured.width - gap
                    };
                    (x, anchor.top())
                }
            };
            let fit = |at: Pixels, start: Pixels, end: Pixels, size: Pixels| {
                let min = start + gap;
                at.clamp(min, (end - gap - size).max(min))
            };
            element.prepaint_at(
                point(
                    fit(x, visible.left(), visible.right(), measured.width),
                    fit(y, visible.top(), visible.bottom(), measured.height),
                ),
                window,
                cx,
            );
            Some(element)
        },
        |_, element: Option<AnyElement>, window, cx| {
            if let Some(mut element) = element {
                element.paint(window, cx);
            }
        },
    )
    .absolute()
    .inset(Pixels::ZERO)
}
