//! The panel with the files of a folder, and those that are open or recent. A
//! file can have parts, which are rows under it.
use std::{
    cell::Cell,
    collections::HashSet,
    hash::Hash,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::{
    base::{ElementExt, ObservedElement, TestTextExt},
    component::{
        Icon,
        input::{Escape, InputEvent, InputState},
        menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    },
    prelude::*,
    *,
};

use crate::{
    explorer::{
        FileFilter, FileTree, TreeRow, explorer_list, explorer_navigation, indent, rows,
        sibling_positions, tree_icon,
    },
    icons::{COLOR_FOLDER, COLOR_FOLDER_OPEN, regular},
    l10n::tr,
    metrics,
    palette::{CommandFamily, Palette},
    panels::{Column, Sidebar, SidebarSide, count_shown, panel_header},
    recents::Recent,
    scrollbar::PanelList,
    widgets::{CommandIcon, button, icon, input, menu_icon_slot, path_hint},
    workspace::{PathAction, Workspace, path_name, path_text},
};

/// A file or a folder, or a file that is open and is not saved yet.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FileKey<T> {
    Path(PathBuf),
    Unsaved(T),
}

/// What a row stands for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key<T> {
    File(FileKey<T>),
    Part(FileKey<T>, SharedString),
}

impl<T> Key<T> {
    fn file(&self) -> &FileKey<T> {
        match self {
            Self::File(file) | Self::Part(file, _) => file,
        }
    }
}

struct Row<T> {
    key: Key<T>,
    label: SharedString,
    glyph: &'static str,
    folder: bool,
    /// Whether what is in it is shown, if it can be.
    expanded: Option<bool>,
    depth: usize,
    /// The file, if it is open.
    open: Option<T>,
    active: bool,
    /// Its place among the parts of the file.
    index: usize,
    /// What stands under it, instead of what is in it.
    note: Option<SharedString>,
}

/// Something that is in a file.
#[derive(Clone, Debug)]
pub struct Part {
    /// By what the app knows it.
    pub key: SharedString,
    pub name: SharedString,
    pub glyph: &'static str,
    /// It is what one sees.
    pub active: bool,
}

pub enum Parts {
    Loading,
    Failed(SharedString),
    Loaded(Vec<Part>),
}

type Act<W> = Rc<dyn Fn(&mut W, &mut Window, &mut Context<W>)>;

/// A line of the menu of a row.
pub struct RowAction<W> {
    label: SharedString,
    icon: CommandIcon,
    keys: Option<Box<dyn Action>>,
    disabled: bool,
    act: Act<W>,
}

impl<W> RowAction<W> {
    pub fn new(
        label: SharedString,
        icon: CommandIcon,
        act: impl Fn(&mut W, &mut Window, &mut Context<W>) + 'static,
    ) -> Self {
        Self {
            label,
            icon,
            keys: None,
            disabled: false,
            act: Rc::new(act),
        }
    }

    /// The menu shows the keys of this command.
    pub fn keys(mut self, action: Box<dyn Action>) -> Self {
        self.keys = Some(action);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

struct Rename<T> {
    file: FileKey<T>,
    part: SharedString,
    input: Entity<InputState>,
    return_focus: FocusHandle,
    _events: Subscription,
}

/// The menu that the keyboard opened, and where.
struct KeyboardMenu {
    menu: Entity<PopupMenu>,
    at: Point<Pixels>,
    _events: Subscription,
}

pub struct Explorer<F, T> {
    pub tree: Option<FileTree<F>>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    selection: Option<Key<T>>,
    /// The files that show their parts.
    expanded: HashSet<FileKey<T>>,
    rename: Option<Rename<T>>,
    menu: Option<KeyboardMenu>,
    selected_bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl<F, T: Clone + Eq + Hash> Explorer<F, T> {
    pub fn new(cx: &App) -> Self {
        Self {
            tree: None,
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            selection: None,
            expanded: HashSet::new(),
            rename: None,
            menu: None,
            selected_bounds: Rc::default(),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    pub fn root(&self) -> Option<&Path> {
        self.tree.as_ref().map(|tree| tree.root.as_path())
    }

    pub fn expand(&mut self, file: FileKey<T>) {
        self.expanded.insert(file);
    }

    pub fn expanded(&self) -> impl Iterator<Item = &FileKey<T>> {
        self.expanded.iter()
    }

    pub fn expanded_paths(&self) -> Vec<PathBuf> {
        let paths = self.expanded.iter().filter_map(|file| match file {
            FileKey::Path(path) => Some(path.clone()),
            FileKey::Unsaved(_) => None,
        });
        let mut paths: Vec<_> = paths.collect();
        paths.sort();
        paths
    }

    /// The part whose row is selected.
    pub fn selected_part(&self) -> Option<(&FileKey<T>, &SharedString)> {
        match self.selection.as_ref()? {
            Key::Part(file, part) => Some((file, part)),
            Key::File(_) => None,
        }
    }

    pub fn select_part(&mut self, file: FileKey<T>, part: SharedString) {
        self.selection = Some(Key::Part(file, part));
    }

    /// A file that was saved is under its path from now on.
    pub fn moved(&mut self, from: &FileKey<T>, to: FileKey<T>) {
        if self.expanded.remove(from) {
            self.expanded.insert(to.clone());
        }
        match &mut self.selection {
            Some(Key::File(file) | Key::Part(file, _)) if file == from => *file = to,
            _ => {}
        }
    }

    /// The file was closed.
    pub fn forget(&mut self, file: &FileKey<T>) {
        if matches!(file, FileKey::Unsaved(_)) {
            self.expanded.remove(file);
        }
        if self
            .rename
            .as_ref()
            .is_some_and(|rename| rename.file == *file)
        {
            self.rename = None;
        }
    }
}

/// A file that is open, with its path if it has one.
pub struct OpenFile<T> {
    pub file: T,
    pub path: Option<PathBuf>,
    pub name: SharedString,
}

impl<T: Copy> OpenFile<T> {
    fn key(&self) -> FileKey<T> {
        match &self.path {
            Some(path) => FileKey::Path(path.clone()),
            None => FileKey::Unsaved(self.file),
        }
    }
}

pub trait ExplorerWorkspace: Workspace {
    type Files: FileFilter + 'static;
    /// By what the app knows a file that is open.
    type File: Copy + Eq + Hash + 'static;

    fn explorer(&self) -> &Explorer<Self::Files, Self::File>;
    fn explorer_mut(&mut self) -> &mut Explorer<Self::Files, Self::File>;
    fn open_files(&self) -> Vec<OpenFile<Self::File>>;
    fn active_file(&self) -> Option<Self::File>;
    fn activate_file(&mut self, file: Self::File, window: &mut Window, cx: &mut Context<Self>);
    fn close_file(&mut self, file: Self::File, window: &mut Window, cx: &mut Context<Self>);
    /// The sign of a file.
    fn glyph(path: Option<&Path>) -> &'static str;
    /// What is in a file. `None` if it is one thing by itself.
    fn parts(&self, file: &FileKey<Self::File>, cx: &App) -> Option<Parts>;
    /// The parts of a file are going to be shown, so it can be read.
    fn parts_wanted(&mut self, file: &FileKey<Self::File>, cx: &mut Context<Self>);
    fn open_part(
        &mut self,
        file: &FileKey<Self::File>,
        part: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Whether it has the name now, or gets it. If not, the app says why.
    fn rename_part(
        &mut self,
        file: &FileKey<Self::File>,
        part: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool;
    fn move_part(
        &mut self,
        file: &FileKey<Self::File>,
        part: &str,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// What the app can do with a file, or with a part of it, in groups.
    fn row_actions(
        &self,
        file: &FileKey<Self::File>,
        part: Option<&str>,
        p: Palette,
        cx: &App,
    ) -> Vec<Vec<RowAction<Self>>>;
    /// Opens the panel, without the focus.
    fn show_explorer(&mut self, window: &Window, cx: &mut Context<Self>);
    fn focus_document(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn path_error(&mut self, path: &Path, error: std::io::Error, cx: &mut Context<Self>);
}

type KeyOf<W> = Key<<W as ExplorerWorkspace>::File>;
type RowOf<W> = Row<<W as ExplorerWorkspace>::File>;

/// What is not saved, and the files of the folder, or else those that are open
/// and recent, each with its parts if it shows them.
fn all_rows<W: ExplorerWorkspace>(workspace: &W, cx: &App) -> Vec<RowOf<W>> {
    let open = workspace.open_files();
    let explorer = workspace.explorer();
    let root = explorer.root();
    let mut all = Vec::new();
    for file in open.iter().filter(|file| file.path.is_none()) {
        let row = file_row(workspace, file.key(), file.name.clone(), 0, Some(file.file));
        append(workspace, row, &mut all, cx);
    }
    let paths = open.iter().filter_map(|file| file.path.as_deref());
    let outside = root.map_or(Vec::new(), |root| {
        let outside = paths.clone().filter(|path| !path.starts_with(root));
        rows::<W::Files>(None, outside)
    });
    let paths = paths.chain(
        cx.try_global::<Recent<W::Files>>()
            .into_iter()
            .flat_map(Recent::explorer_paths)
            .map(PathBuf::as_path),
    );
    let files = rows(explorer.tree.as_ref(), paths);
    for (entry, depth) in outside.into_iter().chain(files) {
        let name = path_name(&entry.path);
        if entry.folder {
            let tree = explorer.tree.as_ref();
            let expanded = tree.is_some_and(|tree| tree.children(&entry.path).is_some());
            all.push(Row {
                key: Key::File(FileKey::Path(entry.path)),
                label: name,
                glyph: match expanded {
                    true => COLOR_FOLDER_OPEN,
                    false => COLOR_FOLDER,
                },
                folder: true,
                expanded: Some(expanded),
                depth,
                open: None,
                active: false,
                index: 0,
                note: None,
            });
            continue;
        }
        let mut shown = open.iter();
        let shown = shown.find(|file| file.path.as_ref() == Some(&entry.path));
        let file = shown.map(|file| file.file);
        let row = file_row(workspace, FileKey::Path(entry.path), name, depth, file);
        append(workspace, row, &mut all, cx);
    }
    all
}

fn file_row<W: ExplorerWorkspace>(
    workspace: &W,
    file: FileKey<W::File>,
    label: SharedString,
    depth: usize,
    open: Option<W::File>,
) -> RowOf<W> {
    let path = match &file {
        FileKey::Path(path) => Some(path.as_path()),
        FileKey::Unsaved(_) => None,
    };
    Row {
        glyph: W::glyph(path),
        key: Key::File(file),
        label,
        folder: false,
        expanded: None,
        depth,
        open,
        active: open.is_some() && open == workspace.active_file(),
        index: 0,
        note: None,
    }
}

/// A file with what is in it, if that is shown.
fn append<W: ExplorerWorkspace>(
    workspace: &W,
    mut row: RowOf<W>,
    all: &mut Vec<RowOf<W>>,
    cx: &App,
) {
    let file = row.key.file().clone();
    let Some(parts) = workspace.parts(&file, cx) else {
        all.push(row);
        return;
    };
    let is_expanded = workspace.explorer().expanded.contains(&file);
    row.expanded = Some(is_expanded);
    if !is_expanded {
        all.push(row);
        return;
    }
    let depth = row.depth + 1;
    match parts {
        Parts::Loading => row.note = Some(tr("explorer-loading")),
        Parts::Failed(error) => row.note = Some(error),
        Parts::Loaded(parts) => {
            // The row of what one sees is the active one.
            row.active &= parts.iter().all(|part| !part.active);
            all.push(row);
            all.extend(parts.into_iter().enumerate().map(|(index, part)| Row {
                key: Key::Part(file.clone(), part.key),
                label: part.name,
                glyph: part.glyph,
                folder: false,
                expanded: None,
                depth,
                open: None,
                active: part.active,
                index,
                note: None,
            }));
            return;
        }
    }
    all.push(row);
}

/// A button of the panel's header, which opens a menu.
pub fn header_menu(
    id: &'static str,
    label: SharedString,
    glyph: &'static str,
    p: Palette,
    cx: &App,
    build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
) -> AnyElement {
    let control = button(id, p, cx)
        .size(metrics::control_small(cx))
        .p(Pixels::ZERO)
        .accessibility_label(label.clone())
        .tooltip(label)
        .child(CommandIcon::new(glyph, CommandFamily::Blue, p).render(metrics::ICON));
    div()
        .id((id, 0usize))
        .child(crate::ribbon::dropdown(
            control,
            id,
            Anchor::TopLeft,
            cx,
            build,
        ))
        .into_any_element()
}

/// Adds what was open before to a menu.
pub fn recent_items<W: Workspace>(
    menu: PopupMenu,
    paths: impl IntoIterator<Item = PathBuf>,
    workspace: &WeakEntity<W>,
) -> PopupMenu {
    let mut paths = paths.into_iter().peekable();
    if paths.peek().is_none() {
        return menu;
    }
    paths.fold(menu.separator(), |menu, path| {
        let workspace = workspace.clone();
        menu.item(
            PopupMenuItem::new(path_name(&path))
                .icon(menu_icon_slot(Icon::empty()))
                .on_click(move |_, window, cx| {
                    workspace
                        .update(cx, |workspace, cx| {
                            workspace.open_path(path.clone(), window, cx);
                        })
                        .ok();
                }),
        )
    })
}

/// Shows a folder as the one where one works.
pub fn open_folder<W: ExplorerWorkspace>(
    workspace: &mut W,
    path: &Path,
    window: &Window,
    cx: &mut Context<W>,
) -> bool {
    match FileTree::new(path.to_owned()) {
        Ok(tree) => {
            let explorer = workspace.explorer_mut();
            explorer.tree = Some(tree);
            explorer.selection = None;
            workspace.show_explorer(window, cx);
            cx.notify();
            true
        }
        Err(error) => {
            workspace.path_error(path, error, cx);
            false
        }
    }
}

pub fn reveal<W: ExplorerWorkspace>(
    workspace: &mut W,
    path: PathBuf,
    window: &Window,
    cx: &mut Context<W>,
) {
    if let Some(tree) = workspace.explorer_mut().tree.as_mut()
        && let Err(error) = tree.reveal(&path)
    {
        workspace.path_error(&path, error, cx);
    }
    workspace.show_explorer(window, cx);
    select(workspace, Key::File(FileKey::Path(path)), cx);
    cx.defer_in(window, |workspace, window, cx| {
        workspace.explorer().focus(window, cx)
    });
}

/// Selects a row and brings it into view.
fn select<W: ExplorerWorkspace>(workspace: &mut W, key: KeyOf<W>, cx: &mut Context<W>) {
    let rows = all_rows(workspace, cx);
    let explorer = workspace.explorer_mut();
    if let Some(place) = rows.iter().position(|row| row.key == key) {
        let notes = rows[..place].iter().filter(|row| row.note.is_some());
        explorer.scroll.scroll_to_item(place + notes.count());
    }
    explorer.selection = Some(key);
    cx.notify();
}

fn select_accessible<W: ExplorerWorkspace>(
    workspace: &mut W,
    key: &KeyOf<W>,
    window: &mut Window,
    cx: &mut Context<W>,
) -> Option<RowOf<W>> {
    let mut rows = all_rows(workspace, cx).into_iter();
    let row = rows.find(|row| row.key == *key)?;
    select(workspace, key.clone(), cx);
    workspace.explorer().focus(window, cx);
    Some(row)
}

/// Opens what a row stands for.
fn activate<W: ExplorerWorkspace>(
    workspace: &mut W,
    row: &RowOf<W>,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    match &row.key {
        _ if row.folder => toggle(workspace, row, window, cx),
        Key::File(FileKey::Unsaved(file)) => workspace.activate_file(*file, window, cx),
        Key::File(FileKey::Path(path)) => workspace.open_path(path.clone(), window, cx),
        Key::Part(file, part) => workspace.open_part(file, part, window, cx),
    }
    cx.notify();
}

/// Shows what is in a folder or a file, or hides it.
fn toggle<W: ExplorerWorkspace>(
    workspace: &mut W,
    row: &RowOf<W>,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    let (Some(expanded), Key::File(file)) = (row.expanded, &row.key) else {
        return;
    };
    match file {
        FileKey::Path(path) if row.folder => match &mut workspace.explorer_mut().tree {
            Some(tree) => {
                if let Err(error) = tree.toggle(path) {
                    workspace.path_error(path, error, cx);
                }
            }
            // One that was open before.
            None => workspace.open_path(path.clone(), window, cx),
        },
        _ if expanded => {
            workspace.explorer_mut().expanded.remove(file);
        }
        _ => {
            workspace.explorer_mut().expand(file.clone());
            workspace.parts_wanted(file, cx);
        }
    }
    cx.notify();
}

fn click<W: ExplorerWorkspace>(
    workspace: &mut W,
    row: &RowOf<W>,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    workspace.explorer_mut().selection = Some(row.key.clone());
    activate(workspace, row, window, cx);
    if row.folder {
        workspace.explorer().focus(window, cx);
    } else {
        workspace.focus_document(window, cx);
    }
}

/// Where the keyboard is: at what is selected, or else at what one sees.
fn current<T: PartialEq>(rows: &[Row<T>], selection: Option<&Key<T>>) -> Option<usize> {
    rows.iter()
        .position(|row| Some(&row.key) == selection)
        .or_else(|| rows.iter().position(|row| row.active))
        .or_else(|| (!rows.is_empty()).then_some(0))
}

fn key<W: ExplorerWorkspace>(
    workspace: &mut W,
    key: &str,
    window: &mut Window,
    cx: &mut Context<W>,
) -> bool {
    if !workspace.explorer().focus.is_focused(window) {
        return false;
    }
    let rows = all_rows(workspace, cx);
    let at = current(&rows, workspace.explorer().selection.as_ref());
    let target = match (key, at) {
        ("home", _) => rows.first(),
        ("end", _) => rows.last(),
        ("up", Some(at)) => rows.get(at.saturating_sub(1)),
        ("down", Some(at)) => rows.get(at + 1),
        ("escape", _) => {
            workspace.focus_document(window, cx);
            return true;
        }
        ("right", Some(at)) if rows[at].expanded == Some(true) => rows
            .get(at + 1)
            .filter(|child| child.depth > rows[at].depth),
        ("left", Some(at)) if rows[at].expanded != Some(true) => rows[..at]
            .iter()
            .rfind(|parent| parent.depth < rows[at].depth),
        ("enter" | "space", Some(at)) => {
            select(workspace, rows[at].key.clone(), cx);
            activate(workspace, &rows[at], window, cx);
            None
        }
        ("left" | "right", Some(at)) => {
            select(workspace, rows[at].key.clone(), cx);
            toggle(workspace, &rows[at], window, cx);
            None
        }
        _ => return false,
    };
    if let Some(row) = target {
        select(workspace, row.key.clone(), cx);
    }
    cx.notify();
    true
}

// The name of a part ---------------------------------------------------------

/// Shows a part in the panel, where its name can be written.
pub fn rename<W: ExplorerWorkspace>(
    workspace: &mut W,
    file: &FileKey<W::File>,
    part: &str,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    workspace.show_explorer(window, cx);
    workspace.explorer_mut().expand(file.clone());
    let part = SharedString::from(part.to_owned());
    let key = Key::Part(file.clone(), part.clone());
    let rows = all_rows(workspace, cx);
    let Some(row) = rows.iter().find(|row| row.key == key) else {
        return;
    };
    let name = row.label.clone();
    select(workspace, key, cx);
    let field = cx.new(|cx| InputState::new(window, cx).default_value(name));
    let events = cx.subscribe_in(&field, window, |workspace, field, event, window, cx| {
        let by_enter = match event {
            InputEvent::PressEnter { .. } => true,
            InputEvent::Blur => false,
            _ => return,
        };
        let mut rename = workspace.explorer().rename.iter();
        if rename.any(|rename| rename.input == *field) {
            finish_rename(workspace, by_enter, window, cx);
        }
    });
    let explorer = workspace.explorer_mut();
    let return_focus = window.focused(cx).unwrap_or_else(|| explorer.focus.clone());
    explorer.rename = Some(Rename {
        file: file.clone(),
        part,
        input: field.clone(),
        return_focus,
        _events: events,
    });
    field.update(cx, |field, cx| {
        field.focus(window, cx);
        field.select_all(window, cx);
    });
    cx.notify();
}

/// By Enter, one goes on writing until the name is right.
fn finish_rename<W: ExplorerWorkspace>(
    workspace: &mut W,
    by_enter: bool,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    let Some(rename) = workspace.explorer_mut().rename.take() else {
        return;
    };
    let name = rename.input.read(cx).value();
    let name = name.trim();
    let is_done = if name.is_empty() && !by_enter {
        true
    } else {
        workspace.rename_part(&rename.file, &rename.part, name, window, cx)
    };
    if !by_enter {
        // One is somewhere else already.
    } else if is_done {
        rename.return_focus.focus(window, cx);
    } else {
        workspace.explorer_mut().rename = Some(rename);
    }
    cx.notify();
}

fn cancel_rename<W: ExplorerWorkspace>(
    workspace: &mut W,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    if let Some(rename) = workspace.explorer_mut().rename.take() {
        rename.return_focus.focus(window, cx);
        cx.notify();
    }
}

// Menus ----------------------------------------------------------------------

fn row_actions<W: ExplorerWorkspace>(
    workspace: &W,
    key: &KeyOf<W>,
    p: Palette,
    cx: &App,
) -> Vec<Vec<RowAction<W>>> {
    let rows = all_rows(workspace, cx);
    let Some(row) = rows.into_iter().find(|row| row.key == *key) else {
        return Vec::new();
    };
    let close = closes(workspace, &row).map(|label| {
        let open = row.open;
        let glyph = CommandIcon::new(regular::DISMISS, CommandFamily::Neutral, p);
        let act = move |workspace: &mut W, window: &mut Window, cx: &mut Context<W>| {
            close(workspace, open, window, cx);
        };
        vec![RowAction::new(label, glyph, act)]
    });
    let of_app = match &row.key {
        _ if row.folder => Vec::new(),
        Key::File(file) => workspace.row_actions(file, None, p, cx),
        Key::Part(file, part) => workspace.row_actions(file, Some(part), p, cx),
    };
    let glyph = CommandIcon::new(regular::OPEN, CommandFamily::Neutral, p);
    let mut first = vec![RowAction::new(tr("explorer-open"), glyph, {
        let key = key.clone();
        move |workspace: &mut W, window, cx| {
            if let Some(row) = select_accessible(workspace, &key, window, cx) {
                activate(workspace, &row, window, cx);
            }
        }
    })];
    if let Key::File(FileKey::Path(path)) = key {
        let on_disk = path.clone();
        let copied = path_text(path);
        first.push(RowAction::new(
            PathAction::Reveal.label(),
            PathAction::Reveal.icon(p),
            move |workspace: &mut W, _, cx| workspace.reveal_path_on_disk(&on_disk, cx),
        ));
        first.push(RowAction::new(
            PathAction::Copy.label(),
            PathAction::Copy.icon(p),
            move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.to_string()));
            },
        ));
    }
    std::iter::once(first).chain(of_app).chain(close).collect()
}

fn row_menu<W: ExplorerWorkspace>(
    menu: PopupMenu,
    actions: Vec<Vec<RowAction<W>>>,
    workspace: &WeakEntity<W>,
) -> PopupMenu {
    let mut menu = menu;
    for (index, group) in actions.into_iter().enumerate() {
        if index > 0 && !group.is_empty() {
            menu = menu.separator();
        }
        for action in group {
            let workspace = workspace.clone();
            let act = action.act;
            menu = menu.item(
                PopupMenuItem::new(action.label)
                    .icon(action.icon.menu())
                    .disabled(action.disabled)
                    .when_some(action.keys, PopupMenuItem::action)
                    .on_click(move |_, window, cx| {
                        workspace
                            .update(cx, |workspace, cx| act(workspace, window, cx))
                            .ok();
                    }),
            );
        }
    }
    menu
}

/// Opens the menu of the selected row, by the keyboard.
pub fn open_menu<W: ExplorerWorkspace>(
    workspace: &mut W,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    let explorer = workspace.explorer();
    if explorer.rename.is_some() || explorer.menu.is_some() {
        return;
    }
    let rows = all_rows(workspace, cx);
    let Some(at) = current(&rows, explorer.selection.as_ref()) else {
        return;
    };
    let key = rows[at].key.clone();
    let actions = row_actions(workspace, &key, Palette::interface(cx), cx);
    select(workspace, key, cx);
    let explorer = workspace.explorer();
    let focus = explorer.focus.clone();
    let viewport = explorer.scroll.bounds();
    let bounds = explorer.selected_bounds.get();
    let at = point(
        viewport.left() + metrics::S16,
        bounds.bottom().clamp(viewport.top(), viewport.bottom()),
    );
    let entity = cx.weak_entity();
    let menu = PopupMenu::build(window, cx, move |menu, _, _| {
        row_menu(menu.action_context(focus), actions, &entity)
    });
    let events = cx.subscribe(&menu, |workspace, _, _: &DismissEvent, cx| {
        workspace.explorer_mut().menu = None;
        cx.notify();
    });
    menu.focus_handle(cx).focus(window, cx);
    workspace.explorer_mut().menu = Some(KeyboardMenu {
        menu,
        at,
        _events: events,
    });
    cx.notify();
}

/// What the button of a row that closes something says.
fn closes<W: ExplorerWorkspace>(workspace: &W, row: &RowOf<W>) -> Option<SharedString> {
    let root = workspace.explorer().root();
    if row.open.is_some() {
        Some(tr("explorer-close-file"))
    } else if matches!(row.key.file(), FileKey::Path(path) if root == Some(path)) {
        Some(tr("explorer-close-folder"))
    } else {
        None
    }
}

/// Closes a file, or the folder.
fn close<W: ExplorerWorkspace>(
    workspace: &mut W,
    file: Option<W::File>,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    match file {
        Some(file) => workspace.close_file(file, window, cx),
        None => workspace.explorer_mut().tree = None,
    }
    cx.notify();
}

fn close_button<W: ExplorerWorkspace>(
    workspace: &W,
    row: &RowOf<W>,
    index: usize,
    group: SharedString,
    is_shown: bool,
    p: Palette,
    cx: &Context<W>,
) -> Option<AnyElement> {
    let label = closes(workspace, row)?;
    let open = row.open;
    let control = button(("explorer-close", index), p, cx)
        .tab_stop(false)
        .size(metrics::control_small(cx))
        .p(Pixels::ZERO)
        .tooltip(label.clone())
        .accessibility_label(label)
        .child(icon(regular::DISMISS, metrics::SMALL_ICON, p.ink))
        .on_click(cx.listener(move |workspace, _, window, cx| {
            cx.stop_propagation();
            close(workspace, open, window, cx);
        }));
    let control = div()
        .flex_shrink_0()
        .when(!is_shown, |control| {
            control.invisible().group_hover(group, |it| it.visible())
        })
        .child(control);
    Some(control.into_any_element())
}

// The panel ------------------------------------------------------------------

/// The icon of a row. While the pointer or the keyboard is there, that of what
/// has something in it is the sign that shows or hides it.
fn row_icon<W: ExplorerWorkspace>(
    row: &RowOf<W>,
    index: usize,
    group: SharedString,
    is_shown: bool,
    p: Palette,
    cx: &Context<W>,
) -> AnyElement {
    let ink = if row.active { p.accent_ink } else { p.muted };
    let sign = tree_icon(row.glyph, ink);
    let Some(expanded) = row.expanded else {
        return sign;
    };
    let chevron = match expanded {
        true => regular::CHEVRON_DOWN,
        false => regular::CHEVRON_RIGHT,
    };
    let key = row.key.clone();
    div()
        .id(("explorer-disclosure", index))
        .test_support()
        .size(metrics::ICON)
        .relative()
        .flex_shrink_0()
        .child(
            div()
                .map(|sign| match is_shown {
                    true => sign.opacity(0.),
                    false => sign.group_hover(group.clone(), |sign| sign.opacity(0.)),
                })
                .child(sign),
        )
        .child(
            div()
                .absolute()
                .inset(Pixels::ZERO)
                .flex()
                .items_center()
                .justify_center()
                .when(!is_shown, |sign| {
                    sign.opacity(0.).group_hover(group, |sign| sign.opacity(1.))
                })
                .child(icon(chevron, metrics::SMALL_ICON, ink)),
        )
        .on_click(cx.listener(move |workspace, _, window, cx| {
            cx.stop_propagation();
            if let Some(row) = select_accessible(workspace, &key, window, cx) {
                toggle(workspace, &row, window, cx);
            }
        }))
        .into_any_element()
}

/// A part that is being moved.
#[derive(Clone)]
struct PartDrag<T> {
    file: FileKey<T>,
    part: SharedString,
    index: usize,
}

struct DragLabel(SharedString, Palette);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(metrics::S8)
            .py(metrics::S4)
            .rounded(metrics::RADIUS)
            .bg(self.1.accent)
            .text_color(white())
            .text_size(metrics::text(cx))
            .max_w(metrics::DRAG_LABEL_MAX_WIDTH)
            .truncate()
            .child(self.0.clone())
    }
}

/// The halves of the row of a part, where another one is dropped before or
/// after it.
fn drop_zones<W: ExplorerWorkspace>(
    file: &FileKey<W::File>,
    index: usize,
    row: usize,
    p: Palette,
    cx: &Context<W>,
) -> [AnyElement; 2] {
    [false, true].map(|after| {
        // Where something ends that comes from this place.
        let place = move |from: usize| {
            let place = index + usize::from(after);
            place - usize::from(from < place)
        };
        let (of, to) = (file.clone(), file.clone());
        let id = if after { "drop-after" } else { "drop-before" };
        div()
            .id((id, row))
            .test_support()
            .absolute()
            .left(Pixels::ZERO)
            .right(Pixels::ZERO)
            .h(metrics::row(cx) / 2.0)
            .map(|zone| match after {
                true => zone.bottom(Pixels::ZERO),
                false => zone.top(Pixels::ZERO),
            })
            .drag_over(move |style, drag: &PartDrag<W::File>, _, _| {
                if drag.file != of || drag.index == index {
                    return style;
                }
                let style = style.border_color(p.accent_ink);
                match after {
                    true => style.border_b(metrics::S2),
                    false => style.border_t(metrics::S2),
                }
            })
            .on_drop(
                cx.listener(move |workspace, drag: &PartDrag<W::File>, window, cx| {
                    let place = place(drag.index);
                    if drag.file == to && drag.index != place {
                        workspace.move_part(&to, &drag.part, place, window, cx);
                        cx.notify();
                    }
                }),
            )
            .into_any_element()
    })
}

fn rename_field<W: ExplorerWorkspace>(
    explorer: &Explorer<W::Files, W::File>,
    key: &KeyOf<W>,
    cx: &Context<W>,
) -> Option<AnyElement> {
    let Key::Part(file, part) = key else {
        return None;
    };
    let rename = explorer.rename.as_ref()?;
    if rename.file != *file || rename.part != *part {
        return None;
    }
    let field = div()
        .flex_1()
        .min_w(Pixels::ZERO)
        .on_action(cx.listener(|workspace, _: &Escape, window, cx| {
            cancel_rename(workspace, window, cx);
        }))
        .child(
            input(&rename.input, cx)
                .id("explorer-rename-input")
                .aria_label(tr("explorer-name")),
        );
    Some(field.into_any_element())
}

fn row_element<W: ExplorerWorkspace>(
    workspace: &W,
    row: RowOf<W>,
    (index, position, siblings): (usize, usize, usize),
    focused: bool,
    p: Palette,
    window: &Window,
    cx: &Context<W>,
) -> AnyElement {
    let explorer = workspace.explorer();
    let selected = explorer.selection.as_ref() == Some(&row.key);
    let id: ElementId = match &row.key {
        Key::File(FileKey::Path(path)) => std::sync::Arc::<Path>::from(path.as_path()).into(),
        Key::File(FileKey::Unsaved(_)) => ("unsaved", index).into(),
        Key::Part(..) => ("explorer-part", index).into(),
    };
    let hint = match &row.key {
        Key::File(FileKey::Path(path)) => Some(path.clone()),
        _ => None,
    };
    let group = SharedString::from(format!("explorer-row-{index}"));
    let is_shown = focused && selected;
    let close = close_button(workspace, &row, index, group.clone(), is_shown, p, cx);
    let sign = row_icon(&row, index, group.clone(), is_shown, p, cx);
    let field = rename_field::<W>(explorer, &row.key, cx);
    let is_writing = field.is_some();
    let label = row.label.clone();
    let bounds_of_selected = Rc::clone(&explorer.selected_bounds);
    let listen = |act: fn(&mut W, &RowOf<W>, &mut Window, &mut Context<W>)| {
        let key = row.key.clone();
        crate::accessibility::listen(cx, move |workspace: &mut W, window, cx| {
            if let Some(row) = select_accessible(workspace, &key, window, cx) {
                act(workspace, &row, window, cx);
            }
        })
    };
    let element = TreeRow {
        id,
        label: label.clone(),
        inset: indent(row.depth),
        depth: row.depth,
        position,
        siblings,
        expanded: row.expanded,
        active: row.active,
        selected,
        focused,
        show_focus: window.last_input_was_keyboard(),
    }
    .render(p, cx)
    .group(group)
    .when(focused, |element| {
        element.on_prepaint(move |bounds, _, _| bounds_of_selected.set(bounds))
    })
    .child(sign)
    .child(field.unwrap_or_else(|| {
        div()
            .flex_1()
            .min_w(Pixels::ZERO)
            .truncate()
            .child(label.clone().test_text(label.clone()))
            .into_any_element()
    }))
    .children(close)
    .when_some(hint, |element, hint| path_hint(element, &hint))
    .on_a11y_action(AccessibleAction::Focus, listen(|_, _, _, _| {}))
    .when(row.expanded.is_some(), |element| {
        element
            .on_a11y_action(
                AccessibleAction::Expand,
                listen(|workspace, row, window, cx| {
                    if row.expanded == Some(false) {
                        toggle(workspace, row, window, cx);
                    }
                }),
            )
            .on_a11y_action(
                AccessibleAction::Collapse,
                listen(|workspace, row, window, cx| {
                    if row.expanded == Some(true) {
                        toggle(workspace, row, window, cx);
                    }
                }),
            )
    });
    if is_writing {
        return element.into_any_element();
    }
    let element = element.on_a11y_action(AccessibleAction::Click, listen(click));
    let element = match &row.key {
        Key::File(_) => element,
        Key::Part(file, part) => {
            let drag = PartDrag {
                file: file.clone(),
                part: part.clone(),
                index: row.index,
            };
            element
                .on_drag(drag, move |_, _, _, cx| {
                    cx.new(|_| DragLabel(label.clone(), p))
                })
                .children(drop_zones(file, row.index, index, p, cx))
        }
    };
    let key = row.key.clone();
    let entity = cx.weak_entity();
    element
        .on_click(cx.listener(move |workspace, _, window, cx| {
            click(workspace, &row, window, cx);
        }))
        .context_menu(move |menu, _, cx| {
            let actions = entity
                .upgrade()
                .map(|workspace| row_actions(workspace.read(cx), &key, p, cx));
            row_menu(menu, actions.unwrap_or_default(), &entity)
        })
        .into_any_element()
}

fn note(text: SharedString, inset: Pixels, p: Palette, cx: &App) -> Div {
    div()
        .pl(inset)
        .pr(metrics::S8)
        .py(metrics::S4)
        .flex_shrink_0()
        .text_size(metrics::text_small(cx))
        .text_color(p.muted)
        .child(text)
}

/// The panel. Its header has the buttons of the app.
pub fn sidebar<W: ExplorerWorkspace>(
    workspace: &W,
    side: SidebarSide,
    width: f32,
    buttons: impl IntoIterator<Item = AnyElement>,
    p: Palette,
    window: &Window,
    cx: &Context<W>,
) -> ObservedElement<Stateful<Div>> {
    let explorer = workspace.explorer();
    let focused = explorer.focus.contains_focused(window, cx);
    let rows = all_rows(workspace, cx);
    let at = current(&rows, explorer.selection.as_ref()).filter(|_| focused);
    let mut list = explorer_list();
    if rows.is_empty() {
        list = list.child(note(tr("explorer-empty"), metrics::ROW_INSET, p, cx));
    }
    let status = count_shown("explorer-count", rows.len());
    let positions = sibling_positions(rows.iter().map(|row| row.depth));
    for (index, (row, (position, siblings))) in rows.into_iter().zip(positions).enumerate() {
        let under = row.note.clone();
        let inset = indent(row.depth) + metrics::ICON;
        let place = (index, position, siblings);
        let is_at = at == Some(index);
        list = list
            .child(row_element(workspace, row, place, is_at, p, window, cx))
            .children(under.map(|text| note(text, inset, p, cx)));
    }
    let menu = explorer.menu.as_ref().map(|open| {
        deferred(
            anchored()
                .position(open.at)
                .snap_to_window_with_margin(metrics::S8)
                .child(open.menu.clone()),
        )
        .with_priority(gpui_kit::base::POPUP_PRIORITY)
    });
    let body = explorer_navigation(&explorer.focus, focused && at.is_none(), p, window)
        .on_key_down(cx.listener(|workspace, event: &KeyDownEvent, window, cx| {
            if event.keystroke.modifiers == Modifiers::none()
                && key(workspace, &event.keystroke.key, window, cx)
            {
                window.prevent_default();
                cx.stop_propagation();
            }
        }))
        .child(PanelList::new("explorer-scroll", list).tracked(&explorer.scroll))
        .children(menu);
    let header = panel_header(Column::Side(side), tr("explorer"), p, cx)
        .justify_between()
        .child(div().flex().gap(metrics::S4).children(buttons));
    Sidebar {
        column: Column::Side(side),
        width,
        label: tr("explorer"),
        header: header.into_any_element(),
        body: body.into_any_element(),
        status: Some(status),
        focus: None,
        resizable: true,
    }
    .render(p, window, cx)
}
