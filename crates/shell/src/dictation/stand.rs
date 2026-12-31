//! Where the bar to dictate with stands. It has a place of its own over what one writes in, and
//! whoever wants to see what is behind it drags it away.
use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    base::TestSupportExt as _,
    component::menu::{ContextMenuExt as _, PopupMenuItem},
    prelude::*,
    *,
};

use super::Act;
use crate::{
    l10n::tr,
    metrics::{self, S2, S3, S4, S8},
    palette::Palette,
    widgets::tooltip,
};

/// How far one moves the mouse before that is no click.
const SLOP: f32 = 4.;
/// How near to its own place it goes back there.
const NEAR: f32 = 32.;
const BUMP: Size<Pixels> = size(metrics::DICTATION_GRIP_WIDTH, metrics::DICTATION_GRIP);

/// Each open file has one, so that its bar stays where it was put until the file is closed.
#[derive(Clone, Default)]
pub struct Stand(Rc<State>);

#[derive(Default)]
struct State {
    /// The ground for its own place in this frame, unless that is the end of the whole.
    ground: Cell<Option<Bounds<Pixels>>>,
    put: Cell<Option<Point<Side>>>,
    held: Cell<Option<Held>>,
}

/// How far it is from the nearer side, so that it also stays there in a window of another size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Side {
    is_end: bool,
    gap: Pixels,
}

impl Side {
    fn new(at: Pixels, length: Pixels, room: (Pixels, Pixels)) -> Self {
        let (start, end) = (at - room.0, room.1 - at - length);
        let is_end = end < start;
        Self {
            is_end,
            gap: if is_end { end } else { start },
        }
    }

    fn at(self, length: Pixels, room: (Pixels, Pixels)) -> Pixels {
        match self.is_end {
            true => room.1 - length - self.gap,
            false => room.0 + self.gap,
        }
    }
}

#[derive(Clone, Copy)]
struct Held {
    mouse: Point<Pixels>,
    bar: Point<Pixels>,
    is_dragged: bool,
}

fn sides(room: Bounds<Pixels>) -> Point<(Pixels, Pixels)> {
    point((room.left(), room.right()), (room.top(), room.bottom()))
}

/// The whole of it in the room, from its start if it is too large.
fn within(at: Point<Pixels>, size: Size<Pixels>, room: Bounds<Pixels>) -> Point<Pixels> {
    let last = room.bottom_right() - point(size.width, size.height);
    at.min(&last).max(&room.origin)
}

impl Stand {
    /// Goes to the middle of the lower end of `ground` for as long as nobody moves it.
    pub fn ground(&self) -> impl IntoElement + use<> {
        let state = self.0.clone();
        canvas(
            move |bounds, _, _| state.ground.set(Some(bounds)),
            |_, _, _, _| {},
        )
        .size_full()
    }

    /// Draws `bar` over the whole of its parent, with `wave` in place of the dots.
    pub(super) fn hold(
        &self,
        bar: AnyElement,
        wave: Option<AnyElement>,
        on_hide: Act,
        p: Palette,
    ) -> impl IntoElement + use<> {
        let state = self.0.clone();
        let grip = grip(wave, p);
        canvas(
            move |whole, window, cx| {
                let bar = div()
                    .id("dictation-stand")
                    .pt(BUMP.height)
                    .child(bar)
                    .child(grip)
                    .context_menu(move |menu, _, _| {
                        let on_hide = on_hide.clone();
                        menu.item(
                            PopupMenuItem::new(tr("dictation-hide"))
                                .on_click(move |_, window, cx| on_hide(window, cx)),
                        )
                    });
                let mut bar = div().relative().child(bar).into_any_element();
                let any = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
                let size = bar.layout_as_root(any, window, cx);
                let room = whole.inset(S4);
                let ground = state.ground.take().unwrap_or_else(|| whole.inset(S8));
                let own = point(
                    ground.center().x - size.width / 2.,
                    ground.bottom() - size.height,
                );
                let at = state.put.get().map_or(own, |put| {
                    let sides = sides(room);
                    point(
                        put.x.at(size.width, sides.x),
                        put.y.at(size.height, sides.y),
                    )
                });
                let at = within(at, size, room);
                bar.prepaint_at(at, window, cx);
                let is_dragged = state.held.get().is_some_and(|held| held.is_dragged);
                let bounds = Bounds::new(at, size);
                let behavior = match is_dragged {
                    // Nothing else sees the mouse, so that its end is no click on a button.
                    true => HitboxBehavior::BlockMouse,
                    false => HitboxBehavior::Normal,
                };
                let reach = if is_dragged { whole } else { bounds };
                let hitbox = window.insert_hitbox(reach, behavior);
                let own = is_dragged.then(|| Bounds::new(within(own, size, room), size));
                (bar, hitbox, bounds, room, own, state)
            },
            move |_, (mut bar, hitbox, bounds, room, own, state), window, cx| {
                if let Some(mut own) = own {
                    own.origin.y += BUMP.height;
                    own.size.height -= BUMP.height;
                    window.set_cursor_style(CursorStyle::ClosedHand, &hitbox);
                    window.paint_quad(quad(
                        own,
                        metrics::RADIUS_POPOVER,
                        transparent_black(),
                        metrics::SEPARATOR,
                        p.muted,
                        BorderStyle::Dashed,
                    ));
                }
                let down = state.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && hitbox.is_hovered(window)
                    {
                        down.held.set(Some(Held {
                            mouse: event.position,
                            bar: bounds.origin,
                            is_dragged: false,
                        }));
                    }
                });
                let moved = state.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    let Some(held) = moved.held.get().filter(|_| phase.capture()) else {
                        return;
                    };
                    if event.pressed_button != Some(MouseButton::Left) {
                        moved.held.set(None);
                        window.refresh();
                        return;
                    }
                    let by = event.position - held.mouse;
                    if !held.is_dragged && by.magnitude() < f64::from(SLOP) {
                        return;
                    }
                    moved.held.set(Some(Held {
                        is_dragged: true,
                        ..held
                    }));
                    let at = within(held.bar + by, bounds.size, room);
                    let sides = sides(room);
                    moved.put.set(Some(point(
                        Side::new(at.x, bounds.size.width, sides.x),
                        Side::new(at.y, bounds.size.height, sides.y),
                    )));
                    window.refresh();
                    cx.stop_propagation();
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _| {
                    if !phase.capture() || event.button != MouseButton::Left {
                        return;
                    }
                    if state.held.take().is_some_and(|held| held.is_dragged) {
                        let is_near = own.is_some_and(|own| {
                            let bar = bounds.origin + point(Pixels::ZERO, BUMP.height);
                            (bar - own.origin).magnitude() < f64::from(NEAR)
                        });
                        if is_near {
                            state.put.set(None);
                        }
                        window.refresh();
                    }
                });
                bar.paint(window, cx);
            },
        )
        .absolute()
        .inset(Pixels::ZERO)
    }
}

/// The dots that say that one can take it, on a bump which is one shape with the bar. While
/// someone speaks, their `wave` is there.
fn grip(wave: Option<AnyElement>, p: Palette) -> impl IntoElement + use<> {
    let bump = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            // The upper line of the bar, which goes around the dots.
            let line = bounds.top() + BUMP.height + metrics::SEPARATOR / 2.;
            let top = bounds.top() + metrics::SEPARATOR / 2.;
            let (left, right) = (bounds.left(), bounds.right());
            let curve = metrics::DICTATION_GRIP_CURVE;
            let around = |mut path: PathBuilder| {
                path.move_to(point(left, line));
                let middle = left + curve / 2.;
                let end = point(left + curve, top);
                path.cubic_bezier_to(end, point(middle, line), point(middle, top));
                path.line_to(point(right - curve, top));
                let middle = right - curve / 2.;
                let end = point(right, line);
                path.cubic_bezier_to(end, point(middle, top), point(middle, line));
                path
            };
            let mut fill = around(PathBuilder::fill());
            let below = line + metrics::SEPARATOR / 2.;
            fill.line_to(point(right, below));
            fill.line_to(point(left, below));
            fill.close();
            let edge = around(PathBuilder::stroke(metrics::SEPARATOR));
            for (path, color) in [(fill, p.panel), (edge, p.border)] {
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    );
    let dots = (0..2).map(|_| {
        div().flex().gap(S3).children((0..3).map(|_| {
            div()
                .size(S2)
                .rounded(S2 / 2.)
                .bg(p.muted)
                .group_hover("dictation-grip", |dot| dot.bg(p.ink))
        }))
    });
    let sign = match wave {
        Some(wave) => vec![wave],
        None => dots.map(IntoElement::into_any_element).collect(),
    };
    let grip = div()
        .id("dictation-grip")
        .test_support()
        .aria_label(tr("dictation-move"))
        .group("dictation-grip")
        .relative()
        .occlude()
        .cursor(CursorStyle::OpenHand)
        .w(BUMP.width)
        .h(BUMP.height + S4)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(S2)
        .child(bump.absolute().inset(Pixels::ZERO))
        .children(sign)
        .tooltip(|window, cx| tooltip(tr("dictation-move"), cx).build(window, cx));
    div()
        .absolute()
        .top(Pixels::ZERO)
        .left(Pixels::ZERO)
        .right(Pixels::ZERO)
        .flex()
        .justify_center()
        .child(grip)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Bounds, point, px, size};

    use super::{Side, within};

    #[test]
    fn it_stays_at_the_nearer_side_of_a_window_of_another_size() {
        let [start, end, wider, bar] = [10., 510., 810., 100.].map(px);
        let (window, wide) = ((start, end), (start, wider));
        let [near, far, moved, back] = [30., 400., 700., 300.].map(px);
        assert_eq!(Side::new(near, bar, window).at(bar, wide), near);
        let right = Side::new(far, bar, window);
        assert_eq!(right.at(bar, wide), moved);
        // It gets wider away from that side.
        assert_eq!(right.at(bar * 2., window), back);
        let small = Bounds::new(point(start, start), size(near, near));
        assert_eq!(within(point(far, far), size(bar, bar), small), small.origin);
    }
}
