//! The side and place of every panel, which the user can change by dragging
//! its icon.
use fluent_bundle::FluentArgs;
use gpui_kit::{
    component::{
        Disableable,
        button::Button,
        menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    },
    prelude::*,
    *,
};
use serde::{Deserialize, Serialize};

use super::{Columns, SidebarSide, rail};
use crate::{
    icons::regular,
    l10n::{tr, tr_args},
    metrics,
    palette::Palette,
    settings_view::{Page, Row, SettingsWorkspace, group, named},
    widgets::{ButtonLabel as _, button, icon, menu_icon_slot},
};

pub trait MovablePanel: Copy + PartialEq + 'static {
    /// Where the panels of each side stand until the user moves them. Every
    /// panel but `APART` is in exactly one of the two.
    const LEFT: &'static [Self];
    const RIGHT: &'static [Self];
    /// The one with a column of its own, before the others at the left.
    const APART: Option<Self> = None;

    /// A name for the program, not for the user.
    fn name(self) -> &'static str;
    fn label(self) -> SharedString;
    fn glyph(self) -> &'static str;
}

/// Every panel is on exactly one side, and a side without panels is closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    from = "Stored<T>",
    bound(deserialize = "T: MovablePanel + Deserialize<'de>")
)]
pub struct Arrangement<T> {
    left: Side<T>,
    right: Side<T>,
    /// Whether the panel with a column of its own is open.
    apart: bool,
    /// What was open at the left when all of it was closed at once: a panel of
    /// the side, and the one with a column of its own.
    closed: Option<(bool, bool)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Side<T> {
    panels: Vec<T>,
    /// The panel a side shows, or shows again when it opens.
    shown: Option<T>,
    open: bool,
}

/// The arrangement as the settings file has it, where anything may be missing
/// or repeated.
#[derive(Deserialize)]
#[serde(default, bound(deserialize = "T: Deserialize<'de>"))]
struct Stored<T> {
    left: StoredSide<T>,
    right: StoredSide<T>,
    apart: bool,
    closed: Option<(bool, bool)>,
}

#[derive(Deserialize)]
#[serde(default, bound(deserialize = "T: Deserialize<'de>"))]
struct StoredSide<T> {
    panels: Vec<T>,
    shown: Option<T>,
    open: Option<bool>,
}

impl<T> Default for Stored<T> {
    fn default() -> Self {
        Self {
            left: StoredSide::default(),
            right: StoredSide::default(),
            apart: false,
            closed: None,
        }
    }
}

impl<T> Default for StoredSide<T> {
    fn default() -> Self {
        Self {
            panels: Vec::new(),
            shown: None,
            open: None,
        }
    }
}

impl<T: MovablePanel> From<Stored<T>> for Arrangement<T> {
    fn from(stored: Stored<T>) -> Self {
        let mut placed = Vec::new();
        let [mut left, mut right] = [stored.left.panels, stored.right.panels].map(|mut panels| {
            panels.retain(|panel| {
                let has_side = T::LEFT.contains(panel) || T::RIGHT.contains(panel);
                let first = has_side && !placed.contains(panel);
                if first {
                    placed.push(*panel);
                }
                first
            });
            panels
        });
        let missing = |home: &[T]| -> Vec<T> {
            home.iter()
                .copied()
                .filter(|panel| !placed.contains(panel))
                .collect()
        };
        left.extend(missing(T::LEFT));
        right.extend(missing(T::RIGHT));
        let side = |panels: Vec<T>, shown: Option<T>, open: bool| {
            let shown = shown.filter(|&panel| panels.contains(&panel));
            let shown = shown.or(panels.first().copied());
            Side {
                open: open && shown.is_some(),
                shown,
                panels,
            }
        };
        Self {
            apart: stored.apart && T::APART.is_some(),
            closed: stored.closed,
            left: side(left, stored.left.shown, stored.left.open.unwrap_or(true)),
            right: side(
                right,
                stored.right.shown,
                stored.right.open.unwrap_or(false),
            ),
        }
    }
}

impl<T: MovablePanel> Default for Arrangement<T> {
    fn default() -> Self {
        Stored::default().into()
    }
}

impl<T: MovablePanel> Arrangement<T> {
    fn at(&self, side: SidebarSide) -> &Side<T> {
        match side {
            SidebarSide::Left => &self.left,
            SidebarSide::Right => &self.right,
        }
    }

    fn at_mut(&mut self, side: SidebarSide) -> &mut Side<T> {
        match side {
            SidebarSide::Left => &mut self.left,
            SidebarSide::Right => &mut self.right,
        }
    }

    pub fn panels(&self, side: SidebarSide) -> &[T] {
        &self.at(side).panels
    }

    pub fn side(&self, panel: T) -> SidebarSide {
        if self.is_apart(panel) || self.left.panels.contains(&panel) {
            SidebarSide::Left
        } else {
            SidebarSide::Right
        }
    }

    pub fn open(&self, side: SidebarSide) -> bool {
        self.at(side).open
    }

    /// Whether a side has a panel to open.
    pub fn can_open(&self, side: SidebarSide) -> bool {
        self.at(side).shown.is_some() || side == SidebarSide::Left && T::APART.is_some()
    }

    /// Whether a panel has a column of its own.
    pub fn is_apart(&self, panel: T) -> bool {
        T::APART == Some(panel)
    }

    pub fn columns(&self) -> Columns {
        Columns {
            left: self.left.open,
            right: self.right.open,
            apart: self.apart,
        }
    }

    /// The panel a side shows while it is open.
    pub fn shown(&self, side: SidebarSide) -> Option<T> {
        self.at(side).shown
    }

    pub fn visible(&self, panel: T) -> bool {
        if self.is_apart(panel) {
            return self.apart;
        }
        let side = self.at(self.side(panel));
        side.open && side.shown == Some(panel)
    }

    pub fn show(&mut self, panel: T) {
        self.closed = None;
        if self.is_apart(panel) {
            self.apart = true;
            return;
        }
        let side = self.side(panel);
        let side = self.at_mut(side);
        side.shown = Some(panel);
        side.open = true;
    }

    /// Closes all that is open at a side, or opens it again.
    pub fn toggle(&mut self, side: SidebarSide) {
        if side == SidebarSide::Right {
            self.right.open = !self.right.open && self.right.shown.is_some();
        } else if self.columns().at(side) {
            self.closed = Some((self.left.open, self.apart));
            (self.left.open, self.apart) = (false, false);
        } else {
            let (open, apart) = self.closed.take().unwrap_or((true, false));
            self.left.open = open && self.left.shown.is_some();
            self.apart = apart || !self.left.open && T::APART.is_some();
        }
    }

    pub fn hide(&mut self, panel: T) {
        self.closed = None;
        if self.is_apart(panel) {
            self.apart = false;
        } else if self.visible(panel) {
            let side = self.side(panel);
            self.at_mut(side).open = false;
        }
    }

    /// Moves a panel to the `gap`th space between the panels of a side,
    /// counted before the move. What the user saw stays in view, and a panel
    /// moved to a closed side opens it, so that it never seems lost.
    pub fn place(&mut self, panel: T, side: SidebarSide, gap: usize) {
        let from = self.side(panel);
        let visible = self.visible(panel);
        let source = self.at_mut(from);
        let index = source
            .panels
            .iter()
            .position(|&item| item == panel)
            .unwrap();
        source.panels.remove(index);
        if from == side {
            let gap = if gap > index { gap - 1 } else { gap };
            source.panels.insert(gap.min(source.panels.len()), panel);
            return;
        }
        if source.shown == Some(panel) {
            let (before, after) = source.panels.split_at(index);
            source.shown = after.first().or(before.last()).copied();
            source.open &= source.shown.is_some();
        }
        let target = self.at_mut(side);
        target.panels.insert(gap.min(target.panels.len()), panel);
        if visible || !target.open {
            target.shown = Some(panel);
            target.open = true;
        }
    }

    pub fn can_step(&self, panel: T, down: bool) -> bool {
        let panels = self.panels(self.side(panel));
        let edge = if down { panels.last() } else { panels.first() };
        edge != Some(&panel)
    }

    /// Moves a panel one place up or down its side.
    pub fn step(&mut self, panel: T, down: bool) {
        if !self.can_step(panel, down) {
            return;
        }
        let side = self.side(panel);
        let panels = self.panels(side);
        let index = panels.iter().position(|&item| item == panel).unwrap();
        self.place(panel, side, if down { index + 2 } else { index - 1 });
    }

    /// Puts every panel back in its first place, and keeps what is in view.
    pub fn reset_places(&mut self) {
        let apart = self.apart;
        let shown = [SidebarSide::Left, SidebarSide::Right]
            .map(|side| self.shown(side).filter(|_| self.open(side)));
        *self = Stored {
            left: StoredSide {
                open: Some(false),
                ..Default::default()
            },
            apart,
            ..Default::default()
        }
        .into();
        for panel in shown.into_iter().flatten() {
            self.show(panel);
        }
    }

    /// Whether the panels stand where they stood at first.
    pub fn has_first_places(&self) -> bool {
        self.left.panels == T::LEFT && self.right.panels == T::RIGHT
    }
}

/// A window whose settings hold the arrangement of its panels.
pub trait Arranged: SettingsWorkspace {
    type Panel: MovablePanel;

    fn arrangement(settings: &Self::Settings) -> &Arrangement<Self::Panel>;
    fn arrangement_mut(settings: &mut Self::Settings) -> &mut Arrangement<Self::Panel>;

    fn arrange(
        &mut self,
        change: impl FnOnce(&mut Arrangement<Self::Panel>),
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.change_settings(
            |settings| change(Self::arrangement_mut(settings)),
            window,
            cx,
        );
    }
}

fn arrangement<W: Arranged>(cx: &App) -> &Arrangement<W::Panel> {
    W::arrangement(cx.global::<W::Settings>())
}

/// A panel's icon while the user drags it.
#[derive(Clone)]
struct PanelDrag<T> {
    panel: T,
    p: Palette,
}

impl<T: MovablePanel> Render for PanelDrag<T> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(metrics::ICON_GAP)
            .px(metrics::S8)
            .py(metrics::S4)
            .rounded(metrics::RADIUS)
            .border(metrics::SEPARATOR)
            .border_color(self.p.border)
            .bg(self.p.paper)
            .shadow_md()
            .text_size(metrics::text_small(cx))
            .text_color(self.p.ink)
            .child(icon(self.panel.glyph(), metrics::ICON, self.p.ink))
            .child(self.panel.label())
    }
}

/// Lets a panel's icon land in a gap between the panels of a side.
fn landing<W: Arranged, E: InteractiveElement>(
    zone: E,
    side: SidebarSide,
    gap: usize,
    cx: &Context<W>,
) -> E {
    zone.on_drop(
        cx.listener(move |workspace, drag: &PanelDrag<W::Panel>, window, cx| {
            workspace.arrange(|panels| panels.place(drag.panel, side, gap), window, cx);
        }),
    )
}

/// The icons of a side. Each can be dragged up and down, or to the other side,
/// and offers the same moves in its context menu. Before those at the left is
/// the one with a column of its own, which stays there, and after them the
/// settings.
pub fn panel_rail<W: Arranged>(
    side: SidebarSide,
    // None for a panel that has nothing to do with what is in front.
    mut button: impl FnMut(W::Panel) -> Option<Button>,
    settings: Option<Button>,
    p: Palette,
    cx: &Context<W>,
) -> impl IntoElement {
    let panels = arrangement::<W>(cx).panels(side);
    let name = match side {
        SidebarSide::Left => "left",
        SidebarSide::Right => "right",
    };
    let line = move |after: bool| {
        move |style: StyleRefinement, _: &PanelDrag<W::Panel>, _: &mut Window, _: &mut App| {
            let style = style.border_color(p.accent_ink);
            if after {
                style.border_b(metrics::S2)
            } else {
                style.border_t(metrics::S2)
            }
        }
    };
    let apart = W::Panel::APART
        .filter(|_| side == SidebarSide::Left)
        .and_then(&mut button);
    rail(side, p)
        .child(
            div()
                .id(("panel-icons", side as usize))
                .flex()
                .flex_col()
                .w_full()
                .min_h(Pixels::ZERO)
                .overflow_y_scroll()
                .children(apart.map(|button| {
                    let place = div().flex().flex_shrink_0().justify_center();
                    place.py(metrics::S2).child(button)
                }))
                .children(panels.iter().enumerate().filter_map(|(index, &panel)| {
                    let button = button(panel)?;
                    let drag = PanelDrag { panel, p };
                    let icon = div()
                        .id(("panel-icon", index))
                        .test_support()
                        .relative()
                        .flex()
                        .flex_shrink_0()
                        .w_full()
                        .py(metrics::S2)
                        .justify_center()
                        .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                        .child(button)
                        .children([false, true].map(|after| {
                            let zone = div()
                                .id((
                                    ElementId::from(("panel-gap", index)),
                                    if after { "after" } else { "before" },
                                ))
                                .absolute()
                                .left(Pixels::ZERO)
                                .w_full()
                                .h(relative(0.5))
                                .map(|zone| {
                                    if after {
                                        zone.bottom(Pixels::ZERO)
                                    } else {
                                        zone.top(Pixels::ZERO)
                                    }
                                })
                                .drag_over(line(after));
                            landing(zone, side, index + usize::from(after), cx)
                        }))
                        .context_menu(place_menu(panel, side, p, cx));
                    Some(icon)
                })),
        )
        .child(landing(
            div()
                .id(SharedString::from(format!("{name}-rail-end")))
                .flex_1()
                .w_full()
                .drag_over(line(false)),
            side,
            panels.len(),
            cx,
        ))
        .children(settings)
}

/// Where a panel dragged over the edge of a window lands on a closed side.
pub fn closed_side<W: Arranged>(side: SidebarSide, p: Palette, cx: &Context<W>) -> AnyElement {
    let zone = div()
        .id(match side {
            SidebarSide::Left => "closed-left-sidebar",
            SidebarSide::Right => "closed-right-sidebar",
        })
        .absolute()
        .top(Pixels::ZERO)
        .h_full()
        .w(metrics::SIDEBAR_LANDING)
        .map(|zone| match side {
            SidebarSide::Left => zone.left(Pixels::ZERO),
            SidebarSide::Right => zone.right(Pixels::ZERO),
        });
    panel_landing(zone, side, p, cx).into_any_element()
}

/// Lets a panel land anywhere on a side, after the panels it has.
pub fn panel_landing<W: Arranged, E: InteractiveElement>(
    zone: E,
    side: SidebarSide,
    p: Palette,
    cx: &Context<W>,
) -> E {
    landing(
        zone.drag_over(move |style, _: &PanelDrag<W::Panel>, _, _| {
            style.bg(p.accent_ink.opacity(0.16))
        }),
        side,
        arrangement::<W>(cx).panels(side).len(),
        cx,
    )
}

fn place_menu<W: Arranged>(
    panel: W::Panel,
    side: SidebarSide,
    p: Palette,
    cx: &Context<W>,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    let workspace = cx.weak_entity();
    move |menu, _, cx| {
        let panels = arrangement::<W>(cx);
        let item = |label: SharedString,
                    glyph: Option<&'static str>,
                    enabled: bool,
                    change: fn(&mut Arrangement<W::Panel>, W::Panel)| {
            let workspace = workspace.clone();
            PopupMenuItem::new(label)
                .when_some(glyph, |item, glyph| {
                    item.icon(menu_icon_slot(icon(glyph, metrics::ICON, p.ink)))
                })
                .disabled(!enabled)
                .on_click(move |_, window, cx| {
                    workspace
                        .update(cx, |workspace, cx| {
                            workspace.arrange(|panels| change(panels, panel), window, cx)
                        })
                        .ok();
                })
        };
        menu.item(item(
            tr("panel-move-up"),
            Some(regular::ARROW_UP),
            panels.can_step(panel, false),
            |panels, panel| panels.step(panel, false),
        ))
        .item(item(
            tr("panel-move-down"),
            Some(regular::ARROW_DOWN),
            panels.can_step(panel, true),
            |panels, panel| panels.step(panel, true),
        ))
        .item(match side {
            SidebarSide::Left => item(
                tr("panel-move-right"),
                Some(regular::PANEL_RIGHT),
                true,
                switch_side,
            ),
            SidebarSide::Right => item(
                tr("panel-move-left"),
                Some(regular::PANEL_LEFT),
                true,
                switch_side,
            ),
        })
        .separator()
        .item(item(
            tr("panel-reset-places"),
            None,
            !panels.has_first_places(),
            |panels, _| panels.reset_places(),
        ))
    }
}

/// Moves a panel to the end of the other side.
pub fn switch_side<T: MovablePanel>(panels: &mut Arrangement<T>, panel: T) {
    let side = panels.side(panel).other();
    panels.place(panel, side, usize::MAX);
}

/// The settings page that moves panels without dragging them.
pub fn panels_page<W: Arranged>(p: Palette, cx: &Context<W>) -> Page<W::Settings> {
    let panels = arrangement::<W>(cx);
    let step = |panel: W::Panel, down: bool| {
        let mut args = FluentArgs::new();
        args.set("panel", panel.label().to_string());
        let (id, glyph, label) = if down {
            (
                "panel-down",
                regular::ARROW_DOWN,
                tr_args("panel-move-down-named", &args),
            )
        } else {
            (
                "panel-up",
                regular::ARROW_UP,
                tr_args("panel-move-up-named", &args),
            )
        };
        let possible = panels.can_step(panel, down);
        button((ElementId::from(id), panel.name()), p, cx)
            .size(metrics::control(cx))
            .p(Pixels::ZERO)
            .accessibility_label(label)
            .disabled(!possible)
            .when(!possible, |button| button.opacity(0.4))
            .child(icon(glyph, metrics::ICON, p.ink))
            .on_click(cx.listener(move |workspace, _, window, cx| {
                workspace.arrange(|panels| panels.step(panel, down), window, cx);
            }))
    };
    let side = |side: SidebarSide| {
        let (title, other) = match side {
            SidebarSide::Left => (tr("panels-left"), tr("panel-move-right")),
            SidebarSide::Right => (tr("panels-right"), tr("panel-move-left")),
        };
        let none = panels.panels(side).is_empty().then(|| {
            Row::text(named(
                "no-panels",
                tr("panels-none"),
                tr("panels-none-about"),
            ))
        });
        let rows = panels.panels(side).iter().map(|&panel| {
            Row::new(
                named(panel.name(), panel.label(), SharedString::default()),
                div()
                    .flex()
                    .items_center()
                    .gap(metrics::S4)
                    .child(step(panel, false))
                    .child(step(panel, true))
                    .child(
                        button((ElementId::from("panel-side"), panel.name()), p, cx)
                            .border(metrics::SEPARATOR)
                            .border_color(p.border)
                            .label_text(other.clone(), cx)
                            .on_click(cx.listener(move |workspace, _, window, cx| {
                                workspace.arrange(|panels| switch_side(panels, panel), window, cx);
                            })),
                    ),
            )
            .icon(panel.glyph())
        });
        group(title, rows.chain(none))
    };
    Page {
        key: "panels",
        title: tr("panels"),
        glyph: regular::PANEL_LEFT,
        groups: vec![
            group(
                tr("panels-places"),
                [Row::text(named(
                    "panels-drag",
                    tr("panels-drag"),
                    tr("panels-drag-about"),
                ))
                .reset(!panels.has_first_places(), |settings| {
                    W::arrangement_mut(settings).reset_places()
                })],
            ),
            side(SidebarSide::Left),
            side(SidebarSide::Right),
        ],
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::SharedString;
    use serde::{Deserialize, Serialize};

    use super::{
        Arrangement, MovablePanel,
        SidebarSide::{Left, Right},
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "kebab-case")]
    enum Item {
        Files,
        Search,
        Outline,
        Review,
        Agent,
    }
    use Item::*;

    impl MovablePanel for Item {
        const LEFT: &'static [Self] = &[Files, Search];
        const RIGHT: &'static [Self] = &[Outline, Review];
        const APART: Option<Self> = Some(Agent);

        fn name(self) -> &'static str {
            ""
        }

        fn label(self) -> SharedString {
            SharedString::default()
        }

        fn glyph(self) -> &'static str {
            ""
        }
    }

    fn stored(json: &str) -> Arrangement<Item> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_partial_or_repeated_arrangement_still_has_every_panel_once() {
        let first = Arrangement::<Item>::default();
        assert_eq!(stored("{}"), first);
        assert!(first.has_first_places() && first.visible(Files) && !first.open(Right));

        let moved = stored(
            r#"{"left":{"panels":["review","review"],"shown":"outline"},"right":{"panels":["review","files"],"open":true}}"#,
        );
        assert_eq!(moved.panels(Left), [Review, Search]);
        assert_eq!(moved.panels(Right), [Files, Outline]);
        assert!(moved.visible(Review) && moved.visible(Files));
        let text = serde_json::to_string(&moved).unwrap();
        assert_eq!(stored(&text), moved);
    }

    #[test]
    fn panels_move_within_a_side_by_the_gap_they_land_in() {
        for (gap, expected) in [
            (0, [Files, Search]),
            (1, [Files, Search]),
            (2, [Search, Files]),
            (9, [Search, Files]),
        ] {
            let mut panels = Arrangement::<Item>::default();
            panels.place(Files, Left, gap);
            assert_eq!(panels.panels(Left), expected);
            assert!(panels.visible(Files));
        }
        let mut panels = Arrangement::<Item>::default();
        panels.step(Files, false);
        assert_eq!(panels.panels(Left), [Files, Search]);
        panels.step(Files, true);
        assert_eq!(panels.panels(Left), [Search, Files]);
        panels.step(Files, true);
        assert_eq!(panels.panels(Left), [Search, Files]);
        panels.step(Files, false);
        assert_eq!(panels.panels(Left), [Files, Search]);
    }

    #[test]
    fn the_panel_at_the_edge_opens_without_the_others_and_stays_there() {
        // It is among no others, whatever the file says.
        let mut panels =
            stored(r#"{"left":{"panels":["agent","search"],"shown":"agent"},"apart":true}"#);
        assert_eq!(panels.panels(Left), [Search, Files]);
        assert!(panels.visible(Agent) && panels.visible(Search));
        assert_eq!(panels.side(Agent), Left);
        let text = serde_json::to_string(&panels).unwrap();
        assert_eq!(stored(&text), panels);
        panels.hide(Search);
        assert!(panels.visible(Agent) && !panels.open(Left));
        panels.reset_places();
        assert!(panels.has_first_places() && panels.visible(Agent));
        panels.hide(Agent);
        assert!(!panels.columns().apart);
        panels.show(Agent);
        assert!(panels.columns().apart);
        // The side closes at once, and opens as it was.
        panels.show(Files);
        for both in [true, false] {
            if !both {
                panels.hide(Files);
            }
            let open = panels.columns();
            assert_eq!((open.left, open.apart), (both, true));
            panels.toggle(Left);
            assert!(!panels.columns().at(Left));
            panels = stored(&serde_json::to_string(&panels).unwrap());
            panels.toggle(Left);
            assert_eq!(panels.columns(), open);
        }
    }

    #[test]
    fn a_moved_panel_stays_in_view_and_an_empty_side_closes() {
        let mut panels = Arrangement::<Item>::default();
        // The one in view stays in view; its neighbour takes its old place.
        panels.place(Files, Right, 1);
        assert_eq!(panels.panels(Right), [Outline, Files, Review]);
        assert!(panels.visible(Files) && panels.visible(Search));
        // One out of view does not take over an open side.
        panels.place(Review, Left, 0);
        assert!(panels.visible(Files) && panels.visible(Search));
        // The last panel leaves its side closed, and it stays closed.
        panels.place(Review, Right, 0);
        panels.place(Search, Right, 0);
        assert!(!panels.open(Left) && panels.shown(Left).is_none());
        panels.toggle(Left);
        assert!(!panels.open(Left));
        // A panel on a closed side opens it.
        panels.toggle(Right);
        panels.place(Outline, Left, 0);
        assert!(panels.visible(Outline) && !panels.open(Right));

        panels.reset_places();
        assert!(panels.has_first_places());
        assert!(panels.visible(Outline) && !panels.open(Left));
    }
}
