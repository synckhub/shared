//! The ribbon frame: tabs, collapse, control groups, and overflow.
use std::{cell::Cell, rc::Rc, time::Duration};

use gpui_kit::{
    component::{
        button::Button,
        menu::{DropdownMenu, PopupMenu},
    },
    prelude::*,
    *,
};

use crate::{
    icons::regular,
    l10n::tr,
    metrics,
    palette::Palette,
    panels::SidebarSide,
    ribbon_keys::{self, MenuOf},
    widgets::{MenuTrigger as _, button, icon, tall_menu},
};

pub struct RibbonTab {
    pub id: usize,
    pub label: SharedString,
    pub action: Box<dyn Action>,
    /// There only while one is in such a thing, as in a table. Its name has the color of the app.
    pub is_passing: bool,
}

/// Before the icon of a setting, whether it is on. It does not call for attention as a button
/// that is pressed does, since such a setting stays on.
pub fn tick(is_on: bool, p: Palette) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .size(metrics::TICK)
        .rounded(metrics::RADIUS)
        .border(metrics::SEPARATOR)
        .border_color(p.muted)
        .when(is_on, |tick| {
            tick.border_color(p.accent_ink).child(icon(
                regular::CHECKMARK,
                metrics::SMALL_ICON,
                p.accent_ink,
            ))
        })
}

type TabHover = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;

pub struct RibbonFrame {
    pub tabs: Vec<RibbonTab>,
    pub active: usize,
    pub hovered: Option<usize>,
    /// Retains across frames how many tabs fit, the active one among them.
    pub tabs_fit: Rc<Cell<usize>>,
    pub on_hover: TabHover,
    /// Of the line under the active tab.
    pub color: Hsla,
    /// What is about the whole page, at the end of the names.
    pub controls: Vec<AnyElement>,
    pub ends: Ends,
    /// Absent when the ribbon is collapsed.
    pub row: Option<RibbonRow>,
}

impl RibbonFrame {
    pub fn render(mut self, p: Palette, cx: &App) -> AnyElement {
        let count = self.tabs.len();
        let fit = self.tabs_fit.get().clamp(1, count.max(1)).min(count);
        // The active tab takes the last place when its own does not fit.
        let own_place = self.tabs.iter().position(|tab| tab.id == self.active);
        if let Some(own) = own_place.filter(|&own| own >= fit) {
            let active = self.tabs.remove(own);
            self.tabs.insert(fit - 1, active);
        }
        let overflow_tabs: Vec<_> = self.tabs[fit..]
            .iter()
            .map(|tab| {
                (
                    tab.label.clone(),
                    tab.action.boxed_clone(),
                    self.active == tab.id,
                )
            })
            .collect();
        let tab_bounds = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let measure_tabs = {
            let tab_bounds = tab_bounds.clone();
            move |bounds: Vec<Bounds<Pixels>>, _: &mut Window, _: &mut App| {
                *tab_bounds.borrow_mut() = bounds;
            }
        };
        let fold_tabs = {
            let cell = self.tabs_fit.clone();
            move |bounds: Vec<Bounds<Pixels>>, window: &mut Window, _: &mut App| {
                let Some(names) = bounds.first() else {
                    return;
                };
                let mut widths: Vec<_> = tab_bounds
                    .borrow()
                    .iter()
                    .map(|tab| tab.size.width)
                    .collect();
                if let Some(own) = own_place.filter(|&own| own >= fit) {
                    let active = widths.remove(fit - 1);
                    widths.insert(own, active);
                }
                let room = names.size.width + metrics::RIBBON_TAB_FIT_TOLERANCE;
                let next = visible_tab_count(&widths, own_place, room);
                if next != cell.get() {
                    cell.set(next);
                    window.refresh();
                }
            }
        };
        let tabs = div()
            .flex()
            .items_center()
            .size_full()
            .gap(metrics::S4)
            .on_children_prepainted(fold_tabs)
            .id("ribbon-tabs")
            .test_support()
            .child(
                div()
                    .on_children_prepainted(measure_tabs)
                    .id("ribbon-tab-list")
                    .test_support()
                    .role(Role::TabList)
                    .aria_label(tr("ribbon-tab-list"))
                    .flex()
                    .flex_1()
                    .min_w(metrics::RIBBON_TAB_ROOM)
                    .overflow_hidden()
                    .gap(metrics::S4)
                    .children(self.tabs.into_iter().enumerate().map(|(index, tab)| {
                        let active = self.active == tab.id;
                        let hovered = !active && self.hovered == Some(tab.id);
                        // Word's tab underline: 3 pt, rounded, growing from the centre.
                        let underline = |color: Hsla, key: &'static str| {
                            div()
                                .absolute()
                                .bottom(-metrics::S6)
                                .h(metrics::RIBBON_UNDERLINE_HEIGHT)
                                .rounded(metrics::RIBBON_UNDERLINE_RADIUS)
                                .bg(color)
                                .with_animation(
                                    (key, tab.id),
                                    Animation::new(Duration::from_millis(180))
                                        .with_easing(ease_out_quint()),
                                    |line, delta| {
                                        let inset = relative((1. - delta) / 2.);
                                        line.left(inset).right(inset)
                                    },
                                )
                        };
                        // The active tab's line stretches a little under the pointer, as in Word.
                        let active_line = |stretch: bool| {
                            let line = div()
                                .absolute()
                                .bottom(-metrics::S6)
                                .h(metrics::RIBBON_UNDERLINE_HEIGHT)
                                .rounded(metrics::RIBBON_UNDERLINE_RADIUS)
                                .bg(self.color)
                                .left(Pixels::ZERO)
                                .right(Pixels::ZERO);
                            if stretch {
                                line.with_animation(
                                    ("ribbon-tab-stretch", tab.id),
                                    Animation::new(Duration::from_millis(160))
                                        .with_easing(ease_out_quint()),
                                    |line, delta| {
                                        let out = -metrics::S8 * delta;
                                        line.left(out).right(out)
                                    },
                                )
                                .into_any_element()
                            } else {
                                line.into_any_element()
                            }
                        };
                        div()
                            .id(("ribbon-tab-hover", tab.id))
                            .flex_shrink_0()
                            .when(index >= fit, |tab| tab.invisible())
                            .on_hover({
                                let on_hover = self.on_hover.clone();
                                let id = tab.id;
                                move |hovering, window, cx| on_hover(id, *hovering, window, cx)
                            })
                            .child(
                                div()
                                    .id(tab.action.name())
                                    .test_support()
                                    .h(metrics::control(cx))
                                    .flex()
                                    .items_center()
                                    .when(index < fit, |control| {
                                        let action = tab.action.boxed_clone();
                                        let keyboard_action = action.boxed_clone();
                                        control
                                            .role(Role::Tab)
                                            .aria_selected(active)
                                            .aria_label(tab.label.clone())
                                            .aria_position_in_set(index + 1)
                                            .aria_size_of_set(count)
                                            .focusable()
                                            .tab_stop(true)
                                            .cursor_pointer()
                                            .focus_visible(|style| {
                                                style.rounded(metrics::RADIUS).bg(p.selection)
                                            })
                                            .on_a11y_action(AccessibleAction::Click, {
                                                let action = keyboard_action.boxed_clone();
                                                move |_, window, cx| {
                                                    window.dispatch_action(action.boxed_clone(), cx)
                                                }
                                            })
                                            .on_click(move |_, window, cx| {
                                                window.dispatch_action(
                                                    keyboard_action.boxed_clone(),
                                                    cx,
                                                )
                                            })
                                    })
                                    .when(index < fit, |control| {
                                        let letters = ribbon_keys::OfTab(tab.action.name());
                                        control.relative().child(letters)
                                    })
                                    .child(
                                        // Padding lives inside the button's clipped content so the
                                        // active line can stretch into it.
                                        div().px(metrics::CONTROL_PAD).child(
                                            div()
                                                .relative()
                                                .text_size(metrics::text(cx))
                                                .line_height(relative(1.))
                                                .text_color(match tab.is_passing {
                                                    true => p.accent_ink,
                                                    false => p.ink,
                                                })
                                                .when(active, |label| {
                                                    label.font_weight(FontWeight::MEDIUM).child(
                                                        active_line(self.hovered == Some(tab.id)),
                                                    )
                                                })
                                                .when(hovered, |label| {
                                                    label.child(underline(
                                                        rgb(0xb3b3b3).into(),
                                                        "ribbon-tab-hover-line",
                                                    ))
                                                })
                                                .child(tab.label),
                                        ),
                                    ),
                            )
                    })),
            )
            .when(fit < count, |row| {
                let label = tr("ribbon-more");
                row.child(dropdown(
                    button("ribbon-tabs-more", p, cx)
                        .size(metrics::control_small(cx))
                        .flex_shrink_0()
                        .p(Pixels::ZERO)
                        .tooltip(label.clone())
                        .accessibility_label(label)
                        .child(icon(regular::MORE_HORIZONTAL, metrics::RIBBON_ICON, p.ink)),
                    "ribbon-tabs-more",
                    Anchor::TopRight,
                    cx,
                    move |menu, _, _| {
                        overflow_tabs
                            .iter()
                            .fold(menu, |menu, (label, action, selected)| {
                                menu.menu_with_check(label.clone(), *selected, action.boxed_clone())
                            })
                    },
                ))
            })
            .child(page_controls(self.controls, cx))
            .child(ribbon_keys::mouse_watch());
        header(
            ("ribbon", "ribbon-card"),
            tr("ribbon-controls"),
            self.ends,
            tabs,
            self.row,
        )
        .into_any_element()
    }
}

/// The controls at the end of the first row over a page. Where there is no room for all, those at
/// the right stay: the others wrap to a line that does not show. The empty one keeps the first line
/// where not even the last of them has room.
pub fn page_controls(controls: Vec<AnyElement>, cx: &App) -> Div {
    let height = metrics::control(cx);
    let place = move |control| {
        div()
            .flex()
            .flex_none()
            .h(height)
            .items_center()
            .child(control)
    };
    div()
        .flex()
        .flex_row_reverse()
        .flex_wrap()
        .content_start()
        .h(height)
        .min_w(Pixels::ZERO)
        .overflow_hidden()
        .gap(metrics::S8)
        .text_size(metrics::text_small(cx))
        .child(div().flex_none().h(height).ml(-metrics::S8))
        .children(controls.into_iter().rev().map(place))
}

/// The buttons at the ends of the ribbon, always in the same place: the Agent and what opens the
/// panels at the left, and what folds the ribbon and opens the panels at the right.
#[derive(Default)]
pub struct Ends {
    pub left: Option<AnyElement>,
    pub right: Option<AnyElement>,
}

/// The buttons of an end, one over the other: level with the names and with the tools. In one row
/// they stand beside each other, and the first one stays at the edge, where it was.
pub fn ribbon_end(
    side: SidebarSide,
    buttons: impl IntoIterator<Item = Button>,
    in_a_row: bool,
    p: Palette,
) -> AnyElement {
    let place = |(index, button)| {
        div()
            .flex()
            .items_center()
            .map(|place| match in_a_row || index == 0 {
                true => place.h(metrics::RIBBON_TABS_HEIGHT),
                false => place.flex_1().pb(metrics::S2),
            })
            .child(button)
    };
    let line = div()
        .flex_none()
        .w(metrics::SEPARATOR)
        .my(metrics::S6)
        .bg(p.border);
    div()
        .flex()
        .flex_none()
        .px(metrics::S4)
        .gap(metrics::S8)
        .when(side == SidebarSide::Right, |end| end.flex_row_reverse())
        .child(
            div()
                .flex()
                .map(|buttons| match (in_a_row, side) {
                    (false, _) => buttons.flex_col(),
                    (true, SidebarSide::Left) => buttons,
                    (true, SidebarSide::Right) => buttons.flex_row_reverse(),
                })
                .gap_x(metrics::S4)
                .children(buttons.into_iter().enumerate().map(place)),
        )
        .child(line)
        .into_any_element()
}

/// What is above a page, on the card that the window has there: its name or tabs, and below them its
/// tools.
pub fn header(
    (id, tools): (&'static str, &'static str),
    label: SharedString,
    ends: Ends,
    top: impl IntoElement,
    row: Option<RibbonRow>,
) -> impl IntoElement {
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(label.clone())
        .test_support()
        .flex()
        .flex_shrink_0()
        .m(metrics::S8)
        .mt(Pixels::ZERO)
        .pt(metrics::RIBBON_TOP)
        .children(ends.left)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(Pixels::ZERO)
                .child(
                    div()
                        .h(metrics::RIBBON_TABS_HEIGHT)
                        .px(metrics::S4)
                        .child(top),
                )
                .when_some(row, |card, row| {
                    card.child(
                        div()
                            .id(tools)
                            .role(Role::Toolbar)
                            .aria_label(label)
                            .test_support()
                            .mb(metrics::S2)
                            .child(row),
                    )
                }),
        )
        .children(ends.right)
}

/// How many tabs fit, the active one always among them.
fn visible_tab_count(widths: &[Pixels], active: Option<usize>, room: Pixels) -> usize {
    let width = |count: usize| {
        let extra = active.filter(|&active| active >= count);
        let front = if extra.is_some() { count - 1 } else { count };
        widths[..front].iter().sum::<Pixels>()
            + extra.map_or(Pixels::ZERO, |active| widths[active])
            + metrics::S4 * (count - 1)
    };
    (1..=widths.len())
        .rev()
        .find(|&count| width(count) <= room)
        .unwrap_or(1)
}

/// How many controls from the left keep their names, and how many of all are there, given the
/// widths by group with names and without.
fn fit(
    named: &[Vec<Pixels>],
    short: &[Vec<Pixels>],
    available: Pixels,
    more: Pixels,
) -> (usize, usize) {
    // What is between a control and the one before it is part of its width.
    let flat = |groups: &[Vec<Pixels>]| -> Vec<Pixels> {
        let mut widths = Vec::new();
        for group in groups {
            for (index, &width) in group.iter().enumerate() {
                let gap = match index {
                    _ if widths.is_empty() => Pixels::ZERO,
                    0 => metrics::RIBBON_GROUP_GAP,
                    _ => metrics::S2,
                };
                widths.push(gap + width);
            }
        }
        widths
    };
    let (named, short) = (flat(named), flat(short));
    let count = named.len();
    let mut used: Pixels = named.iter().copied().sum();
    for names in (0..=count).rev() {
        if used <= available {
            return (names, count);
        }
        if names > 0 {
            used += short[names - 1] - named[names - 1];
        }
    }
    for shown in (0..count).rev() {
        used -= short[shown];
        if used + more <= available {
            return (0, shown);
        }
    }
    (0, 0)
}

/// What the menu of a row has after so many controls of its groups.
pub fn after<T>(groups: &[impl AsRef<[T]>], mut shown: usize) -> Vec<&[T]> {
    let mut rest = Vec::new();
    for group in groups {
        let group = group.as_ref();
        let skipped = shown.min(group.len());
        shown -= skipped;
        if skipped < group.len() {
            rest.push(&group[skipped..]);
        }
    }
    rest
}

/// A row of control groups. The first are the most used: where it is narrow, names go from the
/// right, and then what does not fit goes in a menu.
pub struct RibbonRow {
    pub id: usize,
    pub groups: ControlGroups,
    /// Of the controls, by group: by them they have their letters.
    pub ids: Vec<Vec<&'static str>>,
    pub overflow_menu: OverflowMenu,
    /// The menus that letters open, unless another row shows them.
    pub menu: Option<MenuOf>,
    pub palette: Palette,
}

/// The controls by group. If true, those with an icon come without their names.
pub type ControlGroups = Box<dyn Fn(bool, &App) -> Vec<Vec<AnyElement>>>;

/// Adds what comes after so many controls.
type OverflowMenu = Rc<dyn Fn(usize, PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

pub struct RowFrame {
    controls: Vec<AnyElement>,
    dividers: Vec<Bounds<Pixels>>,
}

impl Element for RibbonRow {
    type RequestLayoutState = ();
    type PrepaintState = RowFrame;

    fn id(&self) -> Option<ElementId> {
        Some(("ribbon-row", self.id).into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.height = metrics::RIBBON_CARD.into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> RowFrame {
        let p = self.palette;
        let measure = size(
            AvailableSpace::MaxContent,
            AvailableSpace::Definite(metrics::control_small(cx)),
        );
        let mut lay_out = |is_short: bool| {
            let mut groups: Vec<Vec<_>> = (self.groups)(is_short, cx);
            let widths: Vec<Vec<_>> = groups
                .iter_mut()
                .map(|group| {
                    let width = |control: &mut AnyElement| {
                        control.layout_as_root(measure, window, cx).width
                    };
                    group.iter_mut().map(width).collect()
                })
                .collect();
            (groups, widths)
        };
        let available = bounds.size.width - 2. * metrics::CONTROL_PAD;
        let (named, widths) = lay_out(false);
        let count = widths.iter().map(Vec::len).sum();
        let is_whole = fit(&widths, &widths, available, Pixels::ZERO) == (count, count);
        let (short, short_widths) = match is_whole {
            true => (Vec::new(), Vec::new()),
            false => lay_out(true),
        };
        let more = |cx: &App| {
            let label = tr("ribbon-more");
            button(ribbon_keys::MORE, p, cx)
                .size(metrics::control_small(cx))
                .p(Pixels::ZERO)
                .child(icon(regular::MORE_HORIZONTAL, metrics::RIBBON_ICON, p.ink))
                .tooltip(label.clone())
                .accessibility_label(label)
        };
        let more_width = more(cx)
            .into_any_element()
            .layout_as_root(measure, window, cx)
            .width;
        let (names, visible) = match is_whole {
            true => (count, count),
            false => fit(&widths, &short_widths, available, more_width),
        };
        let group_starts = widths
            .iter()
            .map(|group| (0..group.len()).map(|index| index == 0));
        let starts: Vec<_> = group_starts.flatten().collect();
        let with_widths = |groups: Vec<Vec<AnyElement>>, widths: Vec<Vec<Pixels>>| {
            groups
                .into_iter()
                .flatten()
                .zip(widths.into_iter().flatten())
        };
        let controls = with_widths(named, widths)
            .take(names)
            .chain(with_widths(short, short_widths).skip(names))
            .take(visible);
        let mut x = bounds.left() + metrics::CONTROL_PAD;
        let middle = bounds.top() + metrics::RIBBON_CARD / 2.;
        let y = middle - metrics::control_small(cx) / 2.;
        let mut dividers = Vec::new();
        let mut elements = Vec::new();
        let mut ids = self.ids.concat();
        ids.truncate(visible);
        let mut places = Vec::new();
        for ((mut element, width), starts_group) in controls.zip(starts) {
            if starts_group && !elements.is_empty() {
                dividers.push(Bounds::new(
                    point(x + metrics::S6, middle - metrics::DIVIDER.height / 2.),
                    metrics::DIVIDER,
                ));
                x += metrics::RIBBON_GROUP_GAP;
            } else if !elements.is_empty() {
                x += metrics::S2;
            }
            let height = element.layout_as_root(measure, window, cx).height;
            let origin = point(x, middle - height / 2.);
            element.prepaint_at(origin, window, cx);
            places.push(Bounds::new(origin, size(width, height)));
            x += width;
            elements.push(element);
        }
        if visible < count {
            // Close an open overflow when resizing or editing changes its controls.
            let cutoff = ElementId::from(("overflow-cutoff", visible));
            let id = ElementId::from((cutoff, after(&self.ids, visible).concat().join(",")));
            let overflow_menu = self.overflow_menu.clone();
            let mut overflow = div()
                .id(id)
                .child(dropdown(
                    more(cx),
                    ribbon_keys::MORE,
                    Anchor::TopRight,
                    cx,
                    move |menu, window, cx| overflow_menu(visible, menu, window, cx),
                ))
                .into_any_element();
            let origin = point(bounds.right() - metrics::CONTROL_PAD - more_width, y);
            overflow.prepaint_as_root(origin, measure, window, cx);
            ids.push(ribbon_keys::MORE);
            places.push(Bounds::new(
                origin,
                size(more_width, metrics::control_small(cx)),
            ));
            elements.push(overflow);
        }
        for (id, place) in ids.iter().zip(&places) {
            let Some(mut letters) = ribbon_keys::of_control(id, window, cx) else {
                continue;
            };
            let width = letters.layout_as_root(measure, window, cx).width;
            let origin = point(place.center().x - width / 2., place.bottom() - metrics::S6);
            letters.prepaint_at(origin, window, cx);
            elements.push(letters);
        }
        let place = |id: &str| {
            let at = ids.iter().position(|own| *own == id)?;
            places.get(at).copied()
        };
        let menu = self.menu.clone().and_then(|own| {
            ribbon_keys::note_more(visible < count, window, cx);
            let more = self.overflow_menu.clone();
            let build: MenuOf = Rc::new(move |keys, menu, window, cx| match keys {
                ribbon_keys::MORE => more(visible, menu, window, cx),
                _ => own(keys, menu, window, cx),
            });
            ribbon_keys::menu(bounds, place, &build, window, cx)
        });
        if let Some(mut menu) = menu {
            menu.prepaint_as_root(bounds.origin, measure, window, cx);
            elements.push(menu);
        }
        RowFrame {
            controls: elements,
            dividers,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        frame: &mut RowFrame,
        window: &mut Window,
        cx: &mut App,
    ) {
        for &divider in &frame.dividers {
            window.paint_quad(fill(divider, self.palette.border));
        }
        for element in &mut frame.controls {
            element.paint(window, cx);
        }
    }
}

pub fn dropdown(
    control: Button,
    _id: &'static str,
    anchor: Anchor,
    _cx: &App,
    build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
) -> AnyElement {
    #[cfg(debug_assertions)]
    if _cx
        .try_global::<CaptureMenu>()
        .is_some_and(|menu| menu.0 == _id)
    {
        use gpui_kit::component::popover::Popover;
        return Popover::new(_id)
            .appearance(false)
            .overlay_closable(false)
            .anchor(anchor)
            .open(true)
            .trigger(control.menu_trigger())
            .content(move |_, window, cx| {
                PopupMenu::build(window, cx, |menu, window, cx| build(menu, window, cx))
            })
            .into_any_element();
    }
    control
        .menu_trigger()
        .dropdown_menu_with_anchor(anchor, move |menu, window, cx| {
            build(tall_menu(menu, window), window, cx)
        })
        .into_any_element()
}

#[cfg(debug_assertions)]
pub struct CaptureMenu(pub &'static str);

#[cfg(debug_assertions)]
impl Global for CaptureMenu {}

#[cfg(test)]
mod tests {
    use super::{after, fit, visible_tab_count};
    use gpui_kit::Pixels;

    #[test]
    fn names_go_before_controls_and_both_from_the_right() {
        let widths = |groups: &[&[f32]]| -> Vec<Vec<Pixels>> {
            let group = |group: &&[f32]| group.iter().copied().map(Pixels::from).collect();
            groups.iter().map(group).collect()
        };
        // 100 + 2 + 80, a gap of 12, and 60. The one in the middle has no icon.
        let named = widths(&[&[100., 80.], &[60.]]);
        let short = widths(&[&[24., 80.], &[24.]]);
        let at = |room: f32| fit(&named, &short, Pixels::from(room), Pixels::from(24.));
        assert_eq!(at(254.), (3, 3));
        assert_eq!(at(253.), (2, 3));
        assert_eq!(at(217.), (0, 3));
        assert_eq!(at(142.), (0, 3));
        assert_eq!(at(141.), (0, 2));
        assert_eq!(at(129.), (0, 1));
        assert_eq!(at(0.), (0, 0));
        assert_eq!(fit(&[], &[], Pixels::ZERO, Pixels::ZERO), (0, 0));

        let groups = [vec![1, 2], vec![3], vec![4, 5]];
        assert_eq!(after(&groups, 1), [&[2][..], &[3], &[4, 5]]);
        assert_eq!(after(&groups, 3), [&[4, 5]]);
        assert!(after(&groups, 5).is_empty());
    }

    #[test]
    fn the_active_tab_always_has_a_place() {
        let widths = [40., 50., 60., 70.].map(Pixels::from);
        let fits = |active, room: f32| visible_tab_count(&widths, active, Pixels::from(room));
        // All four take 220 and three gaps of 4.
        assert_eq!(fits(Some(0), 232.), 4);
        assert_eq!(fits(Some(0), 231.), 3);
        // The last one instead of the third.
        assert_eq!(fits(Some(3), 168.), 3);
        assert_eq!(fits(Some(3), 167.), 2);
        assert_eq!(fits(Some(3), 113.), 1);
        assert_eq!(fits(Some(3), 0.), 1);
        assert_eq!(fits(None, 94.), 2);
        assert_eq!(visible_tab_count(&[], None, Pixels::ZERO), 1);
    }
}
