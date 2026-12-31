//! The rails and sidebar frames. Each app owns its panels and routes their events.
use fluent_bundle::FluentArgs;
use gpui_kit::{
    base::{ObservedElement, TestTextExt},
    component::{
        Disableable, Icon, Selectable,
        button::Button,
        resizable::{HandleEdge, resize_handle},
    },
    prelude::*,
    *,
};
use serde::{Deserialize, Serialize};

use crate::{
    icons::regular,
    l10n::{tr, tr_args},
    metrics,
    palette::Palette,
    title_bar::moves_window,
    widgets::{focus_outline, icon, shows_focus},
    workspace::status_bar,
};

pub mod arrangement;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidebarWidths {
    pub left: u16,
    pub right: u16,
    /// That of the panel with a column of its own.
    pub apart: u16,
}

impl Default for SidebarWidths {
    fn default() -> Self {
        Self {
            left: 248,
            right: 272,
            apart: 320,
        }
    }
}

/// A column of panels, which one can make wider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    /// The one that shows the panels of a side in turn.
    Side(SidebarSide),
    /// The one of a single panel, before the others at the left.
    Apart,
}

impl Column {
    pub fn side(self) -> SidebarSide {
        match self {
            Self::Side(side) => side,
            Self::Apart => SidebarSide::Left,
        }
    }

    pub fn header_id(self) -> &'static str {
        match self {
            Self::Side(SidebarSide::Left) => "left-panel-header",
            Self::Side(SidebarSide::Right) => "right-panel-header",
            Self::Apart => "apart-panel-header",
        }
    }
}

/// The columns that are open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Columns {
    pub left: bool,
    pub right: bool,
    /// The one of a single panel.
    pub apart: bool,
}

impl Columns {
    /// Whether a side shows something.
    pub fn at(self, side: SidebarSide) -> bool {
        match side {
            SidebarSide::Left => self.left || self.apart,
            SidebarSide::Right => self.right,
        }
    }

    /// What a window leaves for the columns.
    fn budget(self, viewport: f32) -> f32 {
        let open = [SidebarSide::Left, SidebarSide::Right].map(|side| f32::from(self.at(side)));
        let icons = f32::from(metrics::RAIL) * open.iter().sum::<f32>();
        viewport - icons - f32::from(metrics::DOCUMENT_MIN)
    }

    /// The least that the ones that show panels in turn take.
    fn least(self) -> f32 {
        f32::from(metrics::SIDEBAR_MIN) * (f32::from(self.left) + f32::from(self.right))
    }

    /// Whether a window has room for all of them beside a page to read.
    pub fn fit(self, viewport: f32) -> bool {
        !self.apart || self.budget(viewport) >= self.least() + f32::from(metrics::SIDEBAR_MIN)
    }

    /// Leaves out one of the two columns at the left where a window has no room
    /// for both: the one that was not asked for last.
    pub fn narrowed(mut self, apart_last: bool) -> Self {
        if self.apart && self.left {
            self.left = !apart_last;
            self.apart = apart_last;
        }
        self
    }
}

/// How wide the columns are in a window. One that is closed has no width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    pub left: f32,
    pub right: f32,
    pub apart: f32,
    /// The column at the left, also while it is closed: the tabs start beside it, and stay where
    /// they are when it opens and closes.
    pub kept: f32,
}

impl Fitted {
    /// What the tabs leave at the left.
    pub fn before_tabs(self) -> Pixels {
        metrics::RAIL + px(self.kept.max(self.apart + self.left))
    }

    pub fn of(self, column: Column) -> f32 {
        match column {
            Column::Side(SidebarSide::Left) => self.left,
            Column::Side(SidebarSide::Right) => self.right,
            Column::Apart => self.apart,
        }
    }

    /// All that a side takes, with its icons. Nothing while it is closed.
    pub fn at(self, side: SidebarSide) -> Pixels {
        let panels = match side {
            SidebarSide::Left => self.apart + self.left,
            SidebarSide::Right => self.right,
        };
        match panels > 0. {
            true => metrics::RAIL + px(panels),
            false => Pixels::ZERO,
        }
    }

    pub fn total(self) -> f32 {
        self.left + self.right + self.apart
    }
}

impl SidebarWidths {
    pub fn set(&mut self, column: Column, width: u16) {
        match column {
            Column::Side(SidebarSide::Left) => self.left = width,
            Column::Side(SidebarSide::Right) => self.right = width,
            Column::Apart => self.apart = width,
        }
    }

    pub fn fit(self, viewport: f32, open: Columns) -> Fitted {
        let minimum = f32::from(metrics::SIDEBAR_MIN);
        let wanted = |width: u16, open: bool| match open {
            true => f32::from(width).clamp(minimum, f32::from(metrics::SIDEBAR_MAX)),
            false => 0.,
        };
        let mut budget = open.budget(viewport);
        let apart = wanted(self.apart, open.apart);
        let apart = apart.min((budget - open.least()).max(apart.min(minimum)));
        budget -= apart;
        let left = wanted(self.left, open.left);
        let right = wanted(self.right, open.right);
        let beside = if open.right { minimum } else { 0. };
        let left = left.min((budget - beside).max(left.min(minimum)));
        let right = right.min((budget - left).max(right.min(minimum)));
        let kept = match (open.left, open.apart) {
            (true, false) => left,
            _ => {
                let alone = Columns {
                    left: true,
                    apart: false,
                    ..open
                };
                self.fit(viewport, alone).left
            }
        };
        Fitted {
            left,
            right,
            apart,
            kept,
        }
    }

    pub fn drag_width(self, column: Column, x: Pixels, viewport: f32, open: Columns) -> u16 {
        let fitted = self.fit(viewport, open);
        // What stands between the column and the edge of the window.
        let edge = match column {
            Column::Apart => metrics::RAIL.into(),
            Column::Side(side) => f32::from(fitted.at(side)) - fitted.of(column),
        };
        let proposed = match column.side() {
            SidebarSide::Left => f32::from(x) - edge,
            SidebarSide::Right => viewport - edge - f32::from(x),
        };
        let others = fitted.total() - fitted.of(column);
        let minimum = f32::from(metrics::SIDEBAR_MIN);
        let maximum = (open.budget(viewport) - others).clamp(minimum, metrics::SIDEBAR_MAX.into());
        proposed.round().clamp(minimum, maximum) as u16
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarSide {
    Left,
    Right,
}

impl SidebarSide {
    pub fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    fn rail_divider(self, line: Div) -> Div {
        let line = line.absolute().w(metrics::SEPARATOR);
        match self {
            Self::Left => line.right(Pixels::ZERO),
            Self::Right => line.left(Pixels::ZERO),
        }
    }
}

pub fn rail(side: SidebarSide, p: Palette) -> impl ParentElement + IntoElement {
    div()
        .id(match side {
            SidebarSide::Left => "rail",
            SidebarSide::Right => "right-rail",
        })
        .test_support()
        .role(Role::Toolbar)
        .aria_label(match side {
            SidebarSide::Left => tr("left-sidebar-controls"),
            SidebarSide::Right => tr("right-sidebar-controls"),
        })
        .aria_orientation(accesskit::Orientation::Vertical)
        .relative()
        .flex()
        .flex_col()
        .items_center()
        .w(metrics::RAIL)
        .h_full()
        .flex_shrink_0()
        .py(metrics::S8)
        .gap(metrics::S4)
        .bg(p.panel)
        .child(side.rail_divider(div().top(Pixels::ZERO).h_full().bg(p.border)))
}

/// One colour for every panel, whatever its commands have in the ribbon.
pub fn rail_button(button: Button, glyph: &'static str, active: bool, p: Palette) -> Button {
    button
        .size(metrics::RAIL_BUTTON)
        .p(Pixels::ZERO)
        .selected(active)
        .toggled(active)
        .when(active, |button| button.bg(p.rail_active))
        .child(rail_icon(glyph, p))
}

fn rail_icon(glyph: &'static str, p: Palette) -> Icon {
    let size = match glyph {
        regular::CHAT_SPARKLE => metrics::FULL_RAIL_ICON,
        regular::PANEL_LEFT | regular::PANEL_RIGHT => metrics::LOOSE_RAIL_ICON,
        _ => metrics::RAIL_ICON,
    };
    icon(glyph, size, p.ink)
}

struct SidebarResizePreview;

impl Render for SidebarResizePreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn sidebar_handle(column: Column) -> impl IntoElement {
    let id = match column {
        Column::Side(SidebarSide::Left) => "resize-left-sidebar",
        Column::Side(SidebarSide::Right) => "resize-right-sidebar",
        Column::Apart => "resize-apart-sidebar",
    };
    let edge = match column.side() {
        SidebarSide::Left => HandleEdge::Trailing,
        SidebarSide::Right => HandleEdge::Leading,
    };
    resize_handle(id, Axis::Horizontal)
        .inside(edge)
        .on_drag(column, |_, _, _, cx| cx.new(|_| SidebarResizePreview))
}

/// At the left the titles stand over the line where the icons begin, and move the
/// window. The `last` of them has the button that closes
/// the panels at its end.
pub fn panel_header(
    column: Column,
    label: SharedString,
    p: Palette,
    cx: &App,
) -> impl Styled + ParentElement + FluentBuilder + IntoElement {
    let at_left = column.side() == SidebarSide::Left;
    div()
        .id(column.header_id())
        .test_support()
        .h(metrics::PANEL_HEADER)
        .flex_shrink_0()
        .flex()
        .items_center()
        .px(metrics::PANEL_PAD)
        .text_size(metrics::text(cx))
        .border_b(metrics::SEPARATOR)
        .border_color(p.border)
        .when(at_left, |header| header.bg(p.panel))
        // Only the title is semibold: menus opened from the header's buttons
        // inherit its text style.
        .child(
            div()
                .flex()
                .flex_1()
                .min_w(Pixels::ZERO)
                .h_full()
                .items_center()
                .when(at_left, |title| {
                    moves_window(title.window_control_area(WindowControlArea::Drag))
                })
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label.clone().test_text(label)),
                ),
        )
}

/// What opens and closes the panels of a side, at that end of the ribbon.
pub fn side_toggle(
    open: bool,
    // A side without panels has nothing to open.
    available: bool,
    control: Button,
    glyph: &'static str,
    p: Palette,
    cx: &App,
) -> Button {
    // One sees whether they are open: it needs no mark.
    end_button(control, glyph, p, cx)
        .toggled(open)
        .disabled(!available)
        .when(!available, |control| control.opacity(0.5))
}

/// A button at an end of the ribbon.
pub fn end_button(control: Button, glyph: &'static str, p: Palette, cx: &App) -> Button {
    control
        .size(metrics::control_small(cx))
        .p(Pixels::ZERO)
        .child(rail_icon(glyph, p))
}

/// On the button of a panel that works while it is out of sight.
pub fn working_dot(p: Palette) -> impl IntoElement {
    div()
        .absolute()
        .top(metrics::S2)
        .right(metrics::S2)
        .size(metrics::S6)
        .rounded(metrics::RADIUS_FULL)
        .bg(p.accent_ink)
}

/// The app supplies the header, body, and optional panel focus target.
/// Resize events bubble to the app so it can persist the resulting width.
/// How many of something a panel shows.
pub fn count_shown(text: &str, count: usize) -> SharedString {
    let mut args = FluentArgs::new();
    args.set("count", count);
    tr_args(text, &args)
}

pub struct Sidebar<'a> {
    pub column: Column,
    pub width: f32,
    pub label: SharedString,
    pub header: AnyElement,
    pub body: AnyElement,
    /// What its status bar says: the one of the page does not run under it.
    pub status: Option<SharedString>,
    pub focus: Option<&'a FocusHandle>,
    pub resizable: bool,
}

impl Sidebar<'_> {
    pub fn render(self, p: Palette, window: &Window, cx: &App) -> ObservedElement<Stateful<Div>> {
        div()
            .id(match self.column {
                Column::Side(SidebarSide::Left) => "left-sidebar",
                Column::Side(SidebarSide::Right) => "right-sidebar",
                Column::Apart => "apart-sidebar",
            })
            .role(Role::Region)
            .aria_label(self.label)
            .relative()
            .test_support()
            .when_some(self.focus, |panel, focus| {
                panel.track_focus(focus).tab_index(0).tab_stop(false)
            })
            .flex()
            .flex_col()
            .w(px(self.width))
            .flex_shrink_0()
            .bg(p.panel)
            .child(self.header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(Pixels::ZERO)
                    .when(self.column == Column::Apart, |body| {
                        body.border_r(metrics::SEPARATOR).border_color(p.border)
                    })
                    .child(self.body),
            )
            .when(self.column != Column::Apart, |panel| {
                panel.child(status_bar(p, self.status, cx))
            })
            .when(
                self.focus.is_some_and(|focus| shows_focus(focus, window)),
                |panel| panel.child(focus_outline(p)),
            )
            .when(self.resizable, |panel| {
                panel.child(sidebar_handle(self.column))
            })
    }
}

pub fn move_panel_focus(focus: &FocusHandle, forward: bool, window: &mut Window, cx: &mut App) {
    let previous = window.focused(cx);
    if forward {
        window.focus_next(cx);
    } else {
        window.focus_prev(cx);
    }
    if !focus.contains_focused(window, cx)
        && let Some(previous) = previous
    {
        previous.focus(window, cx);
    }
}

pub mod tools;
