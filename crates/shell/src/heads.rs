//! What adds and takes a whole column or row, at the edge of a sheet or a table.

use gpui_kit::*;

use crate::metrics;

/// The circle that adds a column or a row there.
pub const ADD: f32 = 7.;
/// The dots that take a whole column or row.
const DOTS: Size<f32> = Size {
    width: 12.,
    height: 7.,
};

/// Where the dots are, or `None` if there is no `room` for them beside the circles.
pub fn dots(is_column: bool, center: Point<Pixels>, room: Pixels) -> Option<Bounds<Pixels>> {
    let size = match is_column {
        true => size(px(DOTS.width), px(DOTS.height)),
        false => size(px(DOTS.height), px(DOTS.width)),
    };
    (room >= px(DOTS.width + 6.)).then(|| Bounds::centered_at(center, size))
}

pub struct Heads {
    pub accent: Hsla,
    pub paper: Hsla,
    pub muted: Hsla,
}

impl Heads {
    /// A circle, quiet until the pointer is on it.
    pub fn paint_add(&self, center: Point<Pixels>, is_open: bool, window: &mut Window) {
        let across = if is_open { ADD * 2. } else { 6. };
        let (inside, line) = match is_open {
            true => (self.accent, self.accent),
            false => (self.paper, self.muted),
        };
        window.paint_quad(quad(
            Bounds::centered_at(center, size(px(across), px(across))),
            px(across / 2.),
            inside,
            metrics::SEPARATOR,
            line,
            BorderStyle::Solid,
        ));
        if is_open {
            for (width, height) in [(8., 1.5), (1.5, 8.)] {
                let bar = Bounds::centered_at(center, size(px(width), px(height)));
                window.paint_quad(fill(bar, white()));
            }
        }
    }

    pub fn paint_dots(&self, dots: Bounds<Pixels>, is_taken: bool, window: &mut Window) {
        let ink = if is_taken { self.accent } else { self.muted };
        let is_column = dots.size.width > dots.size.height;
        let (across, down) = if is_column { (3, 2) } else { (2, 3) };
        for (x, y) in (0..across).flat_map(|x| (0..down).map(move |y| (x, y))) {
            let step = |at: i32, of: i32| px((at as f32 - (of - 1) as f32 / 2.) * 4.);
            let dot = dots.center() + point(step(x, across), step(y, down));
            let dot = Bounds::centered_at(dot, size(metrics::S2, metrics::S2));
            window.paint_quad(fill(dot, ink).corner_radii(metrics::SEPARATOR));
        }
    }
}
