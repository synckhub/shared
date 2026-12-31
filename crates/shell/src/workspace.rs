//! The frame of a window, which all apps share.
use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::{
    base::TestTextExt,
    component::{
        ActiveTheme as _, Selectable as _,
        button::{Button, ButtonCustomVariant, ButtonVariants as _},
        menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    },
    prelude::*,
    *,
};

use crate::{
    icons::regular,
    l10n::tr,
    metrics,
    palette::{CommandFamily, Palette},
    panels::{Column, Fitted, SidebarSide},
    ribbon::{Ends, page_controls},
    title_bar::{AppTitle, TitleBar, TitleTab},
    updates,
    widgets::{ButtonLabel as _, CommandIcon, button, icon},
};

/// Commands go to what has the focus, so something always has it. When that
/// disappears, what is around it takes the focus, or else the document.
/// `root` is the focus of the whole window.
pub fn keep_focus<W: 'static>(
    root: &FocusHandle,
    focus_document: fn(&W, &mut Window, &mut App),
    window: &mut Window,
    cx: &mut Context<W>,
) {
    let root = root.clone();
    cx.on_focus_lost(window, move |_, window, cx| {
        let ancestor = window
            .focus_lost_restore_target(cx)
            .filter(|focus| focus != &root);
        // A focused control may disappear when a panel action removes its
        // row. Let any explicit focus move settle before choosing a fallback.
        cx.defer_in(window, move |workspace, window, cx| {
            if window
                .focused(cx)
                .is_some_and(|focus| focus.is_rendered(window))
            {
                return;
            }
            match ancestor.filter(|focus| focus.is_rendered(window)) {
                Some(focus) => focus.focus(window, cx),
                None => focus_document(workspace, window, cx),
            }
        });
    })
    .detach();
}

/// The shell owns the window frame. The app supplies document and auxiliary views
/// and handles actions that change its items.
pub trait Workspace: Sized + 'static {
    type Tab: Copy + PartialEq + 'static;

    fn activate_tab(&mut self, tab: Self::Tab, window: &mut Window, cx: &mut Context<Self>);
    fn close_tab(&mut self, tab: Self::Tab, window: &mut Window, cx: &mut Context<Self>);
    fn move_tab(&mut self, from: Self::Tab, to: Self::Tab, cx: &mut Context<Self>);
    fn double_click_tab(&mut self, _: Self::Tab, _: &mut Window, _: &mut Context<Self>) {}
    fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>);
    fn reveal_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>);
    fn reveal_in_workspace_label() -> SharedString;
    fn reveal_path_on_disk(&mut self, path: &Path, cx: &mut Context<Self>);
    fn cancel_resize(&mut self);
    fn resize_sidebar(
        &mut self,
        column: Column,
        x: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    );
    fn finish_sidebar_resize(&mut self, window: &Window, cx: &mut Context<Self>);
}

pub fn window_palette(window: &Window, cx: &App) -> Palette {
    let palette = Palette::interface(cx);
    if window.is_window_active() {
        palette
    } else {
        palette.inactive()
    }
}

pub struct WindowFrame<'a, T> {
    pub focus: &'a FocusHandle,
    pub key_context: &'static str,
    pub app: AppTitle,
    pub title: WindowTabs<T>,
    pub notice: Option<SharedString>,
    /// Only while a panel is open there.
    pub left: Option<Side>,
    pub right: Option<Side>,
    pub body: Body<'a>,
    pub widths: Fitted,
    pub status: AnyElement,
    pub overlay: Option<AnyElement>,
    /// What looks for an update, or restarts into the one that is ready.
    pub update: Box<dyn Action>,
}

impl<T: Copy + PartialEq + 'static> WindowFrame<'_, T> {
    pub fn render<W: Workspace<Tab = T>>(
        self,
        p: Palette,
        window: &Window,
        cx: &Context<W>,
    ) -> Div {
        let widths = self.widths;
        // The panels of a side stand beside the ribbon and the page, from the title bar down, with
        // their icons at the edge of the window.
        let column = |side: SidebarSide, parts: Side| {
            div()
                .flex()
                .when(side == SidebarSide::Right, |column| {
                    column.flex_row_reverse()
                })
                .flex_shrink_0()
                .h_full()
                .w(widths.at(side))
                .child(parts.rail)
                .children(parts.apart)
                .children(parts.sidebar)
        };
        let left = self.left.map(|parts| column(SidebarSide::Left, parts));
        let right = self.right.map(|parts| column(SidebarSide::Right, parts));
        let finish_resize =
            |workspace: &mut W, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<W>| {
                if event.button == MouseButton::Left {
                    workspace.finish_sidebar_resize(window, cx);
                }
            };
        // The open tab is one with what is below it.
        let (open, card) = match (&self.notice, &self.body.top) {
            (None, Top::Ribbon(_)) => (p.ribbon, Some(widths.at(SidebarSide::Left) + metrics::S8)),
            _ => (p.surround, None),
        };
        let (title, is_joined) =
            (self.title).render(self.app, widths.before_tabs(), open, card, p, window, cx);
        let notice = self.notice.map(|notice| {
            div()
                .id("missing-workspace-folder")
                .test_support()
                .px(metrics::PANEL_PAD)
                .py(metrics::S8)
                .bg(p.surround)
                .child(notice.clone().test_text(notice))
        });
        div()
            .relative()
            .track_focus(self.focus)
            .key_context(self.key_context)
            .size_full()
            .flex()
            .flex_col()
            .font_family(cx.theme().font_family.clone())
            .capture_key_down(cx.listener(|workspace, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && cx.stop_active_drag(window) {
                    workspace.cancel_resize();
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_drag_move(
                cx.listener(|workspace, event: &DragMoveEvent<Column>, window, cx| {
                    workspace.resize_sidebar(*event.drag(cx), event.event.position.x, window, cx);
                }),
            )
            .capture_any_mouse_up(cx.listener(finish_resize))
            .on_mouse_up_out(MouseButton::Left, cx.listener(finish_resize))
            .text_size(metrics::text(cx))
            .text_color(p.ink)
            .bg(p.paper)
            .child(
                div()
                    .id("workspace-content")
                    .role(Role::Group)
                    .size_full()
                    .flex()
                    .flex_col()
                    .when(self.overlay.is_some(), |body| {
                        body.a11y_synthetic_children(|tree| tree.parent_node().set_hidden())
                    })
                    .child(title)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h(Pixels::ZERO)
                            .children(left)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w(Pixels::ZERO)
                                    .h_full()
                                    .when(card.is_none(), |column| column.bg(p.surround))
                                    .children(notice)
                                    .child(self.body.render(is_joined, p, cx))
                                    .child(self.status),
                            )
                            .children(right),
                    ),
            )
            .children(self.overlay)
            .children(updates::question(self.update, p, cx))
    }
}

/// A second column beside the document's. What is above the content runs across
/// both, between the ribbon and the content of each, so they start level. The
/// two parts set their own width, which is the same.
pub struct Beside {
    pub ribbon: AnyElement,
    pub content: AnyElement,
}

/// What is open at a side of the window.
pub struct Side {
    pub rail: AnyElement,
    /// The panel that opens beside the others.
    pub apart: Option<AnyElement>,
    pub sidebar: Option<AnyElement>,
}

pub struct Body<'a> {
    /// Where a dragged panel lands on a closed side.
    pub closed_sides: Vec<AnyElement>,
    pub top: Top,
    pub above_content: Option<AnyElement>,
    pub content: AnyElement,
    pub beside: Option<Beside>,
    pub auxiliary_focus: Option<&'a FocusHandle>,
}

/// What is over the page.
pub enum Top {
    Ribbon(AnyElement),
    /// What the ribbon has beside its names, where there is none.
    Controls(Ends, Vec<AnyElement>),
}

impl Body<'_> {
    /// `is_joined`: the open tab goes on straight at the left edge of the ribbon.
    pub fn render(self, is_joined: bool, p: Palette, cx: &App) -> impl IntoElement {
        let (beside_ribbon, beside) = self
            .beside
            .map(|beside| (beside.ribbon, beside.content))
            .unzip();
        div()
            .id("workspace-body")
            .relative()
            .flex()
            .flex_1()
            .min_h(Pixels::ZERO)
            .overflow_hidden()
            .child(
                div()
                    .id("document-column")
                    .test_support()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(Pixels::ZERO)
                    // The title bar paints what is behind the open tab there. The shadow of the
                    // card ends here, or it would lie on the foot of that tab.
                    .when(matches!(self.top, Top::Ribbon(_)), |column| {
                        column.mt(metrics::RIBBON_GAP).overflow_hidden()
                    })
                    .bg(p.surround)
                    .child(match self.top {
                        // One card, also for the two ribbons of a text and its output. The open
                        // tab runs into it.
                        Top::Ribbon(ribbon) => div()
                            .relative()
                            .flex()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .absolute()
                                    .inset(metrics::S8)
                                    .top(Pixels::ZERO)
                                    .rounded(metrics::RADIUS_CARD)
                                    .when(is_joined, |card| card.rounded_tl(Pixels::ZERO))
                                    .bg(p.ribbon)
                                    .shadow_sm(),
                            )
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_w(Pixels::ZERO)
                                    .child(ribbon)
                                    .when(beside_ribbon.is_some(), |ribbon| {
                                        ribbon.child(
                                            div()
                                                .absolute()
                                                .top(metrics::S8)
                                                .bottom(metrics::S16)
                                                .right(Pixels::ZERO)
                                                .w(metrics::SEPARATOR)
                                                .bg(p.border),
                                        )
                                    }),
                            )
                            .children(beside_ribbon),
                        Top::Controls(ends, controls) => div()
                            .flex()
                            .flex_shrink_0()
                            .h(metrics::PANEL_HEADER)
                            .px(metrics::S8)
                            .items_center()
                            .children(ends.left)
                            .child(page_controls(controls, cx).ml_auto())
                            .children(ends.right),
                    })
                    .children(self.above_content)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h(Pixels::ZERO)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(Pixels::ZERO)
                                    .relative()
                                    .when_some(self.auxiliary_focus, |content, focus| {
                                        content.track_focus(focus)
                                    })
                                    .child(self.content),
                            )
                            .children(beside),
                    ),
            )
            .children(self.closed_sides)
    }
}

pub struct WindowTabs<T> {
    pub tabs: Vec<TitleTab<T>>,
    pub active: Option<T>,
    /// Windows only: the app menu, at the far left.
    pub app_menu: Option<AnyElement>,
    pub leading: Vec<AnyElement>,
    pub trailing: Vec<AnyElement>,
    pub update: Option<AnyElement>,
    pub close_action: Box<dyn Action>,
}

impl<T: Copy + PartialEq + 'static> WindowTabs<T> {
    pub fn render<W: Workspace<Tab = T>>(
        self,
        app: AppTitle,
        pane: Pixels,
        open: Hsla,
        card: Option<Pixels>,
        p: Palette,
        window: &Window,
        cx: &Context<W>,
    ) -> (impl IntoElement, bool) {
        let workspace = cx.weak_entity();
        let handler = |apply: fn(&mut W, T, &mut Window, &mut Context<W>)| {
            let workspace = workspace.clone();
            Rc::new(move |tab, window: &mut Window, cx: &mut App| {
                workspace
                    .update(cx, |workspace, cx| apply(workspace, tab, window, cx))
                    .ok();
            })
        };
        TitleBar {
            menu: self.app_menu,
            app,
            tabs: self.tabs,
            active: self.active,
            leading: self.leading,
            pane,
            open,
            card,
            trailing: self.trailing,
            update: self.update,
            close_action: self.close_action,
            on_activate: handler(W::activate_tab),
            on_close: handler(W::close_tab),
            on_double_click: handler(W::double_click_tab),
            on_move: Rc::new(move |from, to, _, cx| {
                workspace
                    .update(cx, |workspace, cx| workspace.move_tab(from, to, cx))
                    .ok();
            }),
        }
        .render(p, window, cx)
    }
}

pub fn path_name(path: &Path) -> SharedString {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
        .into()
}

pub fn path_text(path: &Path) -> SharedString {
    path.to_string_lossy().into_owned().into()
}

/// One of a few views, by its icon: each control with its icon, and whether it
/// is the one that shows.
pub fn view_switcher(
    controls: impl IntoIterator<Item = (Button, &'static str, bool)>,
    p: Palette,
) -> Div {
    let controls = controls.into_iter().map(|(control, glyph, is_on)| {
        control
            .size(metrics::control_mini())
            .p(Pixels::ZERO)
            .rounded(metrics::RADIUS)
            .toggled(is_on)
            .when(is_on, |control| control.bg(p.paper).selected(true))
            .child(icon(glyph, metrics::ICON, p.ink))
    });
    div()
        .flex()
        .flex_shrink_0()
        .p(metrics::S2)
        .rounded(metrics::RADIUS_POPOVER)
        .bg(p.panel_step)
        .children(controls)
}

/// The colours of the title bar the other way round, so that it is seen there.
pub fn restart_button(tip: SharedString, p: Palette, cx: &App) -> Button {
    button("restart-to-update", p, cx)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(p.title_ink)
                .foreground(p.title)
                .hover(p.title_ink.opacity(0.85))
                .active(p.title_ink.opacity(0.7)),
        )
        .bg(p.title_ink)
        .text_color(p.title)
        .h(metrics::control_mini() + metrics::S2)
        .max_w(metrics::TITLE_UPDATE_WIDTH)
        .px(metrics::S8)
        .font_weight(FontWeight::SEMIBOLD)
        .flex_shrink_0()
        .label_text(tr("update-ready"), cx)
        .tooltip(tip)
}

pub fn status_bar(p: Palette, state: Option<SharedString>, cx: &App) -> Div {
    div()
        .h(metrics::STATUS_BAR)
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(metrics::S12)
        .px(metrics::PANEL_PAD)
        .border_t(metrics::SEPARATOR)
        .border_color(rgb(if p.paper == Hsla::from(rgb(0xffffff)) {
            0xd1d1d1
        } else {
            0x424242
        }))
        .bg(p.panel)
        .text_color(p.status_ink)
        .text_size(metrics::text_small(cx))
        .child(
            div()
                .flex_1()
                .min_w(Pixels::ZERO)
                .truncate()
                .when_some(state, |status, message| {
                    status.child(message.clone().test_text(message))
                }),
        )
}

#[derive(Clone, Copy)]
pub enum PathAction {
    Copy,
    Reveal,
}

impl PathAction {
    pub fn label(self) -> SharedString {
        match self {
            Self::Copy => tr("copy-path"),
            Self::Reveal => reveal_label(),
        }
    }

    pub fn icon(self, p: Palette) -> CommandIcon {
        let glyph = match self {
            Self::Copy => regular::COPY,
            Self::Reveal => regular::FOLDER_OPEN,
        };
        CommandIcon::new(glyph, CommandFamily::Blue, p)
    }
}

pub fn reveal_label() -> SharedString {
    if cfg!(target_os = "macos") {
        tr("reveal-finder")
    } else {
        tr("reveal-explorer")
    }
}

pub fn path_menu<W: Workspace>(
    element: impl ContextMenuExt + Element,
    path: PathBuf,
    p: Palette,
    workspace: WeakEntity<W>,
) -> impl IntoElement {
    element.context_menu(move |menu, _, _| path_items(menu, &path, p, &workspace))
}

/// What one can do with any file, for a menu that has more.
pub fn path_items<W: Workspace>(
    menu: PopupMenu,
    path: &Path,
    p: Palette,
    workspace: &WeakEntity<W>,
) -> PopupMenu {
    let copy = path_text(path);
    let in_app = path.to_owned();
    let on_disk = path.to_owned();
    let workspace_for_app = workspace.clone();
    let workspace_for_disk = workspace.clone();
    menu.item(
        PopupMenuItem::new(PathAction::Copy.label())
            .icon(PathAction::Copy.icon(p).menu())
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy.to_string()));
            }),
    )
    .item(
        PopupMenuItem::new(W::reveal_in_workspace_label())
            .icon(CommandIcon::new(regular::DOCUMENT_MULTIPLE, CommandFamily::Neutral, p).menu())
            .on_click(move |_, window, cx| {
                workspace_for_app
                    .update(cx, |workspace, cx| {
                        workspace.reveal_path(in_app.clone(), window, cx);
                    })
                    .ok();
            }),
    )
    .item(
        PopupMenuItem::new(PathAction::Reveal.label())
            .icon(PathAction::Reveal.icon(p).menu())
            .on_click(move |_, _, cx| {
                workspace_for_disk
                    .update(cx, |workspace, cx| {
                        workspace.reveal_path_on_disk(&on_disk, cx);
                    })
                    .ok();
            }),
    )
}

#[cfg(target_os = "windows")]
pub fn windows_menu(
    title: SharedString,
    p: Palette,
    cx: &App,
    menu: impl Fn(
        gpui_kit::component::menu::PopupMenu,
        &mut Window,
        &mut Context<gpui_kit::component::menu::PopupMenu>,
    ) -> gpui_kit::component::menu::PopupMenu
    + 'static,
) -> impl IntoElement {
    use crate::widgets::MenuTrigger as _;
    use gpui_kit::component::menu::DropdownMenu;
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(metrics::APP_MENU_WIDTH)
        .h(metrics::TAB_HEIGHT)
        .child(
            crate::title_bar::title_button("app-menu", p, cx)
                .size(metrics::control_small(cx))
                .p(Pixels::ZERO)
                .tooltip(title.clone())
                .accessibility_label(title)
                .child(icon(regular::LINE_HORIZONTAL_3, metrics::ICON, p.title_ink))
                .menu_trigger()
                .dropdown_menu(menu),
        )
}
