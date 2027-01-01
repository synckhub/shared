//! The shared frontend of Folio and SynckHub PDF: design tokens, the
//! localisation runtime, widgets and the services every app's window uses.
//! It holds no knowledge of any document format.
extern crate gpui_kit as gpui;

pub mod accessibility;
pub mod agent;
pub mod app;
pub mod changes;
pub mod clipboard;
pub mod comments;
pub mod dictation;
pub mod explorer;
pub mod explorer_panel;
pub mod find;
pub mod fs;
pub mod heads;
pub mod history;
pub mod icons;
#[cfg(target_os = "windows")]
pub mod instance;
pub mod interaction;
pub mod keymap;
pub mod l10n;
pub mod local_ai;
pub mod metrics;
pub mod navigation;
pub mod page_scrollbar;
pub mod palette;
pub mod panels;
pub mod picker;
pub mod printing;
mod profile;
pub mod quick_pick;
pub mod recents;
pub mod recovery;
pub mod restart;
pub mod ribbon;
pub mod ribbon_keys;
pub mod screen_color;
pub mod scrollbar;
pub mod session;
pub mod settings;
pub mod settings_view;
pub mod start;
pub mod statistics;
pub mod tabs;
pub mod templates;
pub mod title_bar;
pub mod updates;
pub mod widgets;
pub mod workspace;

pub use page_scrollbar::PageScrollbar;
