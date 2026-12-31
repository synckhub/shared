//! A list over the window to look for something in and choose it: a command, a
//! file, a place in the document. The app says what is in it.
use gpui_kit::{
    component::input::{InputEvent, InputState},
    prelude::*,
    *,
};

use crate::{
    metrics,
    palette::Palette,
    picker::{self, OverlayFrame, PickerRow, PickerView, fuzzy_score},
};

const SHOWN: usize = 100;

#[derive(Clone)]
pub struct PickItem<T> {
    pub id: ElementId,
    pub label: SharedString,
    pub hint: Option<SharedString>,
    /// Other words that find it, after its name.
    pub words: SharedString,
    pub value: T,
}

/// Makes an item of what someone wrote, for what no list can have.
type Typed<T> = Box<dyn Fn(&str) -> Option<PickItem<T>>>;

struct Pick<T> {
    title: SharedString,
    input: Entity<InputState>,
    items: Vec<PickItem<T>>,
    typed: Option<Typed<T>>,
    loading: bool,
    selected: usize,
    scroll: ScrollHandle,
    _input: Subscription,
}

pub struct QuickPick<T> {
    pick: Option<Pick<T>>,
    focus: FocusHandle,
    return_focus: Option<WeakFocusHandle>,
}

impl<T> QuickPick<T> {
    pub fn new(cx: &App) -> Self {
        Self {
            pick: None,
            focus: cx.focus_handle(),
            return_focus: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.pick.is_some()
    }
}

pub trait PickWorkspace: Sized + 'static {
    type Value: Clone + 'static;

    fn quick_pick(&self) -> &QuickPick<Self::Value>;
    fn quick_pick_mut(&mut self) -> &mut QuickPick<Self::Value>;
    fn picked(&mut self, value: Self::Value, window: &mut Window, cx: &mut Context<Self>);
}

pub fn open<W: PickWorkspace>(
    workspace: &mut W,
    title: SharedString,
    items: Vec<PickItem<W::Value>>,
    loading: bool,
    typed: Option<Typed<W::Value>>,
    window: &mut Window,
    cx: &mut Context<W>,
) -> EntityId {
    let input = cx.new(|cx| InputState::new(window, cx));
    let events = cx.subscribe_in(
        &input,
        window,
        |workspace, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => confirm(workspace, window, cx),
            InputEvent::Change => {
                if let Some(pick) = &mut workspace.quick_pick_mut().pick {
                    pick.selected = 0;
                    pick.scroll.set_offset(Point::default());
                    cx.notify();
                }
            }
            _ => {}
        },
    );
    let focused = window.focused(cx).map(|focus| focus.downgrade());
    let state = workspace.quick_pick_mut();
    if state.pick.is_none() {
        state.return_focus = focused;
    }
    state.pick = Some(Pick {
        title,
        input: input.clone(),
        items,
        typed,
        loading,
        selected: 0,
        scroll: ScrollHandle::new(),
        _input: events,
    });
    input.read(cx).focus_handle(cx).focus(window, cx);
    cx.notify();
    input.entity_id()
}

/// The rest of the list, if the one it is for is still open.
pub fn loaded<W: PickWorkspace>(
    workspace: &mut W,
    of: EntityId,
    items: Vec<PickItem<W::Value>>,
    cx: &mut Context<W>,
) {
    if let Some(pick) = &mut workspace.quick_pick_mut().pick
        && pick.input.entity_id() == of
    {
        pick.items = items;
        pick.loading = false;
        cx.notify();
    }
}

fn dismiss<W: PickWorkspace>(workspace: &mut W, window: &mut Window, cx: &mut Context<W>) {
    let state = workspace.quick_pick_mut();
    state.pick = None;
    let focus = state.return_focus.take();
    if let Some(focus) = focus.and_then(|focus| focus.upgrade()) {
        focus.focus(window, cx);
    }
    cx.notify();
}

fn found<T: Clone>(pick: &Pick<T>, cx: &App) -> Vec<PickItem<T>> {
    let written = pick.input.read(cx).value();
    let query = written.to_lowercase();
    let mut matches: Vec<_> = pick
        .items
        .iter()
        .filter_map(|item| {
            let score = fuzzy_score(&query, &item.label.to_lowercase()).or_else(|| {
                fuzzy_score(&query, &item.words.to_lowercase()).map(|score| score + 100)
            })?;
            Some((score, item))
        })
        .collect();
    matches.sort_by_key(|(score, _)| *score);
    let typed = pick.typed.as_ref().and_then(|typed| typed(&written));
    typed
        .into_iter()
        .chain(matches.into_iter().map(|(_, item)| item.clone()))
        .take(SHOWN)
        .collect()
}

fn choose<W: PickWorkspace>(
    workspace: &mut W,
    index: usize,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    let Some(pick) = &workspace.quick_pick().pick else {
        return;
    };
    if let Some(item) = found(pick, cx).into_iter().nth(index) {
        dismiss(workspace, window, cx);
        workspace.picked(item.value, window, cx);
    }
}

fn confirm<W: PickWorkspace>(workspace: &mut W, window: &mut Window, cx: &mut Context<W>) {
    if let Some(pick) = &workspace.quick_pick().pick {
        let selected = pick.selected;
        choose(workspace, selected, window, cx);
    }
}

fn step<W: PickWorkspace>(workspace: &mut W, down: bool, cx: &mut Context<W>) {
    let Some(pick) = &workspace.quick_pick().pick else {
        return;
    };
    let count = found(pick, cx).len();
    if let Some(pick) = &mut workspace.quick_pick_mut().pick
        && count > 0
    {
        let step = if down { 1 } else { count - 1 };
        pick.selected = (pick.selected + step) % count;
        pick.scroll.scroll_to_item(pick.selected);
        cx.notify();
    }
}

pub fn overlay<W: PickWorkspace>(workspace: &W, p: Palette, cx: &Context<W>) -> Option<AnyElement> {
    let state = workspace.quick_pick();
    let pick = state.pick.as_ref()?;
    let items = found(pick, cx);
    let empty = picker::empty_message(pick.loading, items.is_empty());
    let rows: Vec<_> = items
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let choose = cx.listener(move |workspace, _: &(), window, cx| {
                choose(workspace, index, window, cx);
            });
            PickerRow {
                id: item.id,
                symbol: None,
                label: item.label,
                hint: item.hint,
                selected: index == pick.selected,
                choose: Box::new(move |window, cx| choose(&(), window, cx)),
            }
        })
        .collect();
    let content = PickerView {
        title: pick.title.clone(),
        input: &pick.input,
        scroll: &pick.scroll,
        empty,
    }
    .render(rows, p, cx)
    .into_any_element();
    let frame = OverlayFrame {
        title: pick.title.clone(),
        anchored: true,
        width: metrics::DIALOG_M,
        focus: &state.focus,
        content,
    };
    Some(
        picker::overlay(
            frame,
            p,
            cx.listener(|workspace, _, window, cx| dismiss(workspace, window, cx)),
            cx.listener(|workspace, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => dismiss(workspace, window, cx),
                    "up" | "down" => step(workspace, event.keystroke.key == "down", cx),
                    _ => return,
                }
                cx.stop_propagation();
                window.prevent_default();
            }),
        )
        .into_any_element(),
    )
}
