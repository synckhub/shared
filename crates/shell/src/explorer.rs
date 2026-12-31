//! Workspace file discovery and Explorer.
use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

use gpui_kit::{base::ObservedElement, prelude::*, *};

use crate::{l10n::tr, metrics, palette::Palette, widgets::focus_outline, workspace::path_name};

pub trait FileFilter {
    fn accepts(path: &Path) -> bool;

    fn recent(path: &Path) -> bool {
        Self::accepts(path)
    }

    /// The name on the home page, without an ending that says nothing there.
    fn recent_name(path: &Path) -> SharedString {
        path_name(path)
    }
}

#[derive(Clone)]
pub struct FileEntry {
    pub path: PathBuf,
    pub folder: bool,
}

pub fn entries<F: FileFilter>(path: &Path) -> io::Result<Vec<FileEntry>> {
    let mut entries = Vec::new();
    for child in fs::read_dir(path)? {
        let child = child?;
        if child.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::fs::MetadataExt as _;
            const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
            if child.metadata()?.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0 {
                continue;
            }
        }
        let path = child.path();
        let kind = child.file_type()?;
        // Directory links can loop back into the workspace.
        let folder = kind.is_dir();
        if folder || (kind.is_file() && F::accepts(&path)) {
            entries.push(FileEntry { path, folder });
        }
    }
    entries.sort_by(|a, b| {
        b.folder
            .cmp(&a.folder)
            .then_with(|| {
                path_name(&a.path)
                    .to_lowercase()
                    .cmp(&path_name(&b.path).to_lowercase())
            })
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(entries)
}

/// The files of a folder and of the folders in it, in the order of the Explorer.
pub fn files<F: FileFilter>(root: PathBuf, cancelled: impl Fn() -> bool) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![FileEntry {
        path: root,
        folder: true,
    }];
    while let Some(entry) = pending.pop() {
        if !entry.folder {
            files.push(entry.path);
        } else if cancelled() {
            break;
        } else if let Ok(children) = entries::<F>(&entry.path) {
            pending.extend(children.into_iter().rev());
        }
    }
    files
}

pub struct FileTree<F> {
    filter: std::marker::PhantomData<F>,
    pub root: PathBuf,
    opened: BTreeMap<PathBuf, Vec<FileEntry>>,
}

impl<F: FileFilter> FileTree<F> {
    pub fn new(root: PathBuf) -> io::Result<Self> {
        let children = entries::<F>(&root)?;
        Ok(Self {
            opened: BTreeMap::from([(root.clone(), children)]),
            root,
            filter: std::marker::PhantomData,
        })
    }

    pub fn children(&self, path: &Path) -> Option<&[FileEntry]> {
        self.opened.get(path).map(Vec::as_slice)
    }

    pub fn expanded_folders(&self) -> Vec<PathBuf> {
        self.opened.keys().cloned().collect()
    }

    pub fn restore_expanded_folders(&mut self, folders: &[PathBuf]) {
        self.opened.retain(|path, _| folders.contains(path));
        for path in folders {
            if !self.opened.contains_key(path)
                && path.starts_with(&self.root)
                && let Ok(children) = entries::<F>(path)
            {
                self.opened.insert(path.clone(), children);
            }
        }
    }

    pub fn toggle(&mut self, path: &Path) -> io::Result<()> {
        if self.opened.remove(path).is_some() {
            return Ok(());
        }
        self.opened.insert(path.to_owned(), entries::<F>(path)?);
        Ok(())
    }

    pub fn reveal(&mut self, path: &Path) -> io::Result<()> {
        let mut ancestors: Vec<_> = path
            .ancestors()
            .take_while(|path| path.starts_with(&self.root))
            .collect();
        while let Some(path) = ancestors.pop() {
            if path.is_dir() {
                self.opened.insert(path.to_owned(), entries::<F>(path)?);
            }
        }
        Ok(())
    }
}

pub fn rows<'a, F: FileFilter>(
    tree: Option<&FileTree<F>>,
    open: impl IntoIterator<Item = &'a Path>,
) -> Vec<(FileEntry, usize)> {
    fn append<F: FileFilter>(
        tree: &FileTree<F>,
        path: &Path,
        depth: usize,
        rows: &mut Vec<(FileEntry, usize)>,
    ) {
        if let Some(children) = tree.children(path) {
            for entry in children {
                rows.push((entry.clone(), depth));
                if entry.folder {
                    append(tree, &entry.path, depth + 1, rows);
                }
            }
        }
    }

    if let Some(tree) = tree {
        let mut rows = vec![(
            FileEntry {
                path: tree.root.clone(),
                folder: true,
            },
            0,
        )];
        append(tree, &tree.root, 1, &mut rows);
        return rows;
    }
    let mut seen = HashSet::new();
    open.into_iter()
        .filter(|&path| seen.insert(path))
        .map(|path| {
            (
                FileEntry {
                    path: path.to_owned(),
                    folder: path.is_dir(),
                },
                0,
            )
        })
        .collect()
}

/// The position and size of each sibling set in a depth-first view of a tree.
pub fn sibling_positions(depths: impl IntoIterator<Item = usize>) -> Vec<(usize, usize)> {
    let mut ancestors = Vec::new();
    let mut counts = vec![0];
    let mut positions = Vec::new();
    for depth in depths {
        ancestors.truncate(depth);
        let parent = ancestors.last().copied().unwrap_or(0);
        counts[parent] += 1;
        positions.push((counts[parent], parent));
        ancestors.push(counts.len());
        counts.push(0);
    }
    positions
        .into_iter()
        .map(|(position, parent)| (position, counts[parent]))
        .collect()
}

pub fn indent(depth: usize) -> Pixels {
    metrics::ROW_INSET - metrics::S4 + metrics::INDENT * depth.min(8) as f32
}

pub fn tree_icon(glyph: &'static str, ink: Hsla) -> AnyElement {
    if crate::icons::is_color_icon(glyph) {
        img(glyph)
            .size(metrics::ICON)
            .flex_shrink_0()
            .into_any_element()
    } else {
        crate::widgets::icon(glyph, metrics::ICON, ink).into_any_element()
    }
}

pub fn explorer_list() -> Stateful<Div> {
    div()
        .id("explorer-tree")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(Pixels::ZERO)
        .px(metrics::S8)
        .py(metrics::S8)
}

pub fn explorer_navigation(
    focus: &FocusHandle,
    show_focus: bool,
    p: Palette,
    window: &Window,
) -> ObservedElement<Stateful<Div>> {
    div()
        .id("explorer-navigation")
        .role(Role::Tree)
        .aria_label(tr("explorer"))
        .test_support()
        .track_focus(focus)
        .key_context("Explorer")
        .tab_stop(true)
        .relative()
        .when(show_focus && window.last_input_was_keyboard(), |panel| {
            panel.child(focus_outline(p))
        })
        .flex()
        .flex_col()
        .flex_1()
        .min_h(Pixels::ZERO)
}

pub struct TreeRow {
    pub id: ElementId,
    pub label: SharedString,
    pub inset: Pixels,
    pub depth: usize,
    pub position: usize,
    pub siblings: usize,
    pub expanded: Option<bool>,
    pub active: bool,
    pub selected: bool,
    pub focused: bool,
    /// Outline the focused row: only while the keyboard moves the focus.
    pub show_focus: bool,
}

impl TreeRow {
    pub fn render(self, p: Palette, cx: &App) -> ObservedElement<Stateful<Div>> {
        div()
            .id(self.id)
            .test_support()
            .role(Role::TreeItem)
            .aria_label(self.label)
            .aria_selected(self.selected)
            .aria_level(self.depth + 1)
            .aria_position_in_set(self.position)
            .aria_size_of_set(self.siblings)
            .when_some(self.expanded, |row, open| row.aria_expanded(open))
            .when(self.focused, |row| row.aria_active_descendant())
            .relative()
            .flex()
            .items_center()
            .h(metrics::row(cx))
            .text_size(metrics::text(cx))
            .flex_shrink_0()
            .pl(self.inset)
            .pr(metrics::S8)
            .gap(metrics::ICON_GAP)
            .rounded(metrics::RADIUS)
            .when(self.active || self.selected, |row| row.bg(p.selection))
            .when(self.focused && self.show_focus || self.selected, |row| {
                row.border(metrics::SEPARATOR)
                    .border_color(if self.focused && self.show_focus {
                        p.accent_ink
                    } else {
                        p.border
                    })
                    .pl(self.inset - metrics::SEPARATOR)
                    .pr(metrics::S8 - metrics::SEPARATOR)
            })
            .cursor_pointer()
            .hover(|row| row.bg(p.hover))
    }
}

#[cfg(test)]
mod tests {
    use super::{TreeRow, sibling_positions};
    use crate::palette::Palette;
    use gpui_kit::{
        Element, Pixels, Role, StatefulInteractiveElement, TestAppContext,
        accesskit::{Action, Node},
    };

    #[::core::prelude::v1::test]
    fn sibling_counts_are_local_to_each_parent() {
        assert_eq!(
            sibling_positions([0, 1, 2, 2, 1, 0, 1]),
            [(1, 2), (1, 2), (1, 2), (2, 2), (2, 2), (2, 2), (1, 1)],
        );
    }

    #[gpui_kit::test]
    fn row_exposes_selection_level_disclosure_and_actions(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(crate::settings::Interface::default());
            let row = TreeRow {
                id: "folder".into(),
                label: "Matter".into(),
                inset: Pixels::ZERO,
                depth: 2,
                position: 2,
                siblings: 4,
                expanded: Some(false),
                selected: true,
                focused: true,
                show_focus: true,
                active: false,
            }
            .render(Palette::interface(cx), cx)
            .on_a11y_action(Action::Expand, |_, _, _| {});
            assert_eq!(row.a11y_role(), Some(Role::TreeItem));
            let mut node = Node::new(Role::TreeItem);
            row.write_a11y_info(&mut node);
            assert_eq!(node.label(), Some("Matter"));
            assert_eq!(node.is_selected(), Some(true));
            assert_eq!(node.is_expanded(), Some(false));
            assert_eq!(node.level(), Some(3));
            assert_eq!(node.position_in_set(), Some(2));
            assert_eq!(node.size_of_set(), Some(4));
            assert!(node.supports_action(Action::Expand));
        });
    }
}
