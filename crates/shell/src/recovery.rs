use std::{
    fs, io,
    path::{Path, PathBuf},
};

use fluent_bundle::FluentArgs;
use gpui_kit::{base::FocusTrapElement, component::scroll::ScrollableElement, prelude::*, *};
use sha2::{Digest, Sha256};

use crate::{
    comments::CommentTime,
    l10n::{tr, tr_args},
    metrics,
    palette::Palette,
    scrollbar::FocusRow,
    widgets::{ButtonLabel as _, button},
};

pub trait RecoveryWorkspace: Sized + 'static {
    fn dismiss_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// How many drafts still wait for an answer.
    fn drafts(&self) -> usize;
    fn resolve_draft(
        &mut self,
        index: usize,
        restore: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    );

    /// The same answer for all. What cannot be restored stays in the list, and
    /// the newest, which is the first one, ends in front.
    fn resolve_drafts(&mut self, restore: bool, window: &mut Window, cx: &mut Context<Self>) {
        for index in (0..self.drafts()).rev() {
            self.resolve_draft(index, restore, window, cx);
        }
    }

    fn discard_drafts_if_sure(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut args = FluentArgs::new();
        args.set("count", self.drafts());
        let answer = window.prompt(
            PromptLevel::Warning,
            &tr_args("discard-all-title", &args),
            Some(&tr("discard-all-detail")),
            &[
                PromptButton::ok(tr("discard-all-drafts")),
                PromptButton::cancel(tr("cancel")),
            ],
            cx,
        );
        cx.spawn_in(window, async move |workspace, cx| {
            if answer.await == Ok(0) {
                let _ = workspace.update_in(cx, |workspace, window, cx| {
                    workspace.resolve_drafts(false, window, cx)
                });
            }
        })
        .detach();
    }
}

pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

pub struct Drafts<D> {
    pub records: Vec<(PathBuf, D)>,
    pub error: Option<(PathBuf, io::Error)>,
}

impl<D> Default for Drafts<D> {
    fn default() -> Self {
        Self {
            records: Vec::new(),
            error: None,
        }
    }
}

pub fn load<D: serde::de::DeserializeOwned>(
    directory: &Path,
    is_record_directory: impl Fn(&Path) -> bool,
    time: impl Fn(&D) -> u64,
) -> io::Result<Drafts<D>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Drafts::default()),
        Err(error) => return Err(error),
    };
    let mut drafts = Drafts::default();
    let mut report = |path: &Path, error| {
        drafts.error.get_or_insert_with(|| (path.to_owned(), error));
    };
    let mut paths = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                report(directory, error);
                continue;
            }
        };
        let path = entry.path();
        if is_record_directory(&path)
            && match entry.file_type() {
                Ok(kind) => kind.is_dir(),
                Err(error) => {
                    report(&path, error);
                    continue;
                }
            }
        {
            match fs::read_dir(&path) {
                Ok(records) => {
                    for record in records {
                        match record {
                            Ok(record) => paths.push(record.path()),
                            Err(error) => report(&path, error),
                        }
                    }
                }
                Err(error) => report(&path, error),
            }
        } else {
            paths.push(path);
        }
    }
    for path in paths {
        if path.extension().is_some_and(|ext| ext == "json") {
            match fs::read(&path)
                .and_then(|bytes| serde_json::from_slice(&bytes).map_err(Into::into))
            {
                Ok(draft) => drafts.records.push((path, draft)),
                Err(error) => report(&path, error),
            }
        }
    }
    drafts
        .records
        .sort_by_key(|(_, draft)| std::cmp::Reverse(time(draft)));
    Ok(drafts)
}

/// One draft in the list.
pub struct DraftRow {
    pub title: SharedString,
    /// The file that it is a part of, unless the title says it.
    pub file: Option<SharedString>,
    /// When it was last kept, since the start of 1970.
    pub kept: std::time::Duration,
}

impl DraftRow {
    fn detail(&self) -> String {
        let kept = chrono::DateTime::UNIX_EPOCH + self.kept;
        let kept = CommentTime::Date(kept).label(chrono::Utc::now());
        match &self.file {
            Some(file) => format!("{file} · {kept}"),
            None => kept.into(),
        }
    }
}

pub struct RecoveryPrompt<'a> {
    pub drafts: Vec<DraftRow>,
    pub first: &'a FocusHandle,
    pub overlay: &'a FocusHandle,
    pub scroll: &'a ScrollHandle,
}

impl RecoveryPrompt<'_> {
    pub fn render<W: RecoveryWorkspace>(self, p: Palette, cx: &Context<W>) -> impl IntoElement {
        let several = self.drafts.len() > 1;
        crate::picker::modal("recovery-dialog", tr("recovery-title"))
            .absolute()
            .inset(Pixels::ZERO)
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.35))
            .occlude()
            .capture_key_down(cx.listener(|workspace, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    workspace.dismiss_overlay(window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .id("recovery-prompt")
                    .w(metrics::DIALOG_M)
                    .max_h(metrics::RECOVERY_MAX_HEIGHT)
                    .overflow_y_scroll()
                    .track_scroll(self.scroll)
                    .vertical_scrollbar(self.scroll)
                    .bg(p.paper)
                    .text_color(p.ink)
                    .border(metrics::SEPARATOR)
                    .border_color(p.border)
                    .rounded(metrics::RADIUS_CARD)
                    .shadow_lg()
                    .p(metrics::DIALOG_PAD)
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(metrics::DIALOG_GAP)
                            .mb(metrics::S12)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(Pixels::ZERO)
                                    .child(
                                        div()
                                            .text_size(metrics::text(cx))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(tr("recovery-title")),
                                    )
                                    .child(
                                        div().text_color(p.muted).child(tr("recovery-description")),
                                    ),
                            )
                            .when(several, |header| {
                                header
                                    .child(
                                        button("restore-all-drafts", p, cx)
                                            .track_focus(self.first)
                                            .label_text(tr("restore-all-drafts"), cx)
                                            .on_click(cx.listener(|workspace, _, window, cx| {
                                                workspace.resolve_drafts(true, window, cx)
                                            })),
                                    )
                                    .child(
                                        button("discard-all-drafts", p, cx)
                                            .label_text(tr("discard-all-drafts"), cx)
                                            .on_click(cx.listener(|workspace, _, window, cx| {
                                                workspace.discard_drafts_if_sure(window, cx)
                                            })),
                                    )
                            }),
                    )
                    .children(self.drafts.into_iter().enumerate().map(|(index, draft)| {
                        let detail = draft.detail();
                        let row = div()
                            .id(("recovery-row", index))
                            .flex()
                            .items_center()
                            .gap(metrics::DIALOG_GAP)
                            .py(metrics::S8)
                            .border_t(metrics::SEPARATOR)
                            .border_color(p.border)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(Pixels::ZERO)
                                    .child(div().truncate().child(draft.title))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(metrics::text_small(cx))
                                            .text_color(p.muted)
                                            .child(detail),
                                    ),
                            )
                            .child(
                                button(("restore-draft", index), p, cx)
                                    .when(index == 0 && !several, |button| {
                                        button.track_focus(self.first)
                                    })
                                    .label_text(tr("restore-draft"), cx)
                                    .on_click(cx.listener(move |workspace, _, window, cx| {
                                        workspace.resolve_draft(index, true, window, cx)
                                    })),
                            )
                            .child(
                                button(("discard-draft", index), p, cx)
                                    .label_text(tr("discard-draft"), cx)
                                    .on_click(cx.listener(move |workspace, _, window, cx| {
                                        workspace.resolve_draft(index, false, window, cx)
                                    })),
                            );
                        FocusRow::new(("recovery-row-focus", index), row, self.scroll)
                    })),
            )
            .focus_trap("recovery-focus", self.overlay)
    }
}
