//! The shared comments pane. Apps supply the ordered groups and document actions.
use std::rc::Rc;

use chrono::{DateTime, Utc};
use fluent_bundle::FluentArgs;
use gpui_kit::{
    IntoElement,
    base::TestTextExt as _,
    component::{
        Sizable,
        input::{Textarea, TextareaState},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::*,
    *,
};

use crate::{
    icons::regular,
    l10n::{key, tr, tr_args},
    metrics,
    palette::{CommandFamily, Palette},
    scrollbar::{FocusRow, PanelList},
    widgets::{ButtonLabel as _, MenuTrigger as _, button, icon, primary_button},
};

pub enum CommentTime {
    Date(DateTime<Utc>),
    Unparsed(SharedString),
    Unknown,
}

impl CommentTime {
    pub fn rfc3339(created: &str) -> Self {
        DateTime::parse_from_rfc3339(created)
            .ok()
            .filter(|date| date.timestamp() != 0)
            .map_or(Self::Unknown, |date| Self::Date(date.to_utc()))
    }

    pub fn label(&self, now: DateTime<Utc>) -> SharedString {
        let created = match self {
            Self::Date(created) => created,
            Self::Unparsed(label) => return label.clone(),
            Self::Unknown => return tr("comment-unknown-time"),
        };
        let elapsed = now.signed_duration_since(created);
        let (key, count) = if elapsed.num_seconds() < 0 || elapsed.num_days() >= 7 {
            return created.format("%Y-%m-%d").to_string().into();
        } else if elapsed.num_minutes() < 1 {
            return tr("comment-just-now");
        } else if elapsed.num_hours() < 1 {
            (key("comment-minutes-ago"), elapsed.num_minutes())
        } else if elapsed.num_days() < 1 {
            (key("comment-hours-ago"), elapsed.num_hours())
        } else {
            (key("comment-days-ago"), elapsed.num_days())
        };
        let mut args = FluentArgs::new();
        args.set("count", count);
        tr_args(key, &args)
    }
}

#[derive(Clone, Copy)]
pub enum Kind {
    Note,
    Highlight,
    Underline,
    Strike,
    TextBox,
    Ink,
    Stamp,
    Shape,
    Other,
}

impl Kind {
    fn style(self) -> (&'static str, &'static str, CommandFamily) {
        use CommandFamily::*;
        match self {
            Self::Note => (key("comment-kind-note"), regular::COMMENT, Neutral),
            Self::Highlight => (key("comment-kind-highlight"), regular::HIGHLIGHT, Orange),
            Self::Underline => (key("comment-kind-underline"), regular::TEXT_UNDERLINE, Blue),
            Self::Strike => (key("comment-kind-strike"), regular::TEXT_STRIKETHROUGH, Red),
            Self::TextBox => (key("comment-kind-text-box"), regular::DOCUMENT_TEXT, Blue),
            Self::Ink => (key("comment-kind-ink"), regular::EDIT, Green),
            Self::Stamp => (key("comment-kind-stamp"), regular::PIN, Neutral),
            Self::Shape => (key("comment-kind-shape"), regular::SQUARE, Green),
            Self::Other => (key("comment-kind-other"), regular::COMMENT, Neutral),
        }
    }
}

pub struct Comment<'a> {
    pub author: &'a str,
    pub text: &'a str,
}

pub struct Thread<'a> {
    pub id: String,
    pub kind: Kind,
    pub root: Comment<'a>,
    pub created: CommentTime,
    pub replies: Vec<Comment<'a>>,
    pub quote: Option<SharedString>,
    pub attached: bool,
    pub resolved: bool,
    /// The app exposes a sharing distinction for this thread.
    pub shared: Option<bool>,
    pub share_label: Option<SharedString>,
    pub actions: Vec<ThreadAction>,
}

pub struct Group<'a> {
    pub id: ElementId,
    pub label: SharedString,
    pub threads: Vec<Thread<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThreadAction {
    Reply,
    Resolve,
    Delete,
    Edit,
    Share,
}

impl ThreadAction {
    fn style(self, thread: &Thread<'_>) -> (&'static str, &'static str) {
        match self {
            Self::Reply => (key("comment-reply-button"), regular::ARROW_UNDO),
            Self::Resolve if thread.resolved => {
                (key("comment-reopen"), regular::ARROW_COUNTERCLOCKWISE)
            }
            Self::Resolve => (key("comment-resolve"), regular::CHECKMARK),
            Self::Delete => ("delete-comment", regular::DELETE),
            Self::Edit => (key("comment-edit"), regular::EDIT),
            Self::Share if thread.shared == Some(true) => {
                (key("comment-make-internal"), regular::LINK)
            }
            Self::Share => (key("comment-make-shared"), regular::LINK),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Open,
    Resolved,
    Mine,
}

impl Filter {
    const ALL: [Self; 4] = [Self::All, Self::Open, Self::Resolved, Self::Mine];

    fn key(self) -> &'static str {
        match self {
            Self::All => key("comment-filter-all"),
            Self::Open => key("comment-filter-open"),
            Self::Resolved => key("comment-resolved"),
            Self::Mine => key("comment-filter-mine"),
        }
    }

    fn includes(self, thread: &Thread<'_>, author: &str) -> bool {
        match self {
            Self::All => true,
            Self::Open => !thread.resolved,
            Self::Resolved => thread.resolved,
            Self::Mine => {
                thread.root.author == author || thread.replies.iter().any(|r| r.author == author)
            }
        }
    }
}

pub fn filter_button(
    current: Filter,
    palette: Palette,
    cx: &App,
    change: impl Fn(Filter, &mut App) + 'static,
) -> impl IntoElement {
    let change = Rc::new(change);
    button(key("comment-filter"), palette, cx)
        .h(metrics::control_small(cx))
        .label_text(tr(current.key()), cx)
        .accessibility_label(tr("comment-filter"))
        .tooltip(tr("comment-filter"))
        .child(icon(
            regular::CHEVRON_DOWN,
            metrics::SMALL_ICON,
            palette.muted,
        ))
        .menu_trigger()
        .dropdown_menu(move |menu, _, _| {
            Filter::ALL.into_iter().fold(menu, |menu, filter| {
                let change = change.clone();
                menu.item(
                    PopupMenuItem::new(tr(filter.key()))
                        .checked(filter == current)
                        .on_click(move |_, _, cx| change(filter, cx)),
                )
            })
        })
}

type OnSelect = Rc<dyn Fn(&str, bool, &mut Window, &mut App)>;
type OnChange = Rc<dyn Fn(&str, ThreadAction, &mut Window, &mut App)>;
type OnPost = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type OnCancel = Rc<dyn Fn(&mut Window, &mut App)>;

pub enum Target<'a> {
    New(SharedString),
    Reply(&'a str),
    Edit(&'a str),
}

#[derive(Clone, Copy)]
pub enum Compose {
    New,
    Reply,
    Edit,
}

impl Compose {
    fn placeholder(self) -> &'static str {
        match self {
            Self::New => key("comment-write"),
            Self::Reply => key("comment-reply"),
            Self::Edit => key("comment-edit"),
        }
    }

    fn submit(self) -> &'static str {
        match self {
            Self::New => key("comment-post"),
            Self::Reply => key("comment-reply-button"),
            Self::Edit => key("comment-save"),
        }
    }
}

pub struct Composer<'a> {
    pub target: Target<'a>,
    pub input: Entity<TextareaState>,
    pub on_post: OnPost,
    pub on_cancel: OnCancel,
    pub on_click_away: Option<OnCancel>,
}

pub fn composer(mode: Compose, window: &mut Window, cx: &mut App) -> Entity<TextareaState> {
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(2, 5)
            .placeholder(tr(mode.placeholder()))
    })
}

pub struct CommentsPanel<'a> {
    pub width: f32,
    pub groups: Vec<Group<'a>>,
    pub active: Option<&'a str>,
    pub expanded: Option<&'a str>,
    pub composer: Option<Composer<'a>>,
    pub on_page_editor: Option<&'a str>,
    pub scroll: &'a ScrollHandle,
    pub reveal_active: bool,
    pub filter: Filter,
    pub author: &'a str,
    pub on_select: OnSelect,
    pub on_change: OnChange,
}

#[derive(IntoElement)]
struct QuotePreview {
    quote: SharedString,
    width: Pixels,
    lines: usize,
    color: Hsla,
}

impl RenderOnce for QuotePreview {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut font = window.text_style().font();
        font.style = FontStyle::Italic;
        let mut wrapper = cx.text_system().line_wrapper(font, metrics::text(cx));
        let (clipped, runs) = wrapper.truncate_wrapped_line(
            self.quote.clone(),
            self.width,
            self.lines,
            "…",
            &[],
            TruncateFrom::End,
        );
        let preview = if matches!(runs, std::borrow::Cow::Owned(_)) {
            let prefix = clipped
                .strip_suffix('…')
                .expect("truncation appends an ellipsis");
            whole_word_preview(&self.quote, prefix.len()).into()
        } else {
            clipped
        };
        div()
            .text_color(self.color)
            .italic()
            .child(preview.clone().test_text(preview))
    }
}

fn whole_word_preview(quote: &str, cut: usize) -> String {
    let prefix = quote[..cut].trim_end();
    let word_end = prefix.len() < cut || quote[cut..].starts_with(char::is_whitespace);
    let prefix = if word_end {
        prefix
    } else {
        prefix
            .rsplit_once(char::is_whitespace)
            .map_or("", |(before, _)| before.trim_end())
    };
    format!("{prefix}…")
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn quote_preview_ends_at_a_word_boundary() {
    let quote = "The Buyer agrees to acquire all issued shares in the Company.";
    assert_eq!(
        whole_word_preview(quote, quote.find("Compan").unwrap() + "Compan".len()),
        "The Buyer agrees to acquire all issued shares in the…",
    );
    assert_eq!(
        whole_word_preview("España Madrid", "España".len()),
        "España…"
    );
    assert_eq!(whole_word_preview("España Madrid", "Espa".len()), "…");
}

fn metadata_status(status: SharedString) -> SharedString {
    let mut args = FluentArgs::new();
    args.set("status", status.to_string());
    tr_args("comment-metadata-status", &args)
}

pub fn empty(label: SharedString, palette: Palette) -> AnyElement {
    div()
        .p(metrics::PANEL_PAD)
        .text_color(palette.muted)
        .child(label)
        .into_any_element()
}

fn reply_box(composer: Composer<'_>, mode: Compose, palette: Palette, cx: &App) -> Div {
    let Composer {
        input,
        on_post,
        on_cancel,
        ..
    } = composer;
    let (post, cancel, written) = (on_post.clone(), on_cancel.clone(), input.clone());
    div()
        .flex()
        .flex_col()
        .gap(metrics::S4)
        .capture_key_down(move |event: &KeyDownEvent, window, cx| {
            let keys = &event.keystroke;
            match keys.key.as_str() {
                "enter" if keys.modifiers.secondary(cx) => {
                    let text = written.read(cx).value();
                    post(&text, window, cx);
                }
                "escape" => cancel(window, cx),
                _ => return,
            }
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(
            Textarea::new(&input)
                .small()
                .accessibility_id("comment-composer")
                .aria_label(tr(mode.placeholder())),
        )
        .child(
            div()
                .flex()
                .gap(metrics::S4)
                .items_center()
                .child(
                    primary_button(key("comment-post"), palette, cx)
                        .label_text(tr(mode.submit()), cx)
                        .on_click(move |_, window, cx| {
                            let text = input.read(cx).value();
                            on_post(&text, window, cx);
                        }),
                )
                .child(
                    button("comment-cancel", palette, cx)
                        .label_text(tr("cancel"), cx)
                        .on_click(move |_, window, cx| on_cancel(window, cx)),
                ),
        )
}

pub fn note_editor(
    author: SharedString,
    composer: Composer<'_>,
    p: Palette,
    cx: &App,
) -> AnyElement {
    crate::interaction::floating_surface(p)
        .id("note-popover")
        .role(Role::Group)
        .aria_label(tr(Compose::New.placeholder()))
        .test_support()
        .occlude()
        .flex()
        .flex_col()
        .gap(metrics::S8)
        .w(metrics::NOTE_POPOVER_WIDTH)
        .max_w_full()
        .p(metrics::S12)
        .text_size(metrics::text(cx))
        .text_color(p.ink)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when_some(composer.on_click_away.clone(), |popover, commit| {
            popover.on_mouse_down_out(move |_, window, cx| commit(window, cx))
        })
        .child(
            div()
                .flex()
                .gap(metrics::S8)
                .items_center()
                .font_weight(FontWeight::SEMIBOLD)
                .child(icon(regular::COMMENT, metrics::ICON, p.ink))
                .child(div().truncate().child(author)),
        )
        .child(reply_box(composer, Compose::New, p, cx))
        .into_any_element()
}

impl CommentsPanel<'_> {
    pub fn render(mut self, palette: Palette, cx: &App) -> AnyElement {
        let now = Utc::now();
        let mut items = Vec::new();
        let mut reveal = None;
        if let Some(Composer {
            target: Target::New(quote),
            ..
        }) = &self.composer
        {
            let quote = quote.clone();
            reveal = Some(0);
            items.push(
                div()
                    .p(metrics::S8)
                    .flex()
                    .flex_col()
                    .gap(metrics::S8)
                    .child(div().text_color(palette.muted).line_clamp(2).child(quote))
                    .child(reply_box(
                        self.composer.take().unwrap(),
                        Compose::New,
                        palette,
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        let has_threads = self.groups.iter().any(|group| !group.threads.is_empty());
        for group in std::mem::take(&mut self.groups) {
            let visible: Vec<_> = group
                .threads
                .into_iter()
                .filter(|thread| {
                    self.filter.includes(thread, self.author)
                        || self.on_page_editor == Some(thread.id.as_str())
                        || self
                            .composer
                            .as_ref()
                            .is_some_and(|composer| match composer.target {
                                Target::Reply(id) | Target::Edit(id) => id == thread.id,
                                Target::New(_) => false,
                            })
                })
                .collect();
            if visible.is_empty() {
                continue;
            }
            let mut args = FluentArgs::new();
            args.set("count", visible.len());
            let count = tr_args("comment-count", &args);
            items.push(
                div()
                    .id((group.id, "comment-group"))
                    .test_support()
                    .role(Role::Heading)
                    .aria_label(group.label.clone())
                    .aria_level(2)
                    .aria_description(count.clone())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(metrics::S8)
                    .px(metrics::S8)
                    .pt(metrics::S12)
                    .pb(metrics::S4)
                    .text_color(palette.muted)
                    .text_size(metrics::text_small(cx))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(group.label),
                    )
                    .child(div().flex_shrink_0().child(count))
                    .into_any_element(),
            );
            for thread in visible {
                let mode = self
                    .composer
                    .as_ref()
                    .and_then(|composer| match composer.target {
                        Target::Reply(id) if id == thread.id => Some(Compose::Reply),
                        Target::Edit(id) if id == thread.id => Some(Compose::Edit),
                        _ => None,
                    });
                let selected = self.active == Some(thread.id.as_str());
                if (selected || mode.is_some()) && reveal != Some(0) {
                    reveal = Some(items.len());
                }
                let composer =
                    mode.map(|mode| reply_box(self.composer.take().unwrap(), mode, palette, cx));
                items.push(self.thread(thread, selected, composer, now, palette, cx));
            }
        }
        if items.is_empty() {
            items.push(empty(
                tr(if has_threads {
                    key("comments-no-matches")
                } else {
                    key("comments-empty")
                }),
                palette,
            ));
        }
        if self.reveal_active
            && let Some(index) = reveal
        {
            self.scroll.scroll_to_item(index);
        }
        PanelList::new(
            "comments-panel",
            div()
                .id("comment-list")
                .role(Role::List)
                .aria_label(tr("comments"))
                .flex()
                .flex_col()
                .px(metrics::S8)
                .pb(metrics::S8)
                .children(items),
        )
        .tracked(self.scroll)
        .into_any_element()
    }

    fn thread(
        &self,
        thread: Thread<'_>,
        selected: bool,
        composer: Option<Div>,
        now: DateTime<Utc>,
        p: Palette,
        cx: &App,
    ) -> AnyElement {
        let id = SharedString::from(thread.id.clone());
        let collapsed = thread.resolved && self.expanded != Some(id.as_ref()) && composer.is_none();
        let (kind, glyph, family) = thread.kind.style();
        let ink = if thread.resolved {
            p.muted
        } else {
            family.color(p)
        };
        let mut args = FluentArgs::new();
        args.set("kind", tr(kind).to_string());
        args.set("date", thread.created.label(now).to_string());
        let meta = tr_args("comment-metadata", &args);
        let quote = thread.quote.clone();
        let quote_preview = |quote: SharedString, lines| {
            div()
                .id("comment-quote")
                .test_support()
                .role(Role::Label)
                .aria_label(quote.clone())
                .child(QuotePreview {
                    quote,
                    // Both list and row insets, plus the gap next to the badge.
                    width: px(self.width) - metrics::S8 * 5 - metrics::control(cx),
                    lines,
                    color: p.muted,
                })
        };
        let author = SharedString::from(thread.root.author.to_owned());
        let text = SharedString::from(thread.root.text.to_owned());
        let mut description = FluentArgs::new();
        description.set("author", author.as_ref());
        description.set("metadata", meta.as_ref());
        let description = tr_args("comment-accessibility-description", &description);
        let select = self.on_select.clone();
        let select_id = id.clone();
        let accessible_select = select.clone();
        let accessible_id = id.clone();
        let row = div()
            .id(SharedString::from(format!("comment-select-{id}")))
            .role(Role::ListItem)
            .aria_label(if text.is_empty() {
                quote.clone().unwrap_or_else(|| author.clone())
            } else {
                text.clone()
            })
            .aria_selected(selected)
            .aria_description(description)
            .when(thread.resolved, |row| {
                let select = select.clone();
                let id = id.clone();
                row.aria_expanded(!collapsed).on_a11y_action(
                    if collapsed {
                        AccessibleAction::Expand
                    } else {
                        AccessibleAction::Collapse
                    },
                    move |_, window, cx| select(&id, false, window, cx),
                )
            })
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                accessible_select(&accessible_id, false, window, cx);
            })
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .on_click(move |event, window, cx| {
                select(
                    &select_id,
                    matches!(event, ClickEvent::Mouse(_)),
                    window,
                    cx,
                )
            })
            .group("comment-thread")
            .border_b(metrics::SEPARATOR)
            .border_color(p.border)
            .focus_visible(|style| style.border_color(p.accent_ink))
            .when(selected, |row| row.bg(p.selection))
            .hover(|style| if selected { style } else { style.bg(p.hover) })
            .px(metrics::S8)
            .py(metrics::S8)
            .flex()
            .gap(metrics::S8)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(metrics::control(cx))
                    .rounded(metrics::RADIUS_FULL)
                    .flex_shrink_0()
                    .bg(ink.opacity(0.16))
                    .child(icon(glyph, metrics::ICON, ink)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(Pixels::ZERO)
                    .gap(metrics::S4)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div().flex_1().min_w(Pixels::ZERO).child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .when(thread.resolved, |name| name.text_color(p.muted))
                                        .truncate()
                                        .child(author),
                                ),
                            )
                            .when(thread.resolved, |row| {
                                row.child(icon(
                                    if collapsed {
                                        regular::CHEVRON_RIGHT
                                    } else {
                                        regular::CHEVRON_DOWN
                                    },
                                    metrics::SMALL_ICON,
                                    p.muted,
                                ))
                            })
                            .when(!thread.actions.is_empty(), |row| {
                                row.child(self.actions(&thread, selected, p, cx))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(metrics::S4)
                            .text_size(metrics::text_small(cx))
                            .text_color(p.muted)
                            .child(meta)
                            .when(thread.resolved, |row| {
                                row.child(metadata_status(tr("comment-resolved")))
                            })
                            .when(!thread.attached, |row| {
                                row.child(metadata_status(tr("comment-detached")))
                            })
                            .when_some(thread.shared, |row, shared| {
                                row.child(metadata_status(tr(if shared {
                                    key("comment-shared")
                                } else {
                                    key("comment-internal")
                                })))
                            }),
                    )
                    .when(collapsed, |body| {
                        if text.is_empty() {
                            body.children(quote.clone().map(|quote| quote_preview(quote, 1)))
                        } else {
                            body.child(div().text_color(p.muted).truncate().child(text.clone()))
                        }
                    })
                    .when(!collapsed, |body| {
                        body.when_some(quote, |body, quote| body.child(quote_preview(quote, 2)))
                            .when(!text.is_empty(), |body| {
                                body.child(div().child(text.clone().test_text(text)))
                            })
                            .when(!thread.replies.is_empty(), |body| {
                                body.child(
                                    div()
                                        .mt(metrics::S4)
                                        .pl(metrics::S8)
                                        .border_l(metrics::SEPARATOR)
                                        .border_color(p.border)
                                        .flex()
                                        .flex_col()
                                        .gap(metrics::S8)
                                        .text_size(metrics::text_small(cx))
                                        .children(thread.replies.iter().enumerate().map(
                                            |(index, reply)| {
                                                let text =
                                                    SharedString::from(reply.text.to_owned());
                                                let mut args = FluentArgs::new();
                                                args.set("author", reply.author);
                                                div()
                                                    .id(("comment-reply", index))
                                                    .role(Role::Group)
                                                    .aria_label(tr_args(
                                                        "comment-accessibility-reply",
                                                        &args,
                                                    ))
                                                    .child(
                                                        div()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .child(reply.author.to_owned()),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("reply-text")
                                                            .role(Role::Label)
                                                            .aria_label(text.clone())
                                                            .text_color(p.muted)
                                                            .child(text.clone().test_text(text)),
                                                    )
                                            },
                                        )),
                                )
                            })
                            .children(composer.map(|composer| {
                                composer
                                    .id("inline-comment-composer")
                                    .test_support()
                                    .on_click(|_, _, cx| cx.stop_propagation())
                            }))
                    }),
            );
        FocusRow::new(
            SharedString::from(format!("comment-focus-{id}")),
            row,
            self.scroll,
        )
        .tab_stop()
        .into_any_element()
    }

    fn actions(
        &self,
        thread: &Thread<'_>,
        selected: bool,
        p: Palette,
        cx: &App,
    ) -> impl IntoElement {
        let actions: Vec<_> = thread
            .actions
            .iter()
            .map(|&action| (action, action.style(thread)))
            .collect();
        let share_label = thread.share_label.clone();
        let invoke = {
            let change = self.on_change.clone();
            let id = thread.id.clone();
            Rc::new(move |action, window: &mut Window, cx: &mut App| {
                change(&id, action, window, cx)
            })
        };
        let control = |key, glyph| {
            button(SharedString::from(format!("{key}-{}", thread.id)), p, cx)
                .w(metrics::control_small(cx))
                .h(metrics::control_small(cx))
                .p(Pixels::ZERO)
                .accessibility_label(tr(key))
                .tooltip(tr(key))
                .child(icon(glyph, metrics::SMALL_ICON, p.muted))
        };
        div()
            .id("comment-actions-row")
            .on_click(|_, _, cx| cx.stop_propagation())
            .flex()
            .flex_shrink_0()
            .when(!selected, |row| {
                row.invisible()
                    .w(Pixels::ZERO)
                    .group_hover("comment-thread", |style| style.visible().w_auto())
            })
            .children(
                actions
                    .iter()
                    .filter(|(action, _)| *action != ThreadAction::Share)
                    .map(|&(action, (key, glyph))| {
                        let invoke = invoke.clone();
                        control(key, glyph)
                            .on_click(move |_, window, cx| invoke(action, window, cx))
                    }),
            )
            .child(
                control(key("comment-actions"), regular::MORE_HORIZONTAL)
                    .menu_trigger()
                    .dropdown_menu(move |menu, _, _| {
                        actions.iter().fold(menu, |menu, &(action, (key, glyph))| {
                            let invoke = invoke.clone();
                            let label = if action == ThreadAction::Share {
                                share_label.clone().unwrap_or_else(|| tr(key))
                            } else {
                                tr(key)
                            };
                            menu.item(
                                PopupMenuItem::new(label)
                                    .icon(icon(glyph, metrics::ICON, p.muted))
                                    .on_click(move |_, window, cx| invoke(action, window, cx)),
                            )
                        })
                    }),
            )
    }
}
