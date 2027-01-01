//! The letters of the ribbon: after Alt, or Option on a Mac, each tab shows what to type for it, and
//! then each of its controls. Who knows them types them without waiting to see them.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    component::{
        WindowExt as _,
        menu::{PopupMenu, PopupMenuItem},
    },
    prelude::*,
    *,
};

use crate::{metrics, palette::Palette, widgets::tall_menu};

/// The Alt that brought the window to the front with Alt+Tab is let go of in it.
const JUST_CAME: Duration = Duration::from_millis(300);

/// The menu with the controls that the row has no room for, by its id and by what opens it. What is
/// typed then goes on in the tab.
pub(crate) const MORE: &str = "ribbon-overflow";
const MORE_KEY: &str = ".";

/// What is done once all letters of a control are typed.
pub type Run = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct RibbonKey {
    /// In small letters, those of its tab first.
    pub keys: SharedString,
    /// Of the control: where its letters show.
    pub id: &'static str,
    /// Nothing while it is disabled, and then neither what has longer letters than it.
    pub does: Option<Does>,
}

/// Of a control that can be used now.
struct Key {
    keys: SharedString,
    id: &'static str,
    does: Does,
}

fn usable(all: Vec<RibbonKey>) -> Vec<Key> {
    let off: Vec<_> = all.iter().filter(|key| key.does.is_none()).collect();
    let off: Vec<_> = off.into_iter().map(|key| key.keys.clone()).collect();
    let on = all.into_iter().filter_map(|RibbonKey { keys, id, does }| {
        let is_off = off.iter().any(|off| keys.starts_with(&**off));
        does.filter(|_| !is_off).map(|does| Key { keys, id, does })
    });
    on.collect()
}

#[derive(Clone)]
pub enum Does {
    /// Opens a tab, unless it is in view anyway, whose controls then show theirs.
    Tab(Option<Rc<dyn Action>>),
    /// Opens the menu of the control.
    Menu,
    Run(Run),
}

impl Does {
    pub fn action(action: Box<dyn Action>) -> Self {
        Self::Run(Rc::new(move |window, cx| {
            window.dispatch_action(action.boxed_clone(), cx);
        }))
    }
}

/// Adds the items of the menu that these letters open.
pub type MenuOf = Rc<dyn Fn(&str, PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

#[derive(Default)]
struct RibbonKeys {
    on: Option<On>,
    /// The mouse did something while Alt was down, so letting go of it asks for nothing.
    is_spoiled: bool,
    came: Option<Instant>,
}

impl Global for RibbonKeys {}

/// While the letters show.
struct On {
    window: WindowId,
    keys: Vec<Key>,
    typed: String,
    /// The row has no room for all controls of the tab.
    has_more: Cell<bool>,
    menu: Option<OpenMenu>,
}

struct OpenMenu {
    keys: String,
    /// Its control, and before it that of the menu it was opened from.
    under: Vec<&'static str>,
    /// What had the focus before it.
    focus: Option<FocusHandle>,
    shown: Option<(Entity<PopupMenu>, Subscription)>,
    /// What only its items know how to do.
    items: RefCell<Vec<(String, Run)>>,
    grid: RefCell<Option<Grid>>,
    at: Cell<Option<usize>>,
}

/// Things beside one another in a menu, which the arrows go through.
struct Grid {
    columns: usize,
    count: usize,
    take: Rc<dyn Fn(usize, &mut Window, &mut App)>,
}

impl On {
    /// Of the tab that these letters are in.
    fn tab(&self, keys: &str) -> Option<&str> {
        let tabs = self.keys.iter();
        let tabs = tabs.filter(|key| matches!(key.does, Does::Tab(_)));
        let tabs = tabs.filter(|key| key.keys.len() < keys.len());
        tabs.map(|key| &*key.keys)
            .find(|tab| keys.starts_with(*tab))
    }

    fn opens_more(&self) -> bool {
        let mut tabs = self.keys.iter();
        let mut is_at = |key: &Key| matches!(key.does, Does::Tab(_)) && key.keys == self.typed;
        self.has_more.get() && self.menu.is_none() && tabs.any(|key| is_at(key))
    }

    /// What is still to type for the control, if its letters show now.
    fn rest(&self, id: &str) -> Option<SharedString> {
        if id == MORE {
            return self.opens_more().then(|| MORE_KEY.into());
        }
        let keys = self.keys.iter().filter(|key| {
            let is_in_reach = match key.does {
                Does::Tab(_) => true,
                _ => self
                    .tab(&key.keys)
                    .is_some_and(|tab| self.typed.starts_with(tab)),
            };
            key.id == id
                && is_in_reach
                && key.keys.len() > self.typed.len()
                && key.keys.starts_with(&self.typed)
        });
        // Some have others in a menu too.
        let key = keys.min_by_key(|key| key.keys.len())?;
        Some(key.keys[self.typed.len()..].to_uppercase().into())
    }

    /// What the next letter does, or that it is part of something, or that it is of nothing.
    fn next(&self, letter: &str) -> Option<Option<(&'static str, Does)>> {
        if letter == MORE_KEY && self.opens_more() {
            return Some(Some((MORE, Does::Menu)));
        }
        let typed = format!("{}{letter}", self.typed);
        if let Some(menu) = &self.menu {
            let items = menu.items.borrow();
            if let Some((_, run)) = items.iter().find(|(keys, _)| *keys == typed) {
                return Some(Some(("", Does::Run(run.clone()))));
            }
            if items.iter().any(|(keys, _)| keys.starts_with(&typed)) {
                return Some(None);
            }
        }
        if let Some(key) = self.keys.iter().find(|key| *key.keys == *typed) {
            return Some(Some((key.id, key.does.clone())));
        }
        let is_part = self.keys.iter().any(|key| key.keys.starts_with(&typed));
        is_part.then_some(None)
    }

    /// What was typed before the last tab or menu.
    fn back(&self) -> Option<String> {
        if self.typed.is_empty() {
            return None;
        }
        if self.menu.as_ref().is_some_and(|menu| menu.keys == MORE) {
            return Some(self.typed.clone());
        }
        let steps = self
            .keys
            .iter()
            .filter(|key| !matches!(key.does, Does::Run(_)) && key.keys.len() < self.typed.len());
        let steps = steps.filter(|key| self.typed.starts_with(&*key.keys));
        let last = steps.max_by_key(|key| key.keys.len());
        Some(last.map_or_else(String::new, |key| key.keys.to_string()))
    }
}

/// Listens for Alt and then for the letters that the view has now.
pub fn listen<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
    keys: impl Fn(&V, &Context<V>) -> Vec<RibbonKey> + 'static,
) -> [Subscription; 2] {
    cx.default_global::<RibbonKeys>();
    let (view, its) = (cx.weak_entity(), window.window_handle().window_id());
    let typed = cx.intercept_keystrokes(move |event, window, cx| {
        if window.window_handle().window_id() != its {
            return;
        }
        let Keystroke { key, modifiers, .. } = &event.keystroke;
        let only_alt = *modifiers == Modifiers::alt();
        let letter = (key.chars().count() == 1 && (only_alt || !modifiers.modified()))
            .then(|| key.to_lowercase());
        let is_alt = key == "alt" && !modifiers.modified();
        let is_spoiled = std::mem::take(&mut cx.global_mut::<RibbonKeys>().is_spoiled);
        if is_on(window, cx) {
            match key.as_str() {
                _ if is_alt => end(window, cx),
                "escape" => back(window, cx),
                _ if let Some(letter) = letter => press(&letter, window, cx),
                "up" | "down" | "left" | "right" | "enter" if in_grid(key, window, cx) => {}
                // An open menu has its own keys.
                _ if menu_is_open(cx) => return,
                _ => return end(window, cx),
            }
            return cx.stop_propagation();
        }
        // Alt with the letter of a tab is that tab, except on a Mac, where Option writes signs.
        let held = letter.filter(|_| only_alt && !cfg!(target_os = "macos"));
        if !is_alt && held.is_none() {
            return;
        }
        let just_came = cx.global::<RibbonKeys>().came;
        let just_came = just_came.is_some_and(|came| came.elapsed() < JUST_CAME);
        let is_in_menu = event
            .context_stack
            .iter()
            .any(|context| context.contains("PopupMenu"));
        if is_alt && (is_spoiled || just_came) || is_in_menu || window.has_active_dialog(cx) {
            return;
        }
        let keys = view.update(cx, |view, cx| keys(view, cx));
        let Some(keys) = keys.ok().filter(|keys| !keys.is_empty()) else {
            return;
        };
        let keys = usable(keys);
        let on = On {
            window: its,
            keys,
            typed: String::new(),
            has_more: Cell::default(),
            menu: None,
        };
        if held
            .as_ref()
            .is_some_and(|letter| on.next(letter).is_none())
        {
            return;
        }
        cx.global_mut::<RibbonKeys>().on = Some(on);
        if let Some(letter) = held {
            press(&letter, window, cx);
        }
        window.refresh();
        cx.stop_propagation();
    });
    let came = cx.observe_window_activation(window, |_, window, cx| {
        end(window, cx);
        cx.global_mut::<RibbonKeys>().came = window.is_window_active().then(Instant::now);
    });
    [typed, came]
}

/// Whether the letters show in this window.
pub fn is_on(window: &Window, cx: &App) -> bool {
    on(window, cx).is_some()
}

fn on<'a>(window: &Window, cx: &'a App) -> Option<&'a On> {
    let on = cx.try_global::<RibbonKeys>()?.on.as_ref()?;
    (on.window == window.window_handle().window_id()).then_some(on)
}

fn open_menu(cx: &App) -> Option<(&On, &OpenMenu)> {
    let on = cx.try_global::<RibbonKeys>()?.on.as_ref()?;
    Some((on, on.menu.as_ref()?))
}

fn menu_is_open(cx: &App) -> bool {
    open_menu(cx).is_some()
}

fn press(letter: &str, window: &mut Window, cx: &mut App) {
    let Some(next) = on(window, cx).and_then(|on| on.next(letter)) else {
        return;
    };
    match next {
        Some((_, Does::Run(run))) => {
            end(window, cx);
            return run(window, cx);
        }
        Some((_, Does::Tab(Some(action)))) => window.dispatch_action(action.boxed_clone(), cx),
        Some((id, Does::Menu)) => {
            let before = open_menu(cx).map(|(_, menu)| menu.under.clone());
            close_menu(window, cx);
            let focus = window.focused(cx);
            change(cx, |on| {
                on.menu = Some(OpenMenu {
                    keys: match id {
                        MORE => id.into(),
                        _ => format!("{}{letter}", on.typed),
                    },
                    under: before.into_iter().flatten().chain([id]).collect(),
                    focus,
                    shown: None,
                    items: RefCell::default(),
                    grid: RefCell::default(),
                    at: Cell::default(),
                });
            });
            if id == MORE {
                return window.refresh();
            }
        }
        // Its items say what is left to type.
        None => change(cx, |on| {
            if let Some(menu) = on.menu.as_mut().filter(|menu| menu.keys == MORE) {
                menu.shown = None;
            }
        }),
        Some((_, Does::Tab(None))) => {}
    }
    change(cx, |on| on.typed.push_str(letter));
    window.refresh();
}

fn change(cx: &mut App, change: impl FnOnce(&mut On)) {
    if let Some(on) = &mut cx.global_mut::<RibbonKeys>().on {
        change(on);
    }
}

/// Esc goes back a step: out of a menu, then out of the tab, then the letters go.
fn back(window: &mut Window, cx: &mut App) {
    let Some(before) = on(window, cx).and_then(On::back) else {
        return end(window, cx);
    };
    close_menu(window, cx);
    change(cx, |on| on.typed = before);
    window.refresh();
}

fn end(window: &mut Window, cx: &mut App) {
    if is_on(window, cx) {
        close_menu(window, cx);
        cx.global_mut::<RibbonKeys>().on = None;
        window.refresh();
    }
}

fn close_menu(window: &mut Window, cx: &mut App) {
    let mut menu = None;
    change(cx, |on| menu = on.menu.take());
    if let Some(focus) = menu.and_then(|menu| menu.focus) {
        focus.focus(window, cx);
    }
}

/// Whether the key was for what stands beside one another in the open menu.
fn in_grid(key: &str, window: &mut Window, cx: &mut App) -> bool {
    let Some((_, menu)) = open_menu(cx) else {
        return false;
    };
    let chosen = {
        let grid = menu.grid.borrow();
        let Some(grid) = &*grid else {
            return false;
        };
        let at = menu.at.get();
        if key != "enter" {
            let Some(next) = grid.step(at, key) else {
                return false;
            };
            menu.at.set(Some(next));
            None
        } else if at.is_none() {
            return false;
        } else {
            at.zip(Some(grid.take.clone()))
        }
    };
    match chosen {
        None => window.refresh(),
        Some((at, take)) => {
            end(window, cx);
            take(at, window, cx);
        }
    }
    true
}

impl Grid {
    /// Where an arrow goes: the first one to the first thing, and left of the first column out of
    /// it.
    fn step(&self, at: Option<usize>, arrow: &str) -> Option<usize> {
        let Some(at) = at else {
            return Some(0);
        };
        let next = match arrow {
            "left" if at % self.columns == 0 => return None,
            "left" => at - 1,
            "right" => at + 1,
            "up" => at.saturating_sub(self.columns),
            _ => at + self.columns,
        };
        let is_there = next < self.count && (arrow != "up" || at >= self.columns);
        Some(if is_there { next } else { at })
    }
}

/// Lets the arrows go through the things of a menu that stand beside one another. Says which one
/// they are at.
pub fn grid(
    columns: usize,
    count: usize,
    take: Rc<dyn Fn(usize, &mut Window, &mut App)>,
    cx: &App,
) -> Option<usize> {
    let (_, menu) = open_menu(cx)?;
    *menu.grid.borrow_mut() = Some(Grid {
        columns,
        count,
        take,
    });
    menu.at.get()
}

/// The name of a menu in a menu, with what is still to type for it.
pub fn menu_label(id: &str, name: SharedString, cx: &App) -> SharedString {
    match open_menu(cx).and_then(|(on, _)| on.rest(id)) {
        Some(rest) => format!("{name} ({rest})").into(),
        None => name,
    }
}

/// The item of a command, with what is still to type for it in a menu that the letters opened.
pub fn item(id: &str, item: PopupMenuItem, cx: &App) -> PopupMenuItem {
    match open_menu(cx).and_then(|(on, _)| on.rest(id)) {
        Some(rest) => lettered(item, rest),
        None => item,
    }
}

/// An item that is no command, with its letters in the menu.
pub fn own_item(keys: &str, item: PopupMenuItem, cx: &App) -> PopupMenuItem {
    let Some((on, menu)) = open_menu(cx) else {
        return item;
    };
    let handler = match &item {
        PopupMenuItem::Item { handler, .. } | PopupMenuItem::ElementItem { handler, .. } => {
            handler.clone()
        }
        _ => None,
    };
    let Some(handler) = handler else {
        return item;
    };
    let run: Run = Rc::new(move |window, cx| handler(&ClickEvent::default(), window, cx));
    let all = format!("{}{keys}", on.typed);
    menu.items.borrow_mut().push((all, run));
    lettered(item, keys.to_uppercase().into())
}

fn lettered(item: PopupMenuItem, keys: SharedString) -> PopupMenuItem {
    type Inner = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;
    let (icon, name, disabled, checked, action, handler, inner): (_, _, _, _, _, _, Inner) =
        match item {
            PopupMenuItem::Item {
                icon,
                label,
                disabled,
                checked,
                action,
                handler,
                ..
            } => {
                let name = Some(label.clone());
                let inner = move |_: &mut Window, cx: &mut App| {
                    let label = div().text_size(metrics::text(cx)).child(label.clone());
                    label.into_any_element()
                };
                let inner = Box::new(inner);
                (icon, name, disabled, checked, action, handler, inner)
            }
            PopupMenuItem::ElementItem {
                icon,
                accessibility_label,
                disabled,
                checked,
                action,
                render,
                handler,
            } => (
                icon,
                accessibility_label,
                disabled,
                checked,
                action,
                handler,
                render,
            ),
            other => return other,
        };
    PopupMenuItem::ElementItem {
        icon,
        accessibility_label: name,
        disabled,
        checked,
        action,
        handler,
        render: Box::new(move |window, cx| {
            div()
                .flex()
                .flex_1()
                .items_center()
                .gap(metrics::S24)
                .child(div().flex().flex_1().child(inner(window, cx)))
                .child(label(keys.clone(), cx))
                .into_any_element()
        }),
    }
}

/// As Fluent has them: what is light is dark here, and the other way round.
fn label(keys: SharedString, cx: &App) -> Div {
    let p = Palette::interface(cx);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(metrics::S16)
        .min_w(metrics::S16)
        .px(metrics::S3)
        .rounded(metrics::S2)
        .bg(p.ink)
        .text_color(p.paper)
        .text_size(metrics::SIGN_TEXT)
        .line_height(relative(1.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(keys)
}

/// The letters of a control of the ribbon, if they show now.
pub(crate) fn of_control(id: &str, window: &Window, cx: &App) -> Option<AnyElement> {
    let on = on(window, cx).filter(|on| on.menu.is_none())?;
    let label = label(on.rest(id)?, cx).shadow_md();
    Some(deferred(label).into_any_element())
}

/// The letters of a tab, on its lower edge.
#[derive(IntoElement)]
pub struct OfTab(pub &'static str);

impl RenderOnce for OfTab {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(-metrics::S6)
            .flex()
            .justify_center()
            .children(of_control(self.0, window, cx))
    }
}

/// Tells when the mouse is used: the letters go, and an Alt that is down was for that.
pub(crate) fn mouse_watch() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|event: &MouseDownEvent, phase, window, cx| {
                if phase.capture() {
                    spoil(event.modifiers, cx);
                    if !menu_is_open(cx) {
                        end(window, cx);
                    }
                }
            });
            window.on_mouse_event(|event: &ScrollEvent, phase, _, cx| {
                if phase.capture() {
                    spoil(event.modifiers, cx);
                }
            });
        },
    )
    .absolute()
}

fn spoil(modifiers: Modifiers, cx: &mut App) {
    if modifiers.alt && cx.has_global::<RibbonKeys>() {
        cx.global_mut::<RibbonKeys>().is_spoiled = true;
    }
}

/// Says whether the row has no room for all controls.
pub(crate) fn note_more(has_more: bool, window: &Window, cx: &App) {
    if let Some(on) = on(window, cx) {
        on.has_more.set(has_more);
    }
}

/// The menu that the letters opened, below its control or the one with those that have no room, or
/// at the start of the row.
pub(crate) fn menu(
    row: Bounds<Pixels>,
    of: impl Fn(&str) -> Option<Bounds<Pixels>>,
    build: &MenuOf,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let menu = on(window, cx)?.menu.as_ref()?;
    // Only what shows now takes the arrows.
    menu.grid.take();
    let under = menu.under.clone();
    let shown = menu.shown.as_ref().map(|(shown, _)| shown.clone());
    let (keys, focus) = (menu.keys.clone(), menu.focus.clone());
    let shown = shown.unwrap_or_else(|| {
        let build = build.clone();
        let popup = PopupMenu::build(window, cx, move |menu, window, cx| {
            let menu = tall_menu(menu, window);
            // Where its commands go, and the focus once it is gone.
            let menu = match focus {
                Some(focus) => menu.action_context(focus),
                None => menu,
            };
            build(&keys, menu, window, cx)
        });
        popup.focus_handle(cx).focus(window, cx);
        let gone = window.subscribe(&popup, cx, |_, _: &DismissEvent, window, cx| {
            cx.global_mut::<RibbonKeys>().on = None;
            window.refresh();
        });
        let kept = (popup.clone(), gone);
        change(cx, |on| {
            if let Some(menu) = &mut on.menu {
                menu.shown = Some(kept);
            }
        });
        popup
    });
    let control = under.iter().rev().find_map(|id| of(id));
    let place = control.or_else(|| of(MORE)).unwrap_or(row).bottom_left();
    let menu = anchored()
        .position(place + point(Pixels::ZERO, metrics::S4))
        .snap_to_window_with_margin(metrics::S8)
        .child(div().occlude().child(shown));
    Some(deferred(menu).with_priority(1).into_any_element())
}
