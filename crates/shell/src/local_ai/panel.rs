use gpui_kit::{
    component::{Disableable, input::InputState},
    prelude::*,
    *,
};
use similar::{ChangeTag, TextDiff};

use super::{Action, Error, Model, Request, Update, start, system};
use crate::{
    l10n::tr,
    metrics,
    palette::Palette,
    widgets::{ButtonLabel as _, button, input, primary_button, tooltip},
};

pub enum Event {
    Close,
    Accept(String),
}

pub struct Panel {
    action: Action,
    model: &'static dyn Model,
    source: String,
    instruction: Option<Entity<InputState>>,
    output: String,
    state: State,
    can_edit: bool,
    _work: Option<Task<()>>,
}

impl EventEmitter<Event> for Panel {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Reading,
    Instruction,
    Generating,
    Preview,
    Failed(Error),
}

impl Panel {
    pub fn new(action: Action) -> Self {
        Self::with_model(action, system())
    }

    pub fn with_model(action: Action, model: &'static dyn Model) -> Self {
        Self {
            action,
            model,
            source: String::new(),
            instruction: None,
            output: String::new(),
            state: State::Reading,
            can_edit: false,
            _work: None,
        }
    }

    pub fn selection(
        &mut self,
        text: Result<String, Error>,
        can_edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.and_then(|text| {
            if text.len() > super::MAX_SELECTION_BYTES {
                Err(Error::TooLong)
            } else if text.trim().is_empty() {
                Err(Error::ReadSelection)
            } else {
                Ok(text)
            }
        });
        match text {
            Err(error) => self.state = State::Failed(error),
            Ok(source) => {
                self.source = source;
                self.can_edit = can_edit;
                if self.action == Action::Rewrite {
                    let field = cx.new(|cx| {
                        InputState::new(window, cx).placeholder(tr("local-ai-instruction-example"))
                    });
                    cx.observe(&field, |_, _, cx| cx.notify()).detach();
                    field.read(cx).focus_handle(cx).focus(window, cx);
                    self.instruction = Some(field);
                    self.state = State::Instruction;
                } else {
                    self.generate(cx);
                }
            }
        }
        cx.notify();
    }

    fn generate(&mut self, cx: &mut Context<Self>) {
        let instruction = self
            .instruction
            .as_ref()
            .map(|field| field.read(cx).value());
        let instruction = instruction.as_deref().unwrap_or("").trim();
        if self.action == Action::Rewrite && instruction.is_empty() {
            return;
        }
        let generation = start(
            self.model,
            &Request {
                action: self.action,
                selection: &self.source,
                instruction,
            },
        );
        let generation = match generation {
            Ok(generation) => generation,
            Err(error) => {
                self.state = State::Failed(error);
                cx.notify();
                return;
            }
        };
        self.output.clear();
        self.state = State::Generating;
        self._work = Some(cx.spawn(async move |entity, cx| {
            loop {
                let update = generation.next().await;
                let done = matches!(update, Update::Done(_));
                if entity
                    .update(cx, |panel, cx| panel.update(update, cx))
                    .is_err()
                    || done
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn update(&mut self, update: Update, cx: &mut Context<Self>) {
        match update {
            Update::Text(text) => self.output = text,
            Update::Done(Ok(())) if !self.output.trim().is_empty() => self.state = State::Preview,
            Update::Done(result) => {
                self.output.clear();
                self.state = State::Failed(result.err().unwrap_or(Error::Failed));
            }
        }
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self._work.take();
        cx.emit(Event::Close);
    }

    /// The app can switch the finished preview to Copy if its editor refuses
    /// the replacement (for example, when a PDF font cannot draw new glyphs).
    pub fn copy_only(&mut self, cx: &mut Context<Self>) {
        self.can_edit = false;
        cx.notify();
    }

    fn preview(&self, p: Palette, cx: &App) -> impl IntoElement {
        div()
            .id("local-ai-output")
            .test_support()
            .max_h(metrics::LOCAL_AI_OUTPUT_HEIGHT)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(metrics::S8)
            .when(self.action == Action::Rewrite, |area| {
                let diff = TextDiff::configure()
                    .timeout(std::time::Duration::from_millis(8))
                    .diff_words(&self.source, &self.output);
                area.child(diff_side(
                    tr("local-ai-before"),
                    &diff,
                    ChangeTag::Delete,
                    if p.dark { rgb(0x653336) } else { rgb(0xffdfdf) }.into(),
                    p,
                    cx,
                ))
                .child(diff_side(
                    tr("local-ai-after"),
                    &diff,
                    ChangeTag::Insert,
                    if p.dark { rgb(0x214c37) } else { rgb(0xd9f4e3) }.into(),
                    p,
                    cx,
                ))
            })
            .when(self.action == Action::Summarise, |area| {
                area.child(self.output.clone())
            })
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::workspace::window_palette(window, cx);
        let busy = matches!(self.state, State::Reading | State::Generating);
        let prompt = self.instruction.as_ref().filter(|_| {
            matches!(
                self.state,
                State::Instruction | State::Failed(Error::InstructionTooLong)
            )
        });
        let close = if busy {
            tr("local-ai-cancel")
        } else {
            tr("local-ai-close")
        };
        let status = match self.state {
            State::Reading => Some(tr("local-ai-reading")),
            State::Generating => Some(tr("local-ai-generating")),
            State::Failed(error) => Some(error.message()),
            _ => None,
        };
        crate::interaction::floating_surface(p)
            .id("local-ai-panel")
            .test_support()
            .occlude()
            .flex()
            .flex_col()
            .gap(metrics::S8)
            .w(metrics::LOCAL_AI_PANEL_WIDTH)
            .max_w_full()
            .p(metrics::PANEL_PAD)
            .text_color(p.ink)
            .text_size(metrics::text(cx))
            .on_key_down(cx.listener(|panel, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    panel.close(cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.action.label()),
            )
            .when_some(prompt, |panel, field| {
                let label = tr("local-ai-instruction");
                panel
                    .child(div().child(label.clone()))
                    .child(input(field, cx).aria_label(label))
            })
            .when_some(status, |panel, status| {
                panel.child(div().text_color(p.muted).child(status))
            })
            .when(!self.output.is_empty(), |panel| {
                panel.child(self.preview(p, cx))
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(metrics::S4)
                    .child(
                        button("local-ai-close", p, cx)
                            .label_text(close, cx)
                            .on_click(cx.listener(|panel, _, _, cx| panel.close(cx))),
                    )
                    .when_some(prompt, |row, field| {
                        row.child(
                            primary_button("local-ai-generate", p, cx)
                                .label_text(tr("local-ai-rewrite"), cx)
                                .disabled(field.read(cx).value().trim().is_empty())
                                .on_click(cx.listener(|panel, _, _, cx| panel.generate(cx))),
                        )
                    })
                    .when(self.state == State::Preview, |row| {
                        let accept = self.can_edit
                            && self.action == Action::Rewrite
                            && self.source != self.output;
                        row.child(
                            button("local-ai-copy", p, cx)
                                .label_text(tr("local-ai-copy"), cx)
                                .on_click(cx.listener(|panel, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        panel.output.clone(),
                                    ));
                                })),
                        )
                        .when(accept, |row| {
                            row.child(
                                primary_button("local-ai-accept", p, cx)
                                    .label_text(tr("local-ai-accept"), cx)
                                    .on_click(cx.listener(|panel, _, _, cx| {
                                        if panel.state == State::Preview
                                            && panel.can_edit
                                            && panel.action == Action::Rewrite
                                        {
                                            cx.emit(Event::Accept(panel.output.clone()));
                                        }
                                    })),
                            )
                        })
                    }),
            )
    }
}

fn diff_side<'a>(
    label: SharedString,
    diff: &TextDiff<'a, 'a, 'a, str>,
    highlight: ChangeTag,
    color: Hsla,
    p: Palette,
    cx: &App,
) -> Div {
    let mut text = String::new();
    let mut spans = Vec::new();
    for change in diff.iter_all_changes() {
        let tag = change.tag();
        if tag == ChangeTag::Equal || tag == highlight {
            let start = text.len();
            text.push_str(change.value());
            if tag == highlight {
                spans.push((
                    start..text.len(),
                    HighlightStyle {
                        background_color: Some(color),
                        ..Default::default()
                    },
                ));
            }
        }
    }
    div()
        .p(metrics::S8)
        .rounded(metrics::RADIUS)
        .bg(p.paper)
        .child(
            div()
                .text_size(metrics::text_caption(cx))
                .text_color(p.muted)
                .child(label),
        )
        .child(StyledText::new(text).with_highlights(spans))
}

/// The host puts these actions alongside its selection commands.
pub fn controls(
    on_action: impl Fn(Action, &mut Window, &mut App) + Clone + 'static,
    p: Palette,
    cx: &App,
) -> [AnyElement; 2] {
    let reason = system().availability().reason();
    [
        ("selection-summarise", Action::Summarise),
        ("selection-rewrite", Action::Rewrite),
    ]
    .map(|(id, action)| {
        let invoke = on_action.clone();
        let label = action.label();
        div()
            .id((ElementId::from(id), "availability"))
            .when_some(reason.clone(), |wrapper, reason| {
                wrapper.tooltip(move |window, cx| tooltip(reason.clone(), cx).build(window, cx))
            })
            .child(
                button(id, p, cx)
                    .label_text(label, cx)
                    .disabled(reason.is_some())
                    .on_click(move |_, window, cx| invoke(action, window, cx)),
            )
            .into_any_element()
    })
}
