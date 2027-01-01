//! The settings window over an app: sections on the left, a search across all
//! of them, and what each setting does. An app adds its own pages.
use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    rc::Rc,
};

use fluent_bundle::FluentArgs;
use gpui_kit::{
    component::{
        ActiveTheme as _, Selectable, Sizable,
        button::Button,
        input::{InputEvent, InputState},
        kbd::Kbd,
        menu::{DropdownMenu, PopupMenuItem},
        switch::Switch,
    },
    prelude::*,
    *,
};

use crate::{
    agent::{AssistantSettings, Assistants, Problem, Provider, ProviderUi as _, account_label},
    dictation::{Engine, SYSTEM_DICTATION, engine_name},
    icons::regular,
    l10n::{tr, tr_args},
    metrics,
    palette::Palette,
    picker::{OverlayFrame, overlay},
    scrollbar::{FocusRow, PanelList},
    settings::{
        AccentColor, Appearance, InterfaceFont, InterfaceSize, InterfaceText, Settings,
        default_author,
    },
    statistics, updates,
    widgets::{ButtonLabel as _, MenuTrigger as _, button, icon, input},
    workspace::reveal_label,
};

pub trait SettingsWorkspace: Sized + 'static {
    type Settings: Settings;
    const NAME: &'static str;
    const VERSION: &'static str;

    fn change_settings(
        &mut self,
        change: impl FnOnce(&mut Self::Settings),
        window: &Window,
        cx: &mut Context<Self>,
    );
    fn access_settings_file(&mut self, reveal: bool, window: &Window, cx: &mut Context<Self>);
    fn settings_view(&mut self) -> Option<&mut SettingsView>;
    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// The file of the user's own shortcuts. None for a window that keeps
    /// nothing.
    fn keymap_path(&self) -> Option<PathBuf>;
    fn settings_error(&mut self, path: &Path, error: io::Error, cx: &mut Context<Self>);
}

/// The page where the assistants are connected.
pub const ASSISTANTS: &str = "assistants";

type Change<S> = Rc<dyn Fn(&mut S)>;

/// The name of a setting and what it does.
pub struct Named {
    pub key: &'static str,
    pub title: SharedString,
    pub about: SharedString,
}

pub fn named(key: &'static str, title: SharedString, about: SharedString) -> Named {
    Named { key, title, about }
}

pub struct Row<S> {
    name: Named,
    icon: Option<&'static str>,
    /// More words that find this setting, such as its choices.
    words: String,
    control: Option<AnyElement>,
    /// What stands under it, as wide as the row.
    below: Option<AnyElement>,
    /// Puts the default back. None while the setting has it.
    reset: Option<Change<S>>,
}

impl<S> Row<S> {
    pub fn new(name: Named, control: impl IntoElement) -> Self {
        Self {
            control: Some(control.into_any_element()),
            ..Self::text(name)
        }
    }

    /// Says something, with nothing to set.
    pub fn text(name: Named) -> Self {
        Self {
            name,
            icon: None,
            words: String::new(),
            control: None,
            below: None,
            reset: None,
        }
    }

    pub fn icon(mut self, glyph: &'static str) -> Self {
        self.icon = Some(glyph);
        self
    }

    fn below(mut self, below: Option<impl IntoElement>) -> Self {
        self.below = below.map(IntoElement::into_any_element);
        self
    }

    pub fn words(mut self, words: impl Into<String>) -> Self {
        self.words = words.into();
        self
    }

    pub fn reset(mut self, changed: bool, reset: impl Fn(&mut S) + 'static) -> Self {
        self.reset = changed.then(|| Rc::new(reset) as Change<S>);
        self
    }
}

pub struct Group<S> {
    pub title: SharedString,
    pub rows: Vec<Row<S>>,
}

pub fn group<S>(title: SharedString, rows: impl IntoIterator<Item = Row<S>>) -> Group<S> {
    Group {
        title,
        rows: rows.into_iter().collect(),
    }
}

pub struct Page<S> {
    pub key: &'static str,
    pub title: SharedString,
    pub glyph: &'static str,
    pub groups: Vec<Group<S>>,
}

impl<S> Page<S> {
    /// Keeps the settings that every word of a search finds, by their own
    /// text or by the heading they stand under.
    fn search(mut self, words: &[String]) -> Self {
        for group in &mut self.groups {
            let heading = format!("{} {}", self.title, group.title);
            group.rows.retain(|row| {
                let text = format!(
                    "{heading} {} {} {}",
                    row.name.title, row.name.about, row.words
                )
                .to_lowercase();
                words.iter().all(|word| text.contains(word.as_str()))
            });
        }
        self.groups.retain(|group| !group.rows.is_empty());
        self
    }
}

pub struct SettingsView {
    focus: FocusHandle,
    search: Entity<InputState>,
    author: Entity<InputState>,
    page: Option<&'static str>,
    /// What is sent as statistics is open.
    shows_reports: bool,
    scroll: ScrollHandle,
    _subscriptions: [Subscription; 2],
}

impl SettingsView {
    pub fn new<W: SettingsWorkspace>(window: &mut Window, cx: &mut Context<W>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("settings-search")));
        let author = cx.global::<W::Settings>().interface().author.clone();
        let author = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(author)
                .placeholder(default_author())
        });
        let subscriptions = [
            cx.subscribe_in(&search, window, |workspace: &mut W, _, event, _, cx| {
                if matches!(event, InputEvent::Change)
                    && let Some(view) = workspace.settings_view()
                {
                    view.scroll.set_offset(Point::default());
                    cx.notify();
                }
            }),
            cx.subscribe_in(
                &author,
                window,
                |workspace: &mut W, input, event, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        let author = input.read(cx).value().trim().to_owned();
                        workspace.change_settings(
                            |settings| settings.interface_mut().author = author,
                            window,
                            cx,
                        );
                    }
                },
            ),
        ];
        search.read(cx).focus_handle(cx).focus(window, cx);
        Self {
            focus: cx.focus_handle(),
            search,
            author,
            page: None,
            shows_reports: false,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    /// Gives the view the keyboard again after a dialog over it.
    pub fn refocus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    pub fn show(&mut self, page: &'static str) {
        self.page = Some(page);
        self.scroll.set_offset(Point::default());
    }

    /// The user's name and the settings file, which every app has. An app adds
    /// its own groups.
    pub fn general<W: SettingsWorkspace>(&self, p: Palette, cx: &Context<W>) -> Page<W::Settings> {
        let file = |id: &'static str, label: SharedString, reveal: bool| {
            button(id, p, cx)
                .border(metrics::SEPARATOR)
                .border_color(p.border)
                .label_text(label, cx)
                .on_click(cx.listener(move |workspace, _, window, cx| {
                    workspace.access_settings_file(reveal, window, cx);
                }))
        };
        let mut page = Page {
            key: "general",
            title: tr("settings-general"),
            glyph: regular::SETTINGS,
            groups: vec![
                group(
                    tr("settings-you"),
                    [Row::new(
                        named("author", tr("settings-name"), tr("settings-name-about")),
                        div().w(metrics::SETTINGS_SELECT_WIDTH).child(
                            input(&self.author, cx)
                                .id("settings-author")
                                .aria_label(tr("settings-name")),
                        ),
                    )],
                ),
                group(
                    tr("settings-file-group"),
                    [Row::new(
                        named("file", tr("settings-file"), tr("settings-file-about")),
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_end()
                            .gap(metrics::S8)
                            .child(file("open-settings-file", tr("open-settings-file"), false))
                            .child(file("reveal-settings-file", reveal_label(), true)),
                    )],
                ),
            ],
        };
        page.groups.extend(self.statistics(p, cx));
        page
    }

    /// The switch of the statistics, and the reports as they are sent. None in a copy that
    /// counts nothing.
    fn statistics<W: SettingsWorkspace>(
        &self,
        p: Palette,
        cx: &Context<W>,
    ) -> Option<Group<W::Settings>> {
        if !statistics::is_there() {
            return None;
        }
        let mut args = FluentArgs::new();
        args.set("app", W::NAME);
        let share = Rows { palette: p, cx }
            .toggle(
                named(
                    "settings-statistics",
                    tr("settings-statistics-share"),
                    tr_args("settings-statistics-about", &args),
                ),
                |s| s.interface().statistics,
                |s, v| s.interface_mut().statistics = v,
            )
            // Restoring the other settings never switches it on again.
            .reset(false, |_| {});
        let mut rows = vec![share];
        if cx.global::<W::Settings>().interface().statistics {
            let is_open = self.shows_reports;
            let label = if is_open {
                tr("settings-statistics-hide")
            } else {
                tr("settings-statistics-show")
            };
            let control = button("settings-statistics-show", p, cx)
                .border(metrics::SEPARATOR)
                .border_color(p.border)
                .label_text(label, cx)
                .on_click(cx.listener(|workspace, _, _, cx| {
                    if let Some(view) = workspace.settings_view() {
                        view.shows_reports = !view.shows_reports;
                        cx.notify();
                    }
                }));
            let name = named(
                "settings-statistics-reports",
                tr("settings-statistics-reports"),
                tr("settings-statistics-reports-about"),
            );
            let reports = is_open.then(|| statistics::reports(cx)).flatten();
            let below = reports.map(|(last, next)| {
                let last = last.map_or_else(|| tr("settings-statistics-none"), SharedString::from);
                div().flex().flex_col().gap(metrics::S12).children(
                    [
                        (tr("settings-statistics-last"), last),
                        (tr("settings-statistics-next"), next.into()),
                    ]
                    .map(|(title, report)| {
                        div().child(title).child(
                            div()
                                .mt(metrics::S4)
                                .p(metrics::S8)
                                .rounded(metrics::RADIUS)
                                .bg(p.panel)
                                .font_family(cx.theme().mono_font_family.clone())
                                .text_size(metrics::text_small(cx))
                                .child(report),
                        )
                    }),
                )
            });
            rows.push(Row::new(name, control).below(below));
        }
        Some(group(tr("settings-statistics"), rows))
    }

    pub fn appearance<W: SettingsWorkspace>(
        &self,
        p: Palette,
        cx: &Context<W>,
    ) -> Page<W::Settings> {
        let rows = Rows { palette: p, cx };
        Page {
            key: "appearance",
            title: tr("appearance"),
            glyph: regular::APPEARANCE,
            groups: vec![
                group(
                    tr("settings-colours"),
                    [
                        rows.choice(
                            named("theme", tr("theme"), tr("theme-about")),
                            |s| s.interface().appearance,
                            Appearance::ALL,
                            Appearance::label,
                            |s, v| s.interface_mut().appearance = v,
                        ),
                        rows.choice(
                            named("accent-color", tr("accent-color"), tr("accent-color-about")),
                            |s| s.interface().accent_color,
                            W::Settings::ACCENTS,
                            AccentColor::label,
                            |s, v| s.interface_mut().accent_color = v,
                        ),
                        rows.choice(
                            named(
                                "interface-text",
                                tr("interface-text"),
                                SharedString::default(),
                            ),
                            |s| s.interface().interface_text,
                            InterfaceText::ALL,
                            InterfaceText::label,
                            |s, v| s.interface_mut().interface_text = v,
                        ),
                    ],
                ),
                group(
                    tr("settings-interface"),
                    [
                        rows.choice(
                            named(
                                "interface-font",
                                tr("interface-font"),
                                tr("interface-font-about"),
                            ),
                            |s| s.interface().interface_font,
                            InterfaceFont::ALL,
                            InterfaceFont::label,
                            |s, v| s.interface_mut().interface_font = v,
                        ),
                        rows.choice(
                            named(
                                "interface-size",
                                tr("interface-size"),
                                SharedString::default(),
                            ),
                            |s| s.interface().interface_size,
                            InterfaceSize::ALL,
                            InterfaceSize::label,
                            |s, v| s.interface_mut().interface_size = v,
                        ),
                    ],
                ),
            ],
        }
    }

    pub fn render<W: SettingsWorkspace>(
        &self,
        pages: Vec<Page<W::Settings>>,
        p: Palette,
        window: &Window,
        cx: &Context<W>,
    ) -> AnyElement {
        let query = self.search.read(cx).value().to_lowercase();
        let words: Vec<_> = query.split_whitespace().map(str::to_owned).collect();
        let current = self.page.unwrap_or(pages[0].key);
        let navigation = div()
            .id("settings-pages")
            .role(Role::Navigation)
            .aria_label(tr("settings-pages"))
            .flex()
            .flex_col()
            .gap(metrics::S2)
            .flex_1()
            .min_h(Pixels::ZERO)
            .overflow_y_scroll()
            .children(pages.iter().map(|page| {
                let key = page.key;
                let active = words.is_empty() && key == current;
                button((ElementId::from("settings-page"), key), p, cx)
                    .w_full()
                    .flex_shrink_0()
                    .selected(active)
                    .toggled(active)
                    .accessibility_label(page.title.clone())
                    .when(active, |button| button.bg(p.selection))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(metrics::S8)
                            .text_size(metrics::text(cx))
                            .child(icon(page.glyph, metrics::ICON, p.ink))
                            .child(page.title.clone()),
                    )
                    .on_click(cx.listener(move |workspace, _, window, cx| {
                        if let Some(view) = workspace.settings_view() {
                            view.show(key);
                            let search = view.search.clone();
                            search.update(cx, |search, cx| search.set_value("", window, cx));
                            cx.notify();
                        }
                    }))
            }));
        let searching = !words.is_empty();
        let (title, groups) = if searching {
            let groups = pages
                .into_iter()
                .flat_map(|page| {
                    let page = page.search(&words);
                    let title = page.title;
                    page.groups.into_iter().map(move |mut group| {
                        let mut args = FluentArgs::new();
                        args.set("page", title.as_ref());
                        args.set("group", group.title.as_ref());
                        group.title = tr_args("settings-found-in", &args);
                        group
                    })
                })
                .collect();
            (tr("settings-results"), groups)
        } else {
            let page = pages
                .into_iter()
                .find(|page| page.key == current)
                .expect("the page is one of the app's");
            (page.title, page.groups)
        };
        let resets: Vec<_> = groups
            .iter()
            .flat_map(|group| &group.rows)
            .filter_map(|row| row.reset.clone())
            .collect();
        let empty = groups.is_empty();
        let body = div()
            .id("settings-rows")
            .px(metrics::S24)
            .pb(metrics::S24)
            .text_size(metrics::text(cx))
            .when(empty, |body| {
                body.child(
                    div()
                        .id("settings-no-match")
                        .role(Role::Status)
                        .aria_label(tr("settings-no-match"))
                        .test_support()
                        .py(metrics::S24)
                        .text_color(p.muted)
                        .child(tr("settings-no-match")),
                )
            })
            .children(groups.into_iter().map(|group| self.group(group, p, cx)));
        let content = div()
            .id("settings-view")
            .role(Role::Region)
            .aria_label(tr("settings"))
            .test_support()
            .flex()
            .w_full()
            .h((window.viewport_size().height - metrics::S32 * 2.).min(metrics::SETTINGS.height))
            .overflow_hidden()
            .rounded(metrics::RADIUS_CARD)
            .on_key_down(cx.listener(|workspace, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    workspace.settings_escape(window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(metrics::S12)
                    .w(metrics::SETTINGS_NAVIGATION)
                    .p(metrics::S12)
                    .bg(p.panel)
                    .border_r(metrics::SEPARATOR)
                    .border_color(p.border)
                    .child(
                        input(&self.search, cx)
                            .id("settings-search")
                            .aria_label(tr("settings-search"))
                            .prefix(icon(regular::SEARCH, metrics::ICON, p.muted))
                            .cleanable(true),
                    )
                    .child(navigation)
                    .child(
                        div()
                            .px(metrics::S8)
                            .text_size(metrics::text_caption(cx))
                            .text_color(p.muted)
                            .child({
                                let mut args = FluentArgs::new();
                                args.set("version", W::VERSION);
                                tr_args("settings-version", &args)
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(Pixels::ZERO)
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(metrics::S8)
                            .pl(metrics::S24)
                            .pr(metrics::S12)
                            .py(metrics::S12)
                            .child(
                                div()
                                    .id("settings-heading")
                                    .role(Role::Heading)
                                    .aria_level(1)
                                    .aria_label(title.clone())
                                    .test_support()
                                    .flex_1()
                                    .min_w(Pixels::ZERO)
                                    .truncate()
                                    .text_size(metrics::text_title(cx))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .when(!searching && !resets.is_empty(), |header| {
                                header.child(
                                    button("restore-settings", p, cx)
                                        .label_text(tr("settings-restore"), cx)
                                        .on_click(cx.listener(move |workspace, _, window, cx| {
                                            workspace.change_settings(
                                                |settings| {
                                                    for reset in &resets {
                                                        reset(settings);
                                                    }
                                                },
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                            })
                            .child(
                                button("close-settings", p, cx)
                                    .size(metrics::control(cx))
                                    .p(Pixels::ZERO)
                                    .accessibility_label(tr("settings-close"))
                                    .tooltip(tr("settings-close"))
                                    .child(icon(regular::DISMISS, metrics::ICON, p.ink))
                                    .on_click(cx.listener(|workspace, _, window, cx| {
                                        workspace.close_settings(window, cx)
                                    })),
                            ),
                    )
                    .child(PanelList::new("settings-scroll", body).tracked(&self.scroll)),
            );
        overlay(
            OverlayFrame {
                title: tr("settings"),
                anchored: false,
                width: metrics::SETTINGS.width,
                focus: &self.focus,
                content: content.into_any_element(),
            },
            p,
            cx.listener(|workspace, _, window, cx| workspace.close_settings(window, cx)),
            // A menu or a field inside answers Escape first. The frame itself
            // has the focus after a click between the settings.
            cx.listener(|workspace, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape"
                    && workspace
                        .settings_view()
                        .is_some_and(|view| view.focus.is_focused(window))
                {
                    workspace.close_settings(window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }),
        )
        .into_any_element()
    }

    fn group<W: SettingsWorkspace>(
        &self,
        group: Group<W::Settings>,
        p: Palette,
        cx: &Context<W>,
    ) -> impl IntoElement {
        let title = group.title;
        div()
            .mb(metrics::S24)
            .child(
                div()
                    .id((ElementId::from("settings-group"), title.clone()))
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(title.clone())
                    .pb(metrics::S8)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .child(title),
            )
            .child(
                div()
                    .rounded(metrics::RADIUS_CARD)
                    .border(metrics::SEPARATOR)
                    .border_color(p.border)
                    .bg(p.ribbon)
                    .children(
                        group
                            .rows
                            .into_iter()
                            .enumerate()
                            .map(|(index, row)| self.row(row, index > 0, p, cx)),
                    ),
            )
    }

    fn row<W: SettingsWorkspace>(
        &self,
        row: Row<W::Settings>,
        divided: bool,
        p: Palette,
        cx: &Context<W>,
    ) -> impl IntoElement {
        let Named { key, title, about } = row.name;
        let undo = row.reset.map(|reset| {
            let mut args = FluentArgs::new();
            args.set("setting", title.as_ref());
            button((ElementId::from("reset-setting"), key), p, cx)
                .size(metrics::control_mini())
                .p(Pixels::ZERO)
                .accessibility_label(tr_args("settings-reset-named", &args))
                .tooltip(tr("settings-reset"))
                .child(icon(
                    regular::ARROW_COUNTERCLOCKWISE,
                    metrics::SMALL_ICON,
                    p.accent_ink,
                ))
                .on_click(cx.listener(move |workspace, _, window, cx| {
                    workspace.change_settings(|settings| reset(settings), window, cx);
                }))
        });
        let below = row
            .below
            .map(|below| div().px(metrics::S16).pb(metrics::S12).child(below));
        let line = div()
            .flex()
            .items_center()
            .gap(metrics::S16)
            .min_h(metrics::BAR)
            .px(metrics::S16)
            .py(metrics::S8)
            .children(row.icon.map(|glyph| icon(glyph, metrics::RAIL_ICON, p.ink)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(Pixels::ZERO)
                    .gap(metrics::S2)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            // The arrow never moves the row.
                            .min_h(metrics::control_mini())
                            .gap(metrics::S4)
                            .child(title)
                            .children(undo),
                    )
                    .when(!about.is_empty(), |text| {
                        text.child(
                            div()
                                .text_size(metrics::text_small(cx))
                                .text_color(p.muted)
                                .child(about),
                        )
                    }),
            )
            .children(
                row.control
                    .map(|control| div().flex_shrink_0().child(control)),
            );
        let row = div()
            .id((ElementId::from("setting-row"), key))
            .when(divided, |row| {
                row.border_t(metrics::SEPARATOR).border_color(p.border)
            })
            .child(line)
            .children(below);
        FocusRow::new((ElementId::from("settings-focus"), key), row, &self.scroll)
    }
}

trait Escape: SettingsWorkspace {
    /// Clears the search first, and then closes.
    fn settings_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.settings_view() else {
            return;
        };
        let search = view.search.clone();
        if search.read(cx).value().is_empty() {
            self.close_settings(window, cx);
        } else {
            search.update(cx, |search, cx| search.set_value("", window, cx));
            search.read(cx).focus_handle(cx).focus(window, cx);
            cx.notify();
        }
    }
}

impl<W: SettingsWorkspace> Escape for W {}

/// Rows that read and change one setting.
pub struct Rows<'a, W: SettingsWorkspace> {
    pub palette: Palette,
    pub cx: &'a Context<'a, W>,
}

/// The name of the last item of a menu, and what it opens.
pub type Write<W> = (SharedString, fn(&mut W, &mut Window, &mut Context<W>));

impl<W: SettingsWorkspace> Rows<'_, W> {
    pub fn choice<T: Copy + PartialEq + 'static>(
        &self,
        name: Named,
        get: fn(&W::Settings) -> T,
        options: &[T],
        label: impl Fn(T) -> SharedString,
        set: fn(&mut W::Settings, T),
    ) -> Row<W::Settings> {
        self.choice_or(name, get, options, label, set, None)
    }

    /// A choice whose menu ends with a way to write another value.
    pub fn choice_or<T: Copy + PartialEq + 'static>(
        &self,
        name: Named,
        get: fn(&W::Settings) -> T,
        options: &[T],
        label: impl Fn(T) -> SharedString,
        set: fn(&mut W::Settings, T),
        write: Option<Write<W>>,
    ) -> Row<W::Settings> {
        let workspace = self.cx.weak_entity();
        let options: Vec<_> = options
            .iter()
            .copied()
            .map(|value| (value, label(value)))
            .collect();
        let words = options
            .iter()
            .map(|(_, label)| label.as_ref())
            .collect::<Vec<_>>()
            .join(" ");
        let p = self.palette;
        let current = get(self.cx.global::<W::Settings>());
        let default = get(&W::Settings::default());
        let value = label(current);
        let mut args = FluentArgs::new();
        args.set("setting", name.title.as_ref());
        args.set("value", value.as_ref());
        let label = tr_args("settings-choice", &args);
        let control =
            select_button(name.key, value, label, p, self.cx).dropdown_menu(move |menu, _, _| {
                let menu = options.iter().fold(menu, |menu, (value, label)| {
                    let value = *value;
                    let workspace = workspace.clone();
                    menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(value == current)
                            .on_click(move |_, window, cx| {
                                workspace
                                    .update(cx, |workspace, cx| {
                                        workspace.change_settings(
                                            |settings| set(settings, value),
                                            window,
                                            cx,
                                        );
                                    })
                                    .ok();
                            }),
                    )
                });
                let Some((label, open)) = &write else {
                    return menu;
                };
                let (open, workspace) = (*open, workspace.clone());
                menu.separator()
                    .item(
                        PopupMenuItem::new(label.clone()).on_click(move |_, window, cx| {
                            workspace
                                .update(cx, |workspace, cx| open(workspace, window, cx))
                                .ok();
                        }),
                    )
            });
        Row::new(name, control)
            .words(words)
            .reset(current != default, move |settings| set(settings, default))
    }

    pub fn toggle(
        &self,
        name: Named,
        get: fn(&W::Settings) -> bool,
        set: fn(&mut W::Settings, bool),
    ) -> Row<W::Settings> {
        let checked = get(self.cx.global::<W::Settings>());
        let default = get(&W::Settings::default());
        let control = Switch::new(name.key)
            .small()
            .checked(checked)
            .accessibility_label(name.title.clone())
            .on_change(self.cx.listener(move |workspace, &value, window, cx| {
                workspace.change_settings(|settings| set(settings, value), window, cx);
            }));
        Row::new(name, control).reset(checked != default, move |settings| set(settings, default))
    }
}

/// Whether the app keeps itself up to date, and the button that looks now.
pub fn updates<W: SettingsWorkspace>(
    check: Box<dyn Action>,
    p: Palette,
    cx: &Context<W>,
) -> Group<W::Settings> {
    let mut args = FluentArgs::new();
    args.set("app", W::NAME);
    let status = updates::status(cx).map(|status| *status.read(cx));
    let about = match status {
        None => tr_args("settings-updates-none", &args),
        Some(status) => status.message().unwrap_or_default(),
    };
    let name = named("updates", tr("settings-updates-automatic"), about);
    let row = match status {
        None => Row::text(name),
        Some(_) => Row::new(
            name,
            button("settings-check-updates", p, cx)
                .border(metrics::SEPARATOR)
                .border_color(p.border)
                .label_text(tr("check-for-updates"), cx)
                .on_click(move |_, window, cx| window.dispatch_action(check.boxed_clone(), cx)),
        ),
    };
    group(tr("settings-updates"), [row])
}

/// Whether the ribbon keeps its buttons in sight.
pub fn ribbon<W: SettingsWorkspace>(
    shows: fn(&W::Settings) -> bool,
    show: fn(&mut W::Settings, bool),
    p: Palette,
    cx: &Context<W>,
) -> Group<W::Settings> {
    let name = named(
        "settings-ribbon",
        tr("settings-ribbon"),
        tr("settings-ribbon-about"),
    );
    let row = Rows { palette: p, cx }.toggle(name, shows, show);
    group(tr("ribbon-controls"), [row])
}

/// Something that keys do, for the page of the shortcuts.
pub struct Shortcut {
    name: &'static str,
    label: SharedString,
    pub keys: SharedString,
}

impl Shortcut {
    /// A command that the user can give other keys. None without any.
    pub fn of(
        label: SharedString,
        action: &dyn Action,
        binding: Option<&KeyBinding>,
    ) -> Option<Self> {
        let keys = binding?.keystrokes().iter().map(|key| {
            Kbd::format(&Keystroke {
                modifiers: *key.modifiers(),
                key: key.key().into(),
                key_char: None,
            })
        });
        Some(Self {
            name: action.name(),
            label,
            keys: keys.collect::<Vec<_>>().join(" ").into(),
        })
    }

    /// Keys that are always the same.
    pub fn fixed(label: SharedString, keys: &'static str) -> Self {
        let keystroke = Keystroke::parse(keys).expect("keys of ours");
        Self {
            name: keys,
            label,
            keys: Kbd::format(&keystroke).into(),
        }
    }
}

/// Everything that has a shortcut. `example` is a command, as the file of the user's own shortcuts
/// names it.
pub fn shortcuts<W: SettingsWorkspace>(
    groups: impl IntoIterator<Item = (SharedString, Vec<Shortcut>)>,
    example: &'static str,
    p: Palette,
    cx: &Context<W>,
) -> Page<W::Settings> {
    let mut args = FluentArgs::new();
    args.set("app", W::NAME);
    args.set("example", example);
    let own = Row::new(
        named(
            "keymap",
            tr("settings-own-shortcuts"),
            tr_args("settings-own-shortcuts-about", &args),
        ),
        button("open-keymap", p, cx)
            .border(metrics::SEPARATOR)
            .border_color(p.border)
            .label_text(tr("settings-open-keymap"), cx)
            .on_click(cx.listener(|workspace, _, _, cx| open_keymap(workspace, cx))),
    );
    let letters = Shortcut {
        name: "ribbon-letters",
        label: tr("ribbon-letters"),
        keys: tr(match cfg!(target_os = "macos") {
            true => "key-option",
            false => "key-alt",
        }),
    };
    let groups = std::iter::once((tr("ribbon-controls"), vec![letters])).chain(groups);
    let groups = groups.filter(|(_, shortcuts)| !shortcuts.is_empty());
    let groups = groups.map(|(title, shortcuts)| {
        let rows = shortcuts.into_iter().map(|Shortcut { name, label, keys }| {
            let words = format!("{keys} {name}");
            let keys = div()
                .px(metrics::S8)
                .py(metrics::S2)
                .rounded(metrics::RADIUS)
                .border(metrics::SEPARATOR)
                .border_color(p.border)
                .bg(p.panel)
                .text_size(metrics::text_small(cx))
                .child(keys);
            Row::new(named(name, label, SharedString::default()), keys).words(words)
        });
        group(title, rows)
    });
    Page {
        key: "shortcuts",
        title: tr("settings-shortcuts"),
        glyph: regular::KEYBOARD,
        groups: std::iter::once(group(tr("settings-own"), [own]))
            .chain(groups)
            .collect(),
    }
}

/// What a new file of the user's own shortcuts holds.
const EMPTY_KEYMAP: &[u8] = b"[\n  {\n    \"bindings\": {}\n  }\n]\n";

fn open_keymap<W: SettingsWorkspace>(workspace: &mut W, cx: &mut Context<W>) {
    let Some(path) = workspace.keymap_path() else {
        return;
    };
    let folder = path.parent().map_or(Ok(()), fs::create_dir_all);
    let created = folder.and_then(|()| match fs::File::create_new(&path) {
        Ok(mut file) => file.write_all(EMPTY_KEYMAP),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    });
    match created {
        Ok(()) => cx.open_with_system(&path),
        Err(error) => workspace.settings_error(&path, error, cx),
    }
}

/// Each assistant with the account it uses, or what is left to do.
pub fn assistants<W>(p: Palette, cx: &Context<W>) -> Page<W::Settings>
where
    W: SettingsWorkspace,
    W::Settings: AssistantSettings,
{
    let rows = Provider::ALL.map(|provider| {
        let key = match provider {
            Provider::Claude => "assistant-claude",
            Provider::ChatGpt => "assistant-chatgpt",
        };
        let on = cx.global::<W::Settings>().assistants().is_on(provider);
        let answer = cx.global::<Assistants>().answer(provider);
        let action = |id: &'static str, label: SharedString| {
            button((id, provider as usize), p, cx)
                .border(metrics::SEPARATOR)
                .border_color(p.border)
                .label_text(label, cx)
        };
        let (about, action) = match answer {
            _ if !on => (SharedString::default(), None),
            None => (tr("agent-connecting"), None),
            Some(Ok(connected)) => (account_label(&connected.account), None),
            Some(Err(Problem::NotInstalled)) => {
                let install = action("assistant-install", tr("agent-install"))
                    .on_click(move |_, _, cx| cx.open_url(provider.install_page()));
                (tr("agent-not-installed"), Some(install))
            }
            Some(Err(Problem::SignedOut)) => {
                let command = provider.sign_in_command();
                let copy =
                    action("assistant-copy", tr("agent-copy-command")).on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(command.into()))
                    });
                (provider.signed_out(), Some(copy))
            }
            Some(Err(Problem::Failed(detail))) => {
                let mut args = FluentArgs::new();
                args.set("detail", detail.as_str());
                (tr_args("agent-connect-failed", &args), None)
            }
        };
        let switch = Switch::new(key)
            .small()
            .checked(on)
            .accessibility_label(provider.name())
            .on_change(cx.listener(move |workspace, &on, window, cx| {
                workspace.change_settings(
                    |settings| settings.assistants_mut().turn(provider, on),
                    window,
                    cx,
                );
            }));
        let control = div()
            .flex()
            .items_center()
            .gap(metrics::S12)
            .children(action)
            .child(switch);
        Row::new(named(key, provider.name(), about), control).icon(provider.glyph())
    });
    Page {
        key: ASSISTANTS,
        title: tr("agent"),
        glyph: regular::CHAT_SPARKLE,
        groups: vec![
            group(tr("settings-assistants"), rows),
            group(
                tr("settings-dictation"),
                dictation_engine(p, cx)
                    .into_iter()
                    .chain([dictation_languages(p, cx)]),
            ),
        ],
    }
}

/// Where there is more than one to choose from.
fn dictation_engine<W>(p: Palette, cx: &Context<W>) -> Option<Row<W::Settings>>
where
    W: SettingsWorkspace,
    W::Settings: AssistantSettings,
{
    let name = named(
        "dictation-engine",
        tr("settings-dictation-engine"),
        tr("settings-dictation-engine-about"),
    );
    (Engine::HERE.len() > 1).then(|| {
        Rows { palette: p, cx }.choice(
            name,
            |settings| settings.assistants().dictation_engine,
            Engine::HERE,
            engine_name,
            |settings, engine| {
                let assistants = settings.assistants_mut();
                assistants.dictation_engine = engine;
                match assistants.dictation.chosen() {
                    [] => engine.prepare(None),
                    chosen => chosen.iter().for_each(|tag| engine.prepare(Some(tag))),
                }
            },
        )
    })
}

/// Those that the engine knows, any number of which can be ticked.
fn dictation_languages<W>(p: Palette, cx: &Context<W>) -> Row<W::Settings>
where
    W: SettingsWorkspace,
    W::Settings: AssistantSettings,
{
    let assistants = cx.global::<W::Settings>().assistants();
    let (engine, languages) = (assistants.dictation_engine, &assistants.dictation);
    let known = cx.global::<Assistants>().dictation_languages(engine);
    let offered = engine.offered(known, languages.chosen());
    let value: SharedString = match languages.chosen() {
        [] => tr("settings-dictation-system"),
        [one] => offered
            .iter()
            .find_map(|language| (language.tag == *one).then(|| language.name.clone().into()))
            .unwrap_or_default(),
        several => several
            .iter()
            .map(|tag| languages.short(tag))
            .collect::<Vec<_>>()
            .join(", ")
            .into(),
    };
    let name = named(
        "dictation-languages",
        tr("settings-dictation-languages"),
        tr("settings-dictation-about"),
    );
    let mut args = FluentArgs::new();
    args.set("setting", name.title.as_ref());
    args.set("value", value.as_ref());
    let label = tr_args("settings-choice", &args);
    let words = offered.iter().map(|language| language.name.as_str());
    let words = words.collect::<Vec<_>>().join(" ");
    let chosen = languages.chosen().to_vec();
    let changed = !chosen.is_empty();
    let workspace = cx.weak_entity();
    let control = select_button(name.key, value, label, p, cx).dropdown_menu(move |menu, _, _| {
        let item = |name: SharedString, checked: bool, tag: Option<String>| {
            let workspace = workspace.clone();
            PopupMenuItem::new(name)
                .checked(checked)
                .on_click(move |_, window, cx| {
                    if let Some(tag) = tag.as_ref().filter(|_| !checked) {
                        engine.prepare(Some(tag));
                    }
                    let change = |settings: &mut W::Settings| {
                        let languages = &mut settings.assistants_mut().dictation;
                        match &tag {
                            Some(tag) => languages.turn(tag),
                            None => *languages = Default::default(),
                        }
                    };
                    workspace
                        .update(cx, |workspace, cx| {
                            workspace.change_settings(change, window, cx);
                        })
                        .ok();
                })
        };
        let system = item(tr("settings-dictation-system"), chosen.is_empty(), None);
        let menu = offered
            .iter()
            .fold(menu.scrollable(true).item(system), |menu, one| {
                let checked = chosen.contains(&one.tag);
                menu.item(item(
                    one.name.clone().into(),
                    checked,
                    Some(one.tag.clone()),
                ))
            });
        match engine.here() {
            Engine::Apple => menu.separator().item(
                PopupMenuItem::new(tr("settings-dictation-add"))
                    .on_click(|_, _, cx| cx.open_url(SYSTEM_DICTATION)),
            ),
            Engine::TinyAsr => menu,
        }
    });
    Row::new(name, control)
        .words(words)
        .reset(changed, |settings: &mut W::Settings| {
            settings.assistants_mut().dictation = Default::default();
        })
}

/// A value with the arrow of a menu.
pub fn select_button(
    key: &'static str,
    value: SharedString,
    label: SharedString,
    p: Palette,
    cx: &App,
) -> Button {
    button(key, p, cx)
        .w(metrics::SETTINGS_SELECT_WIDTH)
        .border(metrics::SEPARATOR)
        .border_color(p.border)
        .accessibility_label(label)
        .child(
            div()
                .flex()
                .w_full()
                .items_center()
                .justify_between()
                .text_size(metrics::text(cx))
                .child(div().min_w(Pixels::ZERO).truncate().child(value))
                .child(icon(regular::CHEVRON_DOWN, metrics::SMALL_ICON, p.muted)),
        )
        .menu_trigger()
}
