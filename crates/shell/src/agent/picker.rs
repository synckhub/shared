//! One place to choose the assistant, its model, how hard it thinks and how
//! fast it answers.
use std::rc::Rc;

use gpui_kit::{
    base::{PopoverState, ScrollBounce},
    component::{
        Selectable as _,
        input::{InputEvent, InputState},
        kbd::Kbd,
        popover::Popover,
    },
    prelude::*,
    *,
};

use super::{Choice, Connection, Handler, Level, Model, On, Provider, ProviderUi as _};
use crate::{
    icons::regular,
    l10n::{key, tr},
    metrics,
    palette::{CommandFamily, Palette},
    widgets::{ButtonLabel as _, MenuTrigger as _, button, icon, input, tooltip},
};

const ID: &str = "agent-model";

/// A provider's part of the picker.
struct Program {
    provider: Provider,
    /// None until the program has said what it offers.
    models: Option<Vec<Model>>,
    choice: Choice,
}

impl Program {
    fn model(&self) -> Option<&Model> {
        self.choice.model(self.models.as_ref()?)
    }

    /// The choice as `change` leaves it, of what the program offers.
    fn with(&self, change: impl FnOnce(&mut Choice)) -> Choice {
        let mut choice = self.choice.clone();
        change(&mut choice);
        choice.offered(self.models.as_deref().unwrap_or_default())
    }

    /// The effort it takes, chosen or its own.
    fn effort(&self) -> Option<&Level> {
        let model = self.model()?;
        let used = self.choice.effort.as_ref().or(model.effort.as_ref())?;
        model.efforts.iter().find(|level| level.id == *used)
    }
}

struct Offer {
    programs: Vec<Program>,
    used: Provider,
    on_choice: On<(Provider, Choice)>,
    on_set_up: Handler,
}

/// A model in the list. A program that names none has a row of its own.
struct Row<'a> {
    program: &'a Program,
    model: Option<&'a Model>,
}

impl Row<'_> {
    fn name(&self) -> SharedString {
        self.model.map_or_else(
            || self.program.provider.name(),
            |model| model.name.clone().into(),
        )
    }

    fn choice(&self) -> Choice {
        self.program
            .with(|choice| choice.model = self.model.map(|model| model.id.clone()))
    }
}

impl Offer {
    fn new(session: &Connection<'_>, used: Provider) -> Self {
        let offered = session.assistants.offered(session.preferences);
        let programs = offered.into_iter().map(|provider| {
            let connected = session.assistants.connected(provider);
            let models = connected.map(|connected| connected.models.clone());
            let chosen = session.preferences.of(provider);
            Program {
                provider,
                choice: models
                    .as_ref()
                    .map_or_else(Choice::default, |models| chosen.offered(models)),
                models,
            }
        });
        Self {
            programs: programs.collect(),
            used,
            on_choice: session.on_choice.clone(),
            on_set_up: session.on_set_up.clone(),
        }
    }

    fn program(&self, provider: Provider) -> &Program {
        let wanted = |program: &&Program| program.provider == provider;
        self.programs
            .iter()
            .find(wanted)
            .unwrap_or(&self.programs[0])
    }

    /// The models of the provider in view, or those a search finds in all.
    fn rows(&self, picker: &Picker, cx: &App) -> Vec<Row<'_>> {
        let query = picker.search.read(cx).value().to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        let in_view = |program: &&Program| !words.is_empty() || program.provider == picker.view;
        let mut rows = Vec::new();
        for program in self.programs.iter().filter(in_view) {
            let Some(models) = &program.models else {
                continue;
            };
            let named = models.iter().map(Some);
            let nameless = models.is_empty().then_some(None);
            for model in named.chain(nameless) {
                let row = Row { program, model };
                let text = format!("{} {}", program.provider.name(), row.name()).to_lowercase();
                let shown = if words.is_empty() {
                    picker.earlier
                        || model.is_none_or(|model| !model.earlier)
                        || model == program.model()
                } else {
                    words.iter().all(|word| text.contains(word))
                };
                if shown {
                    rows.push(row);
                }
            }
        }
        rows
    }
}

/// The open picker.
struct Picker {
    search: Entity<InputState>,
    scroll: ScrollHandle,
    view: Provider,
    /// The row Enter chooses.
    row: usize,
    /// The earlier models are listed too.
    earlier: bool,
    _search: Subscription,
}

impl Picker {
    fn new(offer: &Offer, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("agent-search-models")));
        // The popover takes the focus when it opens.
        let focus = search.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| focus.focus(window, cx));
        let changed = cx.subscribe(&search, |picker: &mut Self, search, event, cx| {
            if matches!(event, InputEvent::Change) && !search.read(cx).value().is_empty() {
                picker.row = 0;
                picker.scroll.set_offset(Point::default());
                cx.notify();
            }
        });
        let mut picker = Self {
            search,
            scroll: ScrollHandle::new(),
            view: offer.used,
            row: 0,
            earlier: false,
            _search: changed,
        };
        picker.show(offer.used, offer, cx);
        picker
    }

    /// Show the models of a provider, at the one it works with.
    fn show(&mut self, provider: Provider, offer: &Offer, cx: &App) {
        self.view = provider;
        self.earlier = false;
        let mut rows = offer.rows(self, cx).into_iter();
        let used = rows.position(|row| row.model == row.program.model());
        self.row = used.unwrap_or_default();
        self.scroll.scroll_to_item(self.row);
    }

    fn key_down(
        &mut self,
        event: &KeyDownEvent,
        offer: &Offer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Provider, Choice)> {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let rows = offer.rows(self, cx);
        let searching = self.search.read(cx).focus_handle(cx).is_focused(window);
        let chosen = if modifiers == Modifiers::secondary_key(cx) {
            let number = key.parse::<usize>().ok().filter(|number| *number > 0)?;
            rows.get(number - 1)
        } else if modifiers != Modifiers::none() || !searching {
            return None;
        } else {
            match key {
                "down" => self.row = (self.row + 1).min(rows.len().saturating_sub(1)),
                "up" => self.row = self.row.saturating_sub(1),
                "enter" => {}
                _ => return None,
            }
            self.scroll.scroll_to_item(self.row);
            cx.notify();
            (key == "enter").then(|| rows.get(self.row)).flatten()
        };
        cx.stop_propagation();
        window.prevent_default();
        chosen.map(|row| (row.program.provider, row.choice()))
    }
}

/// The name of a level the program calls by an id. One it adds later shows as
/// the program names it.
fn level_name(level: &str) -> SharedString {
    tr(match level {
        "low" => key("agent-level-low"),
        "medium" => key("agent-level-medium"),
        "high" => key("agent-level-high"),
        "xhigh" => key("agent-level-xhigh"),
        "max" => key("agent-level-max"),
        "fast" => key("agent-level-fast"),
        _ => {
            let mut letters = level.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            return first.chain(letters).collect::<String>().into();
        }
    })
}

fn mark(provider: Provider, size: Pixels, p: Palette) -> impl IntoElement {
    let color = match provider {
        Provider::Claude => CommandFamily::Orange.color(p),
        Provider::ChatGpt => p.ink,
    };
    icon(provider.glyph(), size, color)
}

/// The button in the composer that names what answers, and opens the picker.
pub(super) fn picker(
    session: &Connection<'_>,
    used: Provider,
    p: Palette,
    cx: &App,
) -> impl IntoElement + use<> {
    let offer = Rc::new(Offer::new(session, used));
    let program = offer.program(used);
    let name = program
        .model()
        .map_or_else(|| used.name(), |model| model.name.clone().into());
    let effort = program.effort().map(|level| level_name(&level.name));
    let label = match &effort {
        Some(effort) => format!("{name}, {effort}").into(),
        None => name.clone(),
    };
    let control = button(ID, p, cx)
        .h(metrics::control_small(cx))
        .min_w(Pixels::ZERO)
        .px(metrics::S4)
        .accessibility_label(label)
        .child(
            div()
                .flex()
                .items_center()
                .min_w(Pixels::ZERO)
                .gap(metrics::S4)
                .text_size(metrics::text_small(cx))
                .child(mark(used, metrics::ICON, p))
                .child(div().min_w(Pixels::ZERO).truncate().child(name))
                .children(
                    effort.map(|effort| div().flex_shrink_0().text_color(p.muted).child(effort)),
                )
                .child(icon(regular::CHEVRON_DOWN, metrics::SMALL_ICON, p.muted)),
        );
    let popover = Popover::new(ID)
        .p(Pixels::ZERO)
        .anchor(Anchor::BottomLeft)
        .trigger(control.menu_trigger())
        .content(move |_, window, cx| {
            let picker = window.use_keyed_state("agent-picker", cx, |window, cx| {
                Picker::new(&offer, window, cx)
            });
            content(&picker, &offer, p, cx)
        });
    #[cfg(debug_assertions)]
    if cx
        .try_global::<crate::ribbon::CaptureMenu>()
        .is_some_and(|menu| menu.0 == ID)
    {
        return popover.open(true).overlay_closable(false);
    }
    popover
}

fn content(
    picker: &Entity<Picker>,
    offer: &Rc<Offer>,
    p: Palette,
    cx: &mut Context<PopoverState>,
) -> impl IntoElement + use<> {
    let popover = cx.entity();
    let state = picker.read(cx);
    let rows = offer.rows(state, cx);
    let searching = !state.search.read(cx).value().is_empty();
    let program = offer.program(state.view);
    let empty = rows.is_empty().then(|| {
        tr(if searching {
            key("no-matches")
        } else {
            key("agent-connecting")
        })
    });
    let earlier =
        !searching && !state.earlier && program.models.iter().flatten().any(|model| model.earlier);
    let list = div()
        .id("agent-models")
        .role(Role::ListBox)
        .aria_label(tr("agent-model"))
        .overflow_y_scroll()
        .track_scroll(&state.scroll)
        .size_full()
        .flex()
        .flex_col()
        .p(metrics::S4)
        .gap(metrics::ROW_GAP)
        .children(
            rows.iter()
                .enumerate()
                .map(|(index, row)| model_row(index, row, picker, offer, p, cx)),
        )
        .children(empty.map(|message| {
            div()
                .px(metrics::S8)
                .py(metrics::S4)
                .text_color(p.muted)
                .child(message)
        }))
        .when(earlier, |list| {
            let picker = picker.clone();
            list.child(
                button("agent-models-more", p, cx)
                    .self_start()
                    .flex_shrink_0()
                    .label_text(tr("agent-models-more"), cx)
                    .on_click(move |_, _, cx| {
                        picker.update(cx, |picker, cx| {
                            picker.earlier = true;
                            cx.notify();
                        });
                    }),
            )
        });
    let models =
        div()
            .flex()
            .flex_col()
            .w(metrics::MODEL_LIST.width)
            .child(
                div()
                    .flex_shrink_0()
                    .p(metrics::S8)
                    .border_b(metrics::SEPARATOR)
                    .border_color(p.border)
                    .child(
                        input(&state.search, cx)
                            .id("agent-search-models")
                            .aria_label(tr("agent-search-models"))
                            .prefix(icon(regular::SEARCH, metrics::ICON, p.muted)),
                    ),
            )
            .child(div().flex_1().min_h(Pixels::ZERO).child(
                ScrollBounce::new("agent-models-scroll", &state.scroll, list).enabled(true),
            ));
    let on_key = {
        let (picker, offer) = (picker.clone(), offer.clone());
        move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let chosen = picker.update(cx, |picker, cx| picker.key_down(event, &offer, window, cx));
            if let Some(chosen) = chosen {
                (offer.on_choice)(chosen, window, cx);
                popover.update(cx, |popover, cx| popover.dismiss(window, cx));
            }
        }
    };
    div()
        .id("agent-picker")
        .test_support()
        .flex()
        .flex_col()
        .text_size(metrics::text(cx))
        .text_color(p.ink)
        .capture_key_down(on_key)
        .child(
            div()
                .flex()
                .h(metrics::MODEL_LIST.height)
                .child(rail(picker, offer, searching, p, cx))
                .child(models)
                .children(efforts(program, offer, p, cx)),
        )
        .children(speeds(program, offer, p, cx))
}

/// The connected assistants, and the way to connect more.
fn rail(
    picker: &Entity<Picker>,
    offer: &Rc<Offer>,
    searching: bool,
    p: Palette,
    cx: &mut Context<PopoverState>,
) -> impl IntoElement + use<> {
    let popover = cx.entity();
    let view = picker.read(cx).view;
    let square = |id: &'static str, label: SharedString| {
        button(id, p, cx)
            .size(metrics::control(cx))
            .p(Pixels::ZERO)
            .accessibility_label(label.clone())
            .tooltip(label)
    };
    let on_set_up = offer.on_set_up.clone();
    let settings = square("agent-set-up", tr("agent-settings"))
        .child(icon(regular::SETTINGS, metrics::ICON, p.muted))
        .on_click(move |_, window, cx| {
            popover.update(cx, |popover, cx| popover.dismiss(window, cx));
            on_set_up(window, cx);
        });
    let providers: Vec<_> = offer
        .programs
        .iter()
        .map(|program| {
            let provider = program.provider;
            let active = provider == view && !searching;
            let (picker, offer) = (picker.clone(), offer.clone());
            let id = match provider {
                Provider::Claude => "agent-view-claude",
                Provider::ChatGpt => "agent-view-chatgpt",
            };
            square(id, provider.name())
                .selected(active)
                .toggled(active)
                .when(active, |button| button.bg(p.selection))
                .child(mark(provider, metrics::RAIL_ICON, p))
                .on_click(move |_, window, cx| {
                    picker.update(cx, |picker, cx| {
                        let search = picker.search.clone();
                        search.update(cx, |search, cx| search.set_value("", window, cx));
                        picker.show(provider, &offer, cx);
                        search.read(cx).focus_handle(cx).focus(window, cx);
                        cx.notify();
                    });
                })
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(metrics::S4)
        .p(metrics::S4)
        .border_r(metrics::SEPARATOR)
        .border_color(p.border)
        .children(providers)
        .child(div().flex_1())
        .child(settings)
}

fn model_row(
    index: usize,
    row: &Row<'_>,
    picker: &Entity<Picker>,
    offer: &Rc<Offer>,
    p: Palette,
    cx: &App,
) -> impl IntoElement + use<> {
    let active = picker.read(cx).row == index;
    let provider = row.program.provider;
    let (name, choice) = (row.name(), row.choice());
    let used = provider == offer.used
        && row.model.map(|model| &model.id) == row.program.model().map(|model| &model.id);
    let detail = row.model.map(|model| SharedString::from(&model.detail));
    let choose: Handler = {
        let (on_choice, picker) = (offer.on_choice.clone(), picker.clone());
        Rc::new(move |window, cx| {
            picker.update(cx, |picker, _| picker.row = index);
            on_choice((provider, choice.clone()), window, cx)
        })
    };
    let click = choose.clone();
    div()
        .id(("agent-model-row", index))
        .test_support()
        .role(Role::ListBoxOption)
        .aria_label(name.clone())
        .aria_selected(used)
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            choose(window, cx)
        })
        .on_click(move |_, window, cx| click(window, cx))
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(metrics::S8)
        .h(metrics::row(cx))
        .px(metrics::S8)
        .rounded(metrics::RADIUS)
        .cursor_pointer()
        .hover(|row| row.bg(p.hover))
        .when(active, |row| row.bg(p.selection))
        .child(mark(provider, metrics::ICON, p))
        .child(div().flex_1().min_w(Pixels::ZERO).truncate().child(name))
        .when(used, |row| {
            row.child(icon(regular::CHECKMARK, metrics::ICON, p.accent_ink))
        })
        .when(index < 9, |row| {
            row.child(
                div()
                    .text_size(metrics::text_caption(cx))
                    .text_color(p.muted)
                    .child(Kbd::format(&Keystroke {
                        modifiers: Modifiers::secondary_key(cx),
                        key: (index + 1).to_string(),
                        key_char: None,
                    })),
            )
        })
        .when_some(detail.filter(|detail| !detail.is_empty()), |row, detail| {
            row.tooltip(move |window, cx| tooltip(detail.clone(), cx).build(window, cx))
        })
}

/// How hard the model thinks.
fn efforts(
    program: &Program,
    offer: &Rc<Offer>,
    p: Palette,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    let model = program.model()?;
    if model.efforts.is_empty() {
        return None;
    }
    let used = program.effort();
    let levels: Vec<_> = model
        .efforts
        .iter()
        .enumerate()
        .map(|(index, level)| {
            let on = used == Some(level);
            let chosen = (
                program.provider,
                program.with(|choice| choice.effort = Some(level.id.clone())),
            );
            let on_choice = offer.on_choice.clone();
            let name = level_name(&level.name);
            button(("agent-effort", index), p, cx)
                .w_full()
                .flex_shrink_0()
                .selected(on)
                .toggled(on)
                .accessibility_label(name.clone())
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(metrics::text(cx))
                        .child(name)
                        .when(on, |row| {
                            row.child(icon(regular::CHECKMARK, metrics::ICON, p.accent_ink))
                        }),
                )
                .on_click(move |_, window, cx| on_choice(chosen.clone(), window, cx))
        })
        .collect();
    Some(
        div()
            .id("agent-efforts")
            .role(Role::Group)
            .aria_label(tr("agent-effort"))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(metrics::MODEL_EFFORTS)
            .p(metrics::S4)
            .gap(metrics::ROW_GAP)
            .border_l(metrics::SEPARATOR)
            .border_color(p.border)
            .child(
                div()
                    .px(metrics::S8)
                    .py(metrics::S4)
                    .text_size(metrics::text_small(cx))
                    .text_color(p.muted)
                    .child(tr("agent-effort"))
                    .child(div().truncate().child(model.name.clone())),
            )
            .children(levels),
    )
}

/// Its usual speed, or one of those it offers above it.
fn speeds(
    program: &Program,
    offer: &Rc<Offer>,
    p: Palette,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    let model = program.model()?;
    if model.speeds.is_empty() {
        return None;
    }
    let usual = (None, tr("agent-level-standard"), SharedString::default());
    let faster = model.speeds.iter().map(|speed| {
        // Claude's program does not say what its fast one is.
        let detail = match program.provider {
            Provider::Claude if speed.id == "fast" => tr("agent-claude-fast"),
            _ => SharedString::from(&speed.detail),
        };
        (Some(speed.id.clone()), level_name(&speed.name), detail)
    });
    let speeds: Vec<_> = std::iter::once(usual)
        .chain(faster)
        .enumerate()
        .map(|(index, (id, name, detail))| {
            let on = program.choice.speed == id;
            let chosen = (program.provider, program.with(|choice| choice.speed = id));
            let on_choice = offer.on_choice.clone();
            button(("agent-speed", index), p, cx)
                .h(metrics::control_small(cx))
                .selected(on)
                .toggled(on)
                .when(on, |button| button.bg(p.selection))
                .label_text(name, cx)
                .when(!detail.is_empty(), |button| button.tooltip(detail))
                .on_click(move |_, window, cx| on_choice(chosen.clone(), window, cx))
        })
        .collect();
    Some(
        div()
            .id("agent-speeds")
            .role(Role::Group)
            .aria_label(tr("agent-speed"))
            .flex()
            .gap(metrics::S4)
            .p(metrics::S4)
            .border_t(metrics::SEPARATOR)
            .border_color(p.border)
            .children(speeds),
    )
}
