//! The title bar: an app's tabs beside the window controls.
use std::rc::Rc;

use fluent_bundle::FluentArgs;

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        menu::{DropdownMenu, PopupMenuItem},
    },
    prelude::*,
    *,
};

use crate::{
    icons::regular,
    interaction::floating_surface,
    l10n::{tr, tr_args},
    metrics,
    palette::Palette,
    widgets::{CommandIcon, MenuTrigger as _, button, icon, picture, tooltip},
};

#[cfg(target_os = "windows")]
use crate::l10n::key;

type Handler<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;
type MoveHandler<T> = Rc<dyn Fn(T, T, &mut Window, &mut App)>;

/// Makes the list of everything that a file has, which can close itself.
pub type Contents = Rc<dyn Fn(CloseContents, &mut Window, &mut App) -> Option<OpenContents>>;
pub type CloseContents = Rc<dyn Fn(&mut Window, &mut App)>;

/// The list of everything that a file has, while it is open.
#[derive(Clone)]
pub struct OpenContents {
    pub list: AnyView,
    pub focus: FocusHandle,
}

/// A tab element as [`TitleTab::wrap`] receives it.
pub type TabElement = base::ObservedElement<Stateful<Div>>;

pub struct TitleTab<T> {
    pub id: T,
    /// Element IDs of the tab and its close button, stable for tests.
    pub element: ElementId,
    pub close: ElementId,
    pub title: SharedString,
    pub tooltip: SharedString,
    /// Unsaved changes: the close button shows a dot until hovered.
    pub dirty: bool,
    /// The icon that it has in the Explorer.
    pub sign: CommandIcon,
    /// Small marks before the title, such as Track Changes.
    pub badges: Vec<&'static str>,
    /// The file that it is a part of, where files with parts of the same names are open.
    pub file: Option<SharedString>,
    /// What its name is written in while it is renamed.
    pub rename: Option<AnyElement>,
    /// Everything that its file has, to open from here.
    pub contents: Option<Contents>,
    /// The tab can be dragged onto, and receive, another draggable tab.
    pub draggable: bool,
    /// Wraps the finished tab, for example in a context menu.
    pub wrap: Option<Box<dyn FnOnce(TabElement) -> AnyElement>>,
}

pub struct TitleBar<T> {
    /// The menu of the app, at the far left. Windows only.
    pub menu: Option<AnyElement>,
    pub app: AppTitle,
    pub tabs: Vec<TitleTab<T>>,
    pub active: Option<T>,
    /// Buttons before the tabs, such as Back and Forward.
    pub leading: Vec<AnyElement>,
    /// How wide the pane at the left is, also while it is closed. The tabs are of what is beside it.
    pub pane: Pixels,
    /// The colour of the open tab, that of what is below it.
    pub open: Hsla,
    /// Where the card below the tabs starts, if there is one.
    pub card: Option<Pixels>,
    /// Buttons after the tabs, such as New.
    pub trailing: Vec<AnyElement>,
    /// The button for a newer version, at the end of the bar.
    pub update: Option<AnyElement>,
    /// The action a tab's close button stands for, shown in its tooltip.
    pub close_action: Box<dyn Action>,
    pub on_activate: Handler<T>,
    pub on_close: Handler<T>,
    /// A tab that is double-clicked stays.
    pub on_double_click: Handler<T>,
    /// A draggable tab dropped on another: (dragged, target).
    pub on_move: MoveHandler<T>,
}

/// On macOS a title bar moves the window by itself.
pub(crate) fn moves_window<E: InteractiveElement>(strip: E) -> E {
    if !cfg!(target_os = "macos") {
        return strip;
    }
    strip.on_mouse_down(MouseButton::Left, |event, window, _| {
        if event.click_count == 2 {
            window.zoom_window();
        } else {
            window.start_window_move();
        }
    })
}

/// The name of an app, and its icon.
pub struct AppTitle {
    pub name: SharedString,
    pub glyph: &'static str,
}

impl AppTitle {
    /// The icon at the start of the title bar on Windows, over the icons of the
    /// panels. On macOS the window controls are there.
    fn sign(&self, p: Palette, cx: &App) -> Div {
        let sign = self.drawn(metrics::APP_SIGN, p, cx);
        let place = div().flex().flex_shrink_0().items_center().justify_center();
        place.w(metrics::RAIL).h(metrics::TAB_HEIGHT).child(sign)
    }

    fn drawn(&self, side: Pixels, p: Palette, cx: &App) -> AnyElement {
        let (glyph, ink) = (self.glyph, p.ink);
        picture(CommandIcon { glyph, ink }, side, cx)
    }

    /// The name, with the icon before it on macOS. Its width is what the tabs have to leave.
    fn named(&self, p: Palette, window: &Window, cx: &App) -> (Div, Pixels) {
        let mut font = font(cx.theme().font_family.clone());
        font.weight = FontWeight::SEMIBOLD;
        let size = metrics::text(cx);
        let run = TextRun {
            len: self.name.len(),
            font,
            color: p.title_ink,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = window.text_system();
        let text = text.shape_line(self.name.clone(), size, &[run], None);
        let sign = cfg!(target_os = "macos").then(|| self.drawn(metrics::ICON, p, cx));
        let before = match sign {
            Some(_) => metrics::ICON + metrics::ICON_GAP,
            None => Pixels::ZERO,
        };
        let width = before + text.width.ceil();
        let title = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .w(width + metrics::S12)
            .h(metrics::TAB_HEIGHT)
            .gap(metrics::ICON_GAP)
            .text_size(size)
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .children(sign)
            .child(div().id("app-name").test_support().child(self.name.clone()));
        (title, width + metrics::S12)
    }
}

/// What curves outwards at the foot of the open tab, so that it runs into what is below it: on both
/// of its sides, or only at the right where the left one goes on straight.
/// `reach` is how far below the bar that is.
fn tab_feet(color: Hsla, is_joined: bool, reach: Pixels) -> impl IntoElement {
    let feet = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let below = point(bounds.left(), bounds.bottom() - reach);
            window.paint_quad(fill(
                Bounds::from_corners(below, bounds.bottom_right()),
                color,
            ));
            let radius = metrics::TAB_RADIUS;
            let bottom = bounds.bottom();
            let feet = [(bounds.right(), 1.), (bounds.left(), -1.)];
            for (edge, out) in feet.into_iter().take(if is_joined { 1 } else { 2 }) {
                // A little of it is under the tab, so that no line shows between them.
                let inside = edge - metrics::SEPARATOR * out;
                let mut foot = PathBuilder::fill();
                foot.move_to(point(inside, bottom - radius));
                foot.line_to(point(edge, bottom - radius));
                foot.curve_to(point(edge + radius * out, bottom), point(edge, bottom));
                foot.line_to(point(inside, bottom));
                foot.close();
                if let Ok(foot) = foot.build() {
                    window.paint_path(foot, color);
                }
            }
        },
    );
    feet.absolute().inset(Pixels::ZERO).bottom(-reach)
}

/// A button styled for the title bar.
pub fn title_button(id: impl Into<ElementId>, p: Palette, cx: &App) -> Button {
    button(id, p, cx).custom(
        ButtonCustomVariant::new(cx)
            .foreground(p.title_ink)
            .hover(p.title_hover)
            .active(p.title_hover),
    )
}

/// A compact title-bar button for an action with an icon.
pub fn title_action(
    id: impl Into<ElementId>,
    label: SharedString,
    glyph: &'static str,
    action: Box<dyn Action>,
    enabled: bool,
    p: Palette,
    cx: &App,
) -> Button {
    title_button(id, p, cx)
        .size(metrics::control_small(cx))
        .p(Pixels::ZERO)
        .accessibility_label(label.clone())
        .tooltip_with_action(label, &*action, None)
        .child(icon(
            glyph,
            metrics::ICON,
            p.title_ink.opacity(if enabled { 1. } else { 0.4 }),
        ))
        .disabled(!enabled)
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}

/// The arrow in a tab, and the list of everything in its file, which opens right below the tab
/// and is as wide.
#[derive(IntoElement)]
struct TabContents {
    id: ElementId,
    arrow: Button,
    contents: Contents,
    left: Pixels,
    width: Pixels,
    /// The colour of the tab.
    ground: Hsla,
    p: Palette,
}

impl RenderOnce for TabContents {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| None::<OpenContents>);
        let open = state.read(cx).clone();
        let before = window.use_keyed_state("before", cx, |_, _| None::<FocusHandle>);
        let close: CloseContents = {
            let (state, before) = (state.downgrade(), before.clone());
            Rc::new(move |window, cx| {
                let Some(open) = state
                    .update(cx, |state, cx| {
                        cx.notify();
                        state.take()
                    })
                    .ok()
                    .flatten()
                else {
                    return;
                };
                let before = before.update(cx, |before, _| before.take());
                if let Some(before) = before
                    && open.focus.contains_focused(window, cx)
                {
                    before.focus(window, cx);
                }
            })
        };
        let toggle = {
            let (contents, close) = (self.contents, close.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                // The press that closes it is not one that opens it.
                if state.read(cx).is_some() {
                    return;
                }
                let Some(open) = contents(close.clone(), window, cx) else {
                    return;
                };
                let focused = window.focused(cx);
                before.update(cx, |before, _| *before = focused);
                open.focus.focus(window, cx);
                state.update(cx, |state, cx| {
                    *state = Some(open);
                    cx.notify();
                });
            })
        };
        let press = toggle.clone();
        let mini = metrics::control_mini();
        let height = window.viewport_size().height - metrics::BAR - metrics::S16;
        div()
            .relative()
            .flex_shrink_0()
            .font_weight(FontWeight::NORMAL)
            .child(
                div()
                    // The list opens, and the tab is not clicked.
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        press(window, cx);
                    })
                    .child(
                        self.arrow
                            .when(open.is_none(), |arrow| arrow.tooltip(tr("tab-contents")))
                            .on_click(move |event, window, cx| {
                                if matches!(event, ClickEvent::Keyboard(_)) {
                                    toggle(window, cx);
                                }
                            }),
                    ),
            )
            .children(open.map(|open| {
                let list = floating_surface(self.p)
                    .bg(self.ground)
                    .id("tab-contents-list")
                    .test_support()
                    .occlude()
                    .cursor_default()
                    .flex()
                    .flex_col()
                    .w(self.width)
                    .max_h(height)
                    .text_color(self.p.ink)
                    // Nothing in it is a press on the tab.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(open.list);
                div()
                    .absolute()
                    .left(-self.left)
                    .top((metrics::TAB_HEIGHT + mini) / 2. + metrics::S2)
                    .child(
                        deferred(
                            anchored()
                                .snap_to_window_with_margin(metrics::S8)
                                .child(list),
                        )
                        .with_priority(base::POPUP_PRIORITY),
                    )
            }))
    }
}

#[derive(Clone)]
struct TabDrag<T> {
    id: T,
    title: SharedString,
    p: Palette,
}

impl<T: 'static> Render for TabDrag<T> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(metrics::S12)
            .py(metrics::S4)
            .rounded(metrics::RADIUS)
            .bg(self.p.accent)
            .text_color(white())
            .text_size(metrics::text_small(cx))
            .child(self.title.clone())
    }
}

impl<T: Copy + PartialEq + 'static> TitleBar<T> {
    /// The bar, and whether the open tab and the card below it are one at their left edge.
    pub fn render(self, p: Palette, window: &Window, cx: &App) -> (impl IntoElement, bool) {
        let Self {
            menu,
            app,
            tabs,
            active,
            leading,
            pane,
            open,
            card,
            trailing,
            update,
            close_action,
            on_activate,
            on_close,
            on_double_click,
            on_move,
        } = self;
        let (name, name_width) = app.named(p, window, cx);
        // The window controls are at the left on macOS and at the right on Windows.
        #[cfg(target_os = "windows")]
        let (lead_width, trailing_controls) = (
            metrics::RAIL + metrics::APP_MENU_WIDTH,
            metrics::CAPTION_BUTTON_WIDTH * 3.0,
        );
        #[cfg(not(target_os = "windows"))]
        let (lead_width, trailing_controls) = (metrics::TRAFFIC_LIGHTS_WIDTH, Pixels::ZERO);
        let before_tabs = lead_width
            + name_width
            + metrics::control_small(cx) * leading.len() as f32
            + metrics::S6;
        let start = before_tabs.max(pane + metrics::S8);
        let gap = start - before_tabs;
        let reach = card.map_or(Pixels::ZERO, |_| metrics::RIBBON_GAP);
        // The leading and trailing buttons, and the overflow menu.
        let update_width = match update {
            Some(_) => metrics::TITLE_UPDATE_WIDTH + metrics::S8,
            None => Pixels::ZERO,
        };
        let buttons = (leading.len() + trailing.len() + 1) as f32;
        let budget = (window.viewport_size().width
            - lead_width
            - name_width
            - trailing_controls
            - update_width
            - metrics::control_small(cx) * buttons
            - metrics::S6
            - gap
            - metrics::TAB_ACTION_RESERVE)
            .max(metrics::TAB_MIN_WIDTH);
        let capacity = ((budget / metrics::TAB_MIN_WIDTH) as usize).max(1);
        let overflow = tabs.len() > capacity;
        let count = tabs.len();
        let active_index = tabs
            .iter()
            .position(|tab| Some(tab.id) == active)
            .unwrap_or_default();
        let first = active_index
            .saturating_sub(capacity - 1)
            .min(count.saturating_sub(capacity));
        let is_joined =
            card == Some(start) && tabs.get(first).is_some_and(|tab| Some(tab.id) == active);
        let width = (budget / count.min(capacity).max(1) as f32).min(metrics::TAB_MAX_WIDTH);
        let stop_drag = |_: &MouseDownEvent, _: &mut Window, cx: &mut App| cx.stop_propagation();
        let overflow_items: Vec<_> = if overflow {
            tabs.iter()
                .map(|tab| {
                    let title = match &tab.file {
                        Some(file) => format!("{} · {file}", tab.title).into(),
                        None => tab.title.clone(),
                    };
                    (tab.id, title, Some(tab.id) == active)
                })
                .collect()
        } else {
            Vec::new()
        };
        let next_active: Vec<bool> = (0..count)
            .map(|index| tabs.get(index + 1).map(|tab| tab.id) == active && active.is_some())
            .collect();

        let strip = div()
            .id("titlebar")
            .role(Role::Group)
            .aria_label(tr("window-title-bar"))
            .flex()
            .items_end()
            .h(metrics::BAR)
            .flex_shrink_0()
            .relative()
            .bg(p.title)
            // What the page lies on, behind the open tab where it reaches down to the card.
            .children(card.map(|card| {
                div()
                    .absolute()
                    .left(card - metrics::S8)
                    .right(Pixels::ZERO)
                    .bottom(-reach)
                    .h(reach)
                    .bg(p.surround)
            }))
            .text_color(p.title_ink)
            .map(moves_window)
            .map(|strip| match cfg!(target_os = "macos") {
                true => strip.pl(lead_width),
                false => strip.child(app.sign(p, cx)),
            })
            .children(menu)
            .child(name)
            .child(
                div()
                    .flex()
                    .h(metrics::TAB_HEIGHT)
                    .pr(metrics::S6)
                    .mr(gap)
                    .items_center()
                    .flex_shrink_0()
                    .on_mouse_down(MouseButton::Left, stop_drag)
                    .children(leading),
            )
            .child(
                div()
                    .id("document-tabs")
                    .test_support()
                    .role(Role::TabList)
                    .aria_label(tr("document-tabs"))
                    .flex()
                    .items_end()
                    .children(tabs.into_iter().enumerate().skip(first).take(capacity).map(
                        |(position, tab)| {
                            let index = position - first;
                            let is_active = Some(tab.id) == active;
                            let id = tab.id;
                            let mut args = FluentArgs::new();
                            args.set("title", tab.title.as_ref());
                            let close_id = tab.close.to_string();
                            let close = title_button(tab.close, p, cx)
                                .accessibility_id(close_id)
                                .size(metrics::control_mini())
                                .p(Pixels::ZERO)
                                .flex_shrink_0()
                                .tooltip_with_action(tr("close-tab"), &*close_action, None)
                                .accessibility_label(tr_args("close-document-tab", &args))
                                .child(if tab.dirty {
                                    div()
                                        .size(metrics::S8)
                                        .rounded(metrics::RADIUS_FULL)
                                        .bg(if is_active { p.accent_ink } else { p.title_ink })
                                        .into_any_element()
                                } else {
                                    icon(
                                        regular::DISMISS,
                                        metrics::SMALL_ICON,
                                        if is_active { p.ink } else { p.title_ink },
                                    )
                                    .into_any_element()
                                })
                                .on_click({
                                    let on_close = on_close.clone();
                                    move |_, window, cx| {
                                        cx.stop_propagation();
                                        on_close(id, window, cx);
                                    }
                                });
                            // Over the open tab they have the colours of the page.
                            let on_page = ButtonCustomVariant::new(cx)
                                .foreground(p.ink)
                                .hover(p.ink.opacity(0.1))
                                .active(p.ink.opacity(0.1));
                            let badge_ink = if is_active { p.muted } else { p.title_ink };
                            let group = SharedString::from(format!("title-tab-{position}"));
                            let contents = tab.contents.map(|contents| TabContents {
                                id: ("tab-contents", position).into(),
                                contents,
                                // From the left edge of the tab to the arrow.
                                left: width - (metrics::S4 + metrics::control_mini()) * 2.,
                                width,
                                ground: open,
                                p,
                                arrow: title_button(("tab-contents", position), p, cx)
                                    .size(metrics::control_mini())
                                    .p(Pixels::ZERO)
                                    .when(is_active, |button| button.custom(on_page))
                                    .accessibility_label(tr("tab-contents"))
                                    .child(icon(
                                        regular::CHEVRON_DOWN,
                                        metrics::SMALL_ICON,
                                        badge_ink,
                                    )),
                            });
                            let mut sign = tab.sign;
                            if !is_active {
                                // A colour icon keeps its own.
                                sign.ink = p.title_ink;
                            }
                            let tooltip_label = tab.tooltip;
                            let element = div()
                                .id(tab.element)
                                .group(group)
                                .role(Role::Tab)
                                .test_support()
                                .aria_label(tab.title.clone())
                                .aria_selected(is_active)
                                .aria_position_in_set(position + 1)
                                .aria_size_of_set(count)
                                .when(tab.dirty, |tab| tab.aria_description(tr("unsaved-tab")))
                                .focusable()
                                .tab_stop(true)
                                .w_full()
                                .flex()
                                .items_center()
                                .gap(metrics::S4)
                                .text_size(metrics::text_small(cx))
                                .cursor_pointer()
                                .when(is_active, |tab| {
                                    tab.h_full()
                                        .pl(metrics::S12)
                                        .pr(metrics::S4)
                                        .rounded_t(metrics::TAB_RADIUS)
                                        .bg(open)
                                        .text_color(p.ink)
                                })
                                .relative()
                                // Clear of the open tab beside it and of its feet. What is in
                                // it stands where it does in an open tab.
                                .when(!is_active, |tab| {
                                    tab.h(metrics::TAB_HEIGHT - metrics::S6)
                                        .mx(metrics::S2)
                                        .pl(metrics::S12 - metrics::S2)
                                        .pr(metrics::S2)
                                        .rounded(metrics::RADIUS)
                                        .hover(move |tab| tab.bg(p.title_hover))
                                })
                                .on_mouse_down(MouseButton::Left, stop_drag)
                                .on_mouse_down(MouseButton::Middle, {
                                    let on_close = on_close.clone();
                                    move |_, window, cx| {
                                        cx.stop_propagation();
                                        on_close(id, window, cx);
                                    }
                                })
                                .on_a11y_action(AccessibleAction::Click, {
                                    let on_activate = on_activate.clone();
                                    move |_, window, cx| on_activate(id, window, cx)
                                })
                                .on_click({
                                    let on_activate = on_activate.clone();
                                    let on_double_click = on_double_click.clone();
                                    move |event, window, cx| {
                                        on_activate(id, window, cx);
                                        if event.click_count() == 2 {
                                            on_double_click(id, window, cx);
                                        }
                                    }
                                })
                                .when(tab.draggable, |element| {
                                    let drag = TabDrag {
                                        id,
                                        title: tab.title.clone(),
                                        p,
                                    };
                                    let on_move = on_move.clone();
                                    element
                                        .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                                        .on_drop(move |drag: &TabDrag<T>, window, cx| {
                                            on_move(drag.id, id, window, cx)
                                        })
                                })
                                .child(crate::explorer::tree_icon(sign.glyph, sign.ink))
                                .children(
                                    tab.badges
                                        .into_iter()
                                        .map(|badge| icon(badge, metrics::ICON, badge_ink)),
                                )
                                .child(match tab.rename {
                                    Some(rename) => rename,
                                    None => div()
                                        .id("title")
                                        .flex()
                                        .flex_1()
                                        .h_full()
                                        .items_center()
                                        .min_w(Pixels::ZERO)
                                        .gap(metrics::S4)
                                        .tooltip(move |window, cx| {
                                            tooltip(tooltip_label.clone(), cx).build(window, cx)
                                        })
                                        .child(
                                            div()
                                                .min_w(Pixels::ZERO)
                                                .truncate()
                                                // Not on the tab, whose menu would have it too.
                                                .when(is_active, |title| {
                                                    title.font_weight(FontWeight::SEMIBOLD)
                                                })
                                                .child(tab.title),
                                        )
                                        .children(tab.file.map(|file| {
                                            div()
                                                .min_w(Pixels::ZERO)
                                                .truncate()
                                                .font_weight(FontWeight::NORMAL)
                                                .text_color(badge_ink)
                                                .child(format!("· {file}"))
                                        }))
                                        .into_any_element(),
                                })
                                .children(contents)
                                .child(close.when(is_active, |close| close.custom(on_page)));
                            let element = match tab.wrap {
                                Some(wrap) => wrap(element),
                                None => element.into_any_element(),
                            };
                            div()
                                .relative()
                                .flex()
                                .items_center()
                                .w(width)
                                .h(metrics::TAB_HEIGHT)
                                .when(index > 0, |row| row.ml(metrics::SEPARATOR))
                                .when(is_active, |row| row.child(tab_feet(open, is_joined, reach)))
                                .child(element)
                                .when(
                                    !is_active && !next_active[position] && position + 1 < count,
                                    |row| {
                                        row.child(
                                            div()
                                                .absolute()
                                                .right(-metrics::SEPARATOR)
                                                .h(metrics::DIVIDER.height)
                                                .w(metrics::DIVIDER.width)
                                                .bg(p.title_ink.opacity(0.18)),
                                        )
                                    },
                                )
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .h(metrics::TAB_HEIGHT)
                    .items_center()
                    .ml(metrics::S4)
                    .on_mouse_down(MouseButton::Left, stop_drag)
                    .children(trailing)
                    .when(overflow, |row| {
                        row.child(
                            title_button("open-tabs", p, cx)
                                .size(metrics::control_small(cx))
                                .p(Pixels::ZERO)
                                .accessibility_label(tr("open-tabs"))
                                .tooltip(tr("open-tabs"))
                                .child(icon(
                                    regular::CHEVRON_DOWN,
                                    metrics::SMALL_ICON,
                                    p.title_ink,
                                ))
                                .menu_trigger()
                                .dropdown_menu(move |menu, _, _| {
                                    overflow_items.iter().fold(
                                        menu.scrollable(true),
                                        |menu, (id, title, selected)| {
                                            let id = *id;
                                            let on_activate = on_activate.clone();
                                            menu.item(
                                                PopupMenuItem::new(title.clone())
                                                    .checked(*selected)
                                                    .on_click(move |_, window, cx| {
                                                        on_activate(id, window, cx)
                                                    }),
                                            )
                                        },
                                    )
                                }),
                        )
                    }),
            )
            .child(
                div()
                    .h_full()
                    .flex_1()
                    .window_control_area(WindowControlArea::Drag),
            )
            .children(update.map(|update| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(metrics::TAB_HEIGHT)
                    .items_center()
                    .justify_end()
                    .pr(metrics::S8)
                    .on_mouse_down(MouseButton::Left, stop_drag)
                    .child(update)
            }));

        #[cfg(target_os = "windows")]
        let strip = strip.child(caption_buttons(window, p));
        (strip.test_support(), is_joined)
    }
}

#[cfg(target_os = "windows")]
fn caption_buttons(window: &Window, p: Palette) -> Div {
    let control = |id, label, glyph, area, hover, activate: fn(&mut Window)| {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(tr(label))
            .on_a11y_action(AccessibleAction::Click, move |_, window, _| {
                activate(window)
            })
            .w(metrics::CAPTION_BUTTON_WIDTH)
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .window_control_area(area)
            .hover(move |style| style.bg(hover))
            .tooltip(move |window, cx| tooltip(tr(label), cx).build(window, cx))
            .child(icon(glyph, metrics::CAPTION_ICON, p.title_ink))
    };
    let supported = window.window_controls();
    let (label, glyph) = if window.is_maximized() {
        (key("restore"), regular::WINDOW_MULTIPLE)
    } else {
        (key("maximize"), regular::SQUARE)
    };
    div()
        .flex()
        .h_full()
        .flex_shrink_0()
        .when(supported.minimize, |buttons| {
            buttons.child(control(
                "caption-min",
                key("minimize"),
                regular::SUBTRACT,
                WindowControlArea::Min,
                p.title_hover,
                |window| window.minimize_window(),
            ))
        })
        .when(supported.maximize, |buttons| {
            buttons.child(control(
                "caption-max",
                label,
                glyph,
                WindowControlArea::Max,
                p.title_hover,
                |window| window.zoom_window(),
            ))
        })
        .child(control(
            "caption-close",
            key("close-window"),
            regular::DISMISS,
            WindowControlArea::Close,
            rgb(0xc42b1c).into(),
            request_caption_close,
        ))
}

#[cfg(target_os = "windows")]
fn request_caption_close(window: &mut Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

    if let Ok(handle) = window.window_handle()
        && let RawWindowHandle::Win32(handle) = handle.as_raw()
    {
        // Queue the normal native close request so the app's unsaved-work
        // handler runs after the current accessibility callback returns.
        unsafe { PostMessageW(handle.hwnd.get() as _, WM_CLOSE, 0, 0) };
    }
}
