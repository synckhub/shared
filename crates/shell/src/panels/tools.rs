use gpui_kit::{
    base::{NumberInput, StepAction, TestTextExt as _},
    component::{
        Selectable as _,
        button::Button,
        input::{InputEvent, InputState},
    },
    prelude::*,
    *,
};

use crate::{
    icons::regular,
    l10n::{key, tr},
    metrics,
    palette::Palette,
    widgets::{button, icon, input},
};

pub fn panel() -> Div {
    div()
        .flex()
        .flex_col()
        .p(metrics::PANEL_PAD)
        .gap(metrics::S12)
}

pub fn section(title: SharedString, p: Palette, cx: &App) -> Div {
    div().flex().flex_col().gap(metrics::S4).child(
        div()
            .text_size(metrics::text_small(cx))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.muted)
            .border_b(metrics::SEPARATOR)
            .border_color(p.border)
            .pb(metrics::S4)
            .child(title),
    )
}

pub fn field(label: SharedString, control: impl IntoElement, p: Palette, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(metrics::S4)
        .child(
            div()
                .text_size(metrics::text_small(cx))
                .text_color(p.muted)
                .child(label),
        )
        .child(control)
}

pub fn action(id: impl Into<ElementId>, label: SharedString, p: Palette, cx: &App) -> Button {
    button(id, p, cx)
        .w_full()
        .accessibility_label(label.clone())
        .child(
            div()
                .flex_1()
                .min_w(Pixels::ZERO)
                .truncate()
                .text_size(metrics::text(cx))
                .child(label.clone().test_text(label)),
        )
}

pub fn segments(p: Palette, controls: impl IntoIterator<Item = Button>) -> Div {
    div()
        .w_full()
        .flex()
        .rounded(metrics::RADIUS)
        .border(metrics::SEPARATOR)
        .border_color(p.border)
        .bg(p.paper)
        .gap(metrics::S2)
        .p(metrics::S2)
        .children(
            controls
                .into_iter()
                .map(|control| control.flex_auto().min_w(Pixels::ZERO).px(metrics::S2)),
        )
}

pub fn swatch(
    id: impl Into<ElementId>,
    label: SharedString,
    color: Hsla,
    selected: bool,
    p: Palette,
    cx: &App,
) -> Button {
    button(id, p, cx)
        .accessibility_label(label.clone())
        .tooltip(label)
        .selected(selected)
        .toggled(selected)
        .child(
            div()
                .size(metrics::ICON)
                .rounded(metrics::RADIUS_FULL)
                .bg(color)
                .border(metrics::SEPARATOR)
                .border_color(p.border),
        )
}

pub fn number(
    state: &Entity<InputState>,
    label: SharedString,
    p: Palette,
    cx: &App,
    step: impl Fn(&str, StepAction) -> Option<String> + 'static,
) -> NumberInput {
    let model = state.clone();
    let width = metrics::control_small(cx);
    let decorate = move |control: gpui_kit::base::Button, label: &'static str, glyph| {
        control
            .accessibility_label(tr(label))
            .w(width)
            .flex()
            .justify_center()
            .items_center()
            .hover(move |style| style.bg(p.hover))
            .child(icon(glyph, metrics::SMALL_ICON, p.muted))
    };
    NumberInput::new(state)
        .controls_right()
        .accessibility_label(label.clone())
        .h(metrics::control(cx))
        .rounded(metrics::RADIUS)
        .border(metrics::SEPARATOR)
        .border_color(p.border)
        .bg(p.paper)
        .input(input(state, cx).appearance(false).aria_label(label))
        .decrement_button(move |control| {
            decorate(control, key("tool-decrease"), regular::CHEVRON_DOWN)
        })
        .increment_button(move |control| {
            decorate(control, key("tool-increase"), regular::CHEVRON_UP)
        })
        .on_step(move |direction, window, cx| {
            model.update(cx, |input, cx| {
                if let Some(value) = step(input.value().trim(), direction) {
                    input.set_value(value, window, cx);
                }
            });
        })
}

/// A line of text about what is chosen. Return writes it, and so does going on with something
/// else.
pub struct TextField {
    pub input: Entity<InputState>,
    /// What the panel wrote in it. Nothing if that has to be written again.
    shown: Option<String>,
    _watched: Subscription,
}

impl TextField {
    pub fn new<T: 'static>(
        window: &mut Window,
        cx: &mut Context<T>,
        write: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let on_event = move |view: &mut T,
                             _: &Entity<InputState>,
                             event: &InputEvent,
                             window: &mut Window,
                             cx: &mut Context<T>| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                write(view, window, cx);
            }
        };
        Self {
            _watched: cx.subscribe_in(&input, window, on_event),
            input,
            shown: None,
        }
    }

    /// It is about something else now, and what is not written yet belonged to the other.
    pub fn forget(&mut self) {
        self.shown = None;
    }

    pub fn show(&mut self, text: String, window: &mut Window, cx: &mut App) {
        if self.shown.as_ref() != Some(&text) {
            self.shown = Some(text.clone());
            let write = |input: &mut InputState, cx: &mut Context<InputState>| {
                input.set_value(text, window, cx);
            };
            self.input.update(cx, write);
        }
    }

    /// What somebody wrote in it, if that is something else than it showed.
    pub fn take(&mut self, cx: &App) -> Option<String> {
        let text = self.input.read(cx).value();
        self.shown.take_if(|shown| text != shown.as_str())?;
        Some(text.trim().to_owned())
    }
}

/// What the section of a picture does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureTool {
    /// The whole picture shows, to drag the edges of what is seen of it, or that is over.
    Crop,
    ResetSize,
    /// What it shows was written, for somebody who does not see it.
    Alt,
}

/// The section of a picture, which is the same in every app.
pub fn picture<T: 'static>(
    alt: &TextField,
    is_cropping: bool,
    p: Palette,
    cx: &Context<T>,
    run: fn(&mut T, PictureTool, &mut Window, &mut Context<T>),
) -> Div {
    let does = |tool| {
        cx.listener(move |view: &mut T, _: &ClickEvent, window, cx| run(view, tool, window, cx))
    };
    let crop = action("format-crop", tr("crop-picture"), p, cx)
        .selected(is_cropping)
        .toggled(is_cropping)
        .on_click(does(PictureTool::Crop));
    let reset = action("format-reset-size", tr("reset-picture-size"), p, cx)
        .on_click(does(PictureTool::ResetSize));
    let label = tr("picture-alt-label");
    let words = input(&alt.input, cx).aria_label(label.clone());
    // A press beside it can choose another picture, and the words are for this one.
    let words = div()
        .child(words)
        .on_mouse_down_out(cx.listener(move |view, _, window, cx| {
            run(view, PictureTool::Alt, window, cx);
        }));
    section(tr("picture"), p, cx)
        .child(crop)
        .child(reset)
        .child(field(label, words, p, cx))
}

/// What a panel says while nothing is chosen that it is about.
pub fn nothing(text: SharedString, p: Palette, cx: &App) -> Div {
    div()
        .px(metrics::PANEL_PAD)
        .py(metrics::S16)
        .text_size(metrics::text_small(cx))
        .text_color(p.muted)
        .child(text)
}
