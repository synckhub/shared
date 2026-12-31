//! The interface section of an app's settings file: what every app in the
//! family shares. Each app flattens [`Interface`] into its own settings and
//! calls [`Interface::apply`] when the file changes.
use std::{
    io::{self, Write},
    marker::PhantomData,
    path::{Path, PathBuf},
    time::Duration,
};

use fluent_bundle::FluentArgs;

use gpui_kit::{
    component::{Theme, ThemeMode},
    *,
};
use publish::{Publish, Publisher, read_version};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    fs::read_optional,
    l10n::{tr, tr_args},
    metrics,
    palette::Palette,
    profile::{Writer, receive},
};

/// A settings enum whose variants serialize in kebab-case and have
/// translated labels. `tr` resolves where the macro is used, so an app's
/// options use the app's catalogue.
#[macro_export]
macro_rules! options {
    ($name:ident, $default:ident, [$($variant:ident => $key:literal),+ $(,)?]) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, ::serde::Serialize, ::serde::Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $name { $($variant),+ }

        impl Default for $name {
            fn default() -> Self { Self::$default }
        }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub fn label(self) -> ::gpui_kit::SharedString {
                match self { $(Self::$variant => tr($key)),+ }
            }
        }
    };
}

options!(Appearance, Automatic, [Automatic => "automatic", Light => "light", Dark => "dark"]);
options!(AccentColor, Green, [
    Green => "accent-green", Blue => "accent-blue", Orange => "accent-orange",
    Red => "accent-red",
]);
options!(InterfaceFont, Inter, [Inter => "font-inter", System => "font-system"]);
options!(InterfaceText, Soft, [
    Strongest => "text-strongest", Strong => "text-strong", Soft => "text-soft",
    Softer => "text-softer",
]);
options!(InterfaceSize, Standard, [Compact => "compact", Standard => "standard", Large => "large"]);

impl InterfaceText {
    /// The interface text colour, from Word's near-black to a soft grey.
    /// Muted text (`Palette::muted`) stays lighter than every choice.
    pub fn ink(self, dark: bool) -> Hsla {
        let (light, dark_color) = match self {
            Self::Strongest => (0x1a1a1a, 0xf5f5f5),
            Self::Strong => (0x242424, 0xeeeeee),
            Self::Soft => (0x424242, 0xdedede),
            Self::Softer => (0x525252, 0xcccccc),
        };
        rgb(if dark { dark_color } else { light }).into()
    }
}

impl InterfaceFont {
    pub fn family(self) -> SharedString {
        match self {
            Self::System => Font::default().family,
            Self::Inter => "Inter".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Interface {
    pub appearance: Appearance,
    pub accent_color: AccentColor,
    /// The comment author; empty uses the account's full name.
    pub author: String,
    pub interface_font: InterfaceFont,
    pub interface_text: InterfaceText,
    pub interface_size: InterfaceSize,
    /// Whether the app counts what is used and sends it (`statistics`).
    pub statistics: bool,
}

impl Default for Interface {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            accent_color: AccentColor::default(),
            author: String::new(),
            interface_font: InterfaceFont::default(),
            interface_text: InterfaceText::default(),
            interface_size: InterfaceSize::default(),
            statistics: true,
        }
    }
}

impl Global for Interface {}

impl Interface {
    pub fn comment_author(&self) -> String {
        if self.author.trim().is_empty() {
            default_author()
        } else {
            self.author.trim().to_owned()
        }
    }

    /// Installs these settings and restyles the theme and every window.
    pub fn apply(self, appearance: WindowAppearance, cx: &mut App) {
        let mode = match self.appearance {
            Appearance::Automatic => ThemeMode::from(appearance),
            Appearance::Light => ThemeMode::Light,
            Appearance::Dark => ThemeMode::Dark,
        };
        let interface_font = self.interface_font;
        let ink = self.interface_text.ink(mode == ThemeMode::Dark);
        let accent = self.accent_color;
        let before = cx.try_global::<Self>().map(|before| before.statistics);
        if before.is_some_and(|before| before != self.statistics) {
            crate::statistics::turn(self.statistics);
        }
        cx.set_global(self);
        Theme::change(mode, None, cx);
        let text = metrics::text(cx);
        let mono = metrics::text_mono(cx);
        Theme::update(cx, |theme| {
            theme.font_family = interface_font.family();
            theme.mono_font_family = "IBM Plex Mono".into();
            // gpui-component sizes its widgets in rems and sets most of their
            // text at 0.875 rem. Scaling the rem so that 0.875 rem is our body
            // text puts menus and inputs on the same scale as the rest of
            // the interface: 13 pt text and 24 pt menu rows at the standard size.
            theme.font_size = text / 0.875;
            theme.mono_font_size = mono;
            theme.radius = metrics::RADIUS_POPOVER;
            theme.radius_lg = metrics::RADIUS_CARD;
            let palette = Palette::new(mode == ThemeMode::Dark, accent).ink(ink);
            theme.primary = palette.accent;
            theme.button_primary = palette.accent;
            theme.button_primary_hover = palette.accent_hover;
            theme.button_primary_active = palette.accent;
            theme.button_primary_foreground = white();
            theme.background = palette.paper;
            theme.foreground = palette.ink;
            theme.border = palette.border;
            theme.muted_foreground = palette.muted;
            theme.accent = palette.selection;
            theme.accent_foreground = palette.ink;
        });
        let scrollbar = &mut base::Theme::global_mut(cx).scrollbar;
        let thumb = Palette::new(mode == ThemeMode::Dark, accent).muted;
        *scrollbar = scrollbar
            .clone()
            .with_motion(
                scrollbar
                    .motion()
                    .with_idle(Duration::from_secs(1))
                    .with_exit(Duration::from_millis(150)),
            )
            .with_styles(
                base::ScrollbarStyles::default()
                    .track(|style| {
                        style
                            .bg(transparent_black())
                            .width(metrics::SCROLLBAR_TRACK)
                    })
                    .track_hover(|style| style.bg(transparent_black()))
                    .track_active(|style| style.bg(transparent_black()))
                    .thumb(|style| {
                        style
                            .bg(thumb.opacity(0.55))
                            .width(metrics::SCROLLBAR_THUMB)
                            .radius(metrics::RADIUS)
                    })
                    .thumb_hover(|style| {
                        style
                            .bg(thumb.opacity(0.75))
                            .width(metrics::SCROLLBAR_THUMB_ACTIVE)
                            .radius(metrics::SCROLLBAR_THUMB_ACTIVE_RADIUS)
                    })
                    .thumb_active(|style| {
                        style
                            .bg(thumb)
                            .width(metrics::SCROLLBAR_THUMB_ACTIVE)
                            .radius(metrics::SCROLLBAR_THUMB_ACTIVE_RADIUS)
                    }),
            );
        cx.refresh_windows();
    }
}

/// An app's settings, with a flattened [Interface] in its JSON object.
pub trait Settings: Global + Clone + Default + PartialEq + Serialize + DeserializeOwned {
    /// The colours to choose from.
    const ACCENTS: &[AccentColor] = &[AccentColor::Green, AccentColor::Blue, AccentColor::Orange];

    fn interface(&self) -> &Interface;
    fn interface_mut(&mut self) -> &mut Interface;

    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

type SettingsSnapshot = Result<Option<String>, String>;

struct SettingsWrite {
    changes: Map<String, Value>,
    done: async_channel::Sender<(SettingsSnapshot, Option<String>)>,
    open: Vec<async_channel::Sender<io::Result<()>>>,
}

fn merge_settings(contents: &mut Map<String, Value>, changes: Map<String, Value>) {
    for (key, value) in changes {
        match (contents.get_mut(&key), value) {
            (Some(Value::Object(existing)), Value::Object(current)) => {
                merge_settings(existing, current);
            }
            (_, value) => {
                contents.insert(key, value);
            }
        }
    }
}

fn changed_settings(before: &Map<String, Value>, after: Map<String, Value>) -> Map<String, Value> {
    after
        .into_iter()
        .filter_map(|(key, value)| {
            let value = match (before.get(&key), value) {
                (Some(Value::Object(before)), Value::Object(after)) => {
                    let changes = changed_settings(before, after);
                    if changes.is_empty() {
                        return None;
                    }
                    Value::Object(changes)
                }
                (Some(before), after) if *before == after => return None,
                (_, after) => after,
            };
            Some((key, value))
        })
        .collect()
}

/// One snapshot and watcher for all windows in this app.
pub struct SettingsFile<S> {
    settings: PhantomData<S>,
    snapshot: SettingsSnapshot,
    revision: u64,
    error: Option<SharedString>,
    watcher: Option<Task<()>>,
    writer: Option<Writer<SettingsWrite>>,
    write: Option<Task<()>>,
}

impl<S: Settings> Global for SettingsFile<S> {}

impl<S: Settings> SettingsFile<S> {
    fn read(path: &Path) -> SettingsSnapshot {
        read_optional(path).map_err(|error| error.to_string())
    }

    fn contents(snapshot: &SettingsSnapshot) -> Result<Map<String, Value>, String> {
        Ok(snapshot
            .as_ref()
            .map_err(Clone::clone)?
            .as_ref()
            .map(|text| serde_json::from_str(text).map_err(|error| error.to_string()))
            .transpose()?
            .unwrap_or_default())
    }

    fn decode(snapshot: &SettingsSnapshot) -> Result<S, String> {
        Self::decode_map(Self::contents(snapshot)?)
    }

    fn decode_map(contents: Map<String, Value>) -> Result<S, String> {
        let settings: S =
            serde_json::from_value(Value::Object(contents)).map_err(|error| error.to_string())?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn parse(text: &str) -> Result<S, String> {
        Self::decode_map(serde_json::from_str(text).map_err(|error| error.to_string())?)
    }

    pub fn observe_appearance(window: &Window) -> Subscription {
        window.observe_window_appearance(|window, cx| {
            let settings = cx.global::<S>();
            if settings.interface().appearance == Appearance::Automatic {
                Self::apply_settings(settings.clone(), window.appearance(), cx);
            }
        })
    }

    fn apply_settings(settings: S, appearance: WindowAppearance, cx: &mut App) {
        let interface = settings.interface().clone();
        cx.set_global(settings);
        interface.apply(appearance, cx);
    }

    fn encode(settings: &S) -> io::Result<Map<String, Value>> {
        let Value::Object(contents) = serde_json::to_value(settings)? else {
            unreachable!()
        };
        Ok(contents)
    }

    fn publish(path: &Path, changes: Map<String, Value>) -> io::Result<String> {
        let (snapshot, expected) = match read_version(path) {
            Ok((bytes, version)) => (
                Some(String::from_utf8(bytes).map_err(io::Error::other)?),
                Some(version),
            ),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (None, None),
            Err(error) => return Err(error),
        };
        let mut contents = Self::contents(&Ok(snapshot)).map_err(io::Error::other)?;
        Self::decode_map(contents.clone()).map_err(io::Error::other)?;
        merge_settings(&mut contents, changes);
        // Only what was chosen is written, so that a better default reaches
        // everyone who did not choose.
        Self::decode_map(contents.clone()).map_err(io::Error::other)?;
        let mut text = serde_json::to_string_pretty(&contents)?;
        text.push('\n');
        publish::create_directories(path.parent().unwrap())?;
        let publication = Publisher::default().write(path, expected.as_ref(), |file| {
            file.write_all(text.as_bytes())
        })?;
        if let Publish::Written {
            conflict: Some(path),
            ..
        } = &publication
        {
            let mut args = FluentArgs::new();
            args.set("path", path.display().to_string());
            return Err(io::Error::other(
                tr_args("settings-save-conflict", &args).to_string(),
            ));
        }
        publication.checked()?;
        Ok(text)
    }

    pub fn initialize(path: &Path, cx: &mut App) {
        if cx.has_global::<Self>() {
            return;
        }
        let snapshot = Self::read(path);
        let settings = Self::decode(&snapshot);
        cx.set_global(Self {
            settings: PhantomData,
            snapshot,
            revision: 0,
            error: None,
            watcher: None,
            writer: None,
            write: None,
        });
        cx.on_app_quit(|cx| {
            Self::flush(cx);
            std::future::ready(())
        })
        .detach();
        Self::apply(settings, cx.window_appearance(), cx);
    }

    pub fn watch(path: PathBuf, cx: &mut App) {
        if cx.global::<Self>().watcher.is_some() {
            return;
        }
        let watcher = cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(650))
                    .await;
                let revision = cx.update(|cx| {
                    let file = cx.global::<Self>();
                    file.write.is_none().then_some(file.revision)
                });
                let Some(revision) = revision else {
                    continue;
                };
                let path = path.clone();
                let snapshot = cx
                    .background_executor()
                    .spawn(async move { Self::read(&path) })
                    .await;
                cx.update(|cx| {
                    let file = cx.global::<Self>();
                    // A read already in flight can predate an app write.
                    if file.revision == revision
                        && file.write.is_none()
                        && file.snapshot != snapshot
                    {
                        let settings = Self::decode(&snapshot);
                        cx.global_mut::<Self>().snapshot = snapshot;
                        Self::apply(settings, cx.window_appearance(), cx);
                    }
                });
            }
        });
        cx.global_mut::<Self>().watcher = Some(watcher);
    }

    pub fn change(
        path: &Path,
        change: impl FnOnce(&mut S),
        window: &Window,
        cx: &mut App,
    ) -> io::Result<()> {
        let mut settings = cx.global::<S>().clone();
        let before = Self::encode(&settings)?;
        change(&mut settings);
        settings.validate().map_err(io::Error::other)?;
        let changes = changed_settings(&before, Self::encode(&settings)?);
        Self::queue(path, changes, None, cx)?;
        Self::apply(Ok(settings), window.appearance(), cx);
        Ok(())
    }

    fn queue(
        path: &Path,
        changes: Map<String, Value>,
        open: Option<async_channel::Sender<io::Result<()>>>,
        cx: &mut App,
    ) -> io::Result<()> {
        let file = cx.global_mut::<Self>();
        if file.writer.is_none() {
            let path = path.to_owned();
            file.writer = Some(Writer::new(move |job: SettingsWrite| {
                let (snapshot, error) = match Self::publish(&path, job.changes) {
                    Ok(text) => (Ok(Some(text)), None),
                    Err(error) => (Self::read(&path), Some(error.to_string())),
                };
                for open in job.open {
                    let _ = open.try_send(path.metadata().map(|_| ()));
                }
                let _ = job.done.try_send((snapshot, error));
            })?);
        }
        let (done, result) = async_channel::bounded(1);
        file.writer.as_ref().unwrap().submit(
            SettingsWrite {
                changes,
                done,
                open: open.into_iter().collect(),
            },
            |pending, next| {
                merge_settings(&mut pending.changes, next.changes);
                pending.done = next.done;
                pending.open.extend(next.open);
            },
        );
        file.revision += 1;
        let task = cx.spawn(async move |cx| {
            if let Some((snapshot, error)) = receive(result, cx.background_executor()).await {
                cx.update(|cx| {
                    let settings = Self::decode(&snapshot);
                    let file = cx.global_mut::<Self>();
                    file.snapshot = snapshot;
                    file.write = None;
                    Self::apply(settings, cx.window_appearance(), cx);
                    if let Some(error) = error {
                        let mut args = FluentArgs::new();
                        args.set("error", error);
                        cx.global_mut::<Self>().error = Some(tr_args("settings-save-error", &args));
                        cx.refresh_windows();
                    }
                });
            }
        });
        let file = cx.global_mut::<Self>();
        file.write = Some(task);
        Ok(())
    }

    /// Opening or revealing the file externally requires it to exist first.
    pub fn access<W: 'static>(
        path: PathBuf,
        reveal: Option<fn(&Path) -> io::Result<()>>,
        workspace: &mut W,
        report: fn(&mut W, &Path, io::Error, &mut Context<W>),
        cx: &mut Context<W>,
    ) {
        let result = match Self::ensure_exists(&path, cx) {
            Ok(result) => result,
            Err(error) => return report(workspace, &path, error, cx),
        };
        cx.spawn(async move |workspace, cx| {
            if let Some(ready) = receive(result, cx.background_executor()).await {
                let _ = workspace.update(cx, |workspace, cx| {
                    let result = ready.and_then(|()| {
                        if let Some(reveal) = reveal {
                            reveal(&path)
                        } else {
                            cx.open_with_system(&path);
                            Ok(())
                        }
                    });
                    if let Err(error) = result {
                        report(workspace, &path, error, cx);
                    }
                });
            }
        })
        .detach();
    }

    fn ensure_exists(
        path: &Path,
        cx: &mut App,
    ) -> io::Result<async_channel::Receiver<io::Result<()>>> {
        let (done, result) = async_channel::bounded(1);
        if path.try_exists()? {
            let _ = done.try_send(Ok(()));
        } else {
            Self::queue(path, Map::new(), Some(done), cx)?;
        }
        Ok(result)
    }

    #[doc(hidden)]
    pub fn flush(cx: &App) {
        if let Some(writer) = cx
            .try_global::<Self>()
            .and_then(|file| file.writer.as_ref())
        {
            writer.flush();
        }
    }

    pub fn error(cx: &App) -> Option<SharedString> {
        cx.global::<Self>().error.clone()
    }

    fn apply(settings: Result<S, String>, appearance: WindowAppearance, cx: &mut App) {
        let error = match settings {
            Ok(settings) => {
                if cx.try_global::<S>() != Some(&settings) {
                    if cx.try_global::<Interface>() == Some(settings.interface()) {
                        cx.set_global(settings);
                        cx.refresh_windows();
                    } else {
                        Self::apply_settings(settings, appearance, cx);
                    }
                }
                None
            }
            Err(error) => {
                if !cx.has_global::<S>() {
                    Self::apply_settings(S::default(), appearance, cx);
                }
                let mut args = FluentArgs::new();
                args.set("error", error);
                Some(tr_args("settings-load-error", &args))
            }
        };
        if cx.global::<Self>().error != error {
            cx.global_mut::<Self>().error = error;
            cx.refresh_windows();
        }
    }
}

pub(crate) fn default_author() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        platform_author().unwrap_or_else(|| tr("comment-unknown-author").to_string())
    })
    .clone()
}

#[cfg(target_os = "macos")]
fn platform_author() -> Option<String> {
    let output = std::process::Command::new("/usr/bin/id")
        .arg("-F")
        .output()
        .ok()?;
    let name = String::from_utf8(output.stdout).ok()?;
    (output.status.success() && !name.trim().is_empty()).then(|| name.trim().to_owned())
}

#[cfg(target_os = "windows")]
fn platform_author() -> Option<String> {
    use windows_sys::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};

    let mut length = 0;
    // Query the size, then pass a writable buffer of that many UTF-16 units.
    unsafe { GetUserNameExW(NameDisplay, std::ptr::null_mut(), &mut length) };
    if length != 0 {
        let mut name = vec![0; length as usize];
        if unsafe { GetUserNameExW(NameDisplay, name.as_mut_ptr(), &mut length) } {
            let end = name
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(name.len());
            return String::from_utf16(&name[..end]).ok();
        }
    }
    let username = std::env::var_os("USERNAME")?;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Globalization::lstrlenW,
        NetworkManagement::NetManagement::{NetApiBufferFree, NetUserGetInfo, USER_INFO_10},
    };
    let wide: Vec<_> = username.encode_wide().chain([0]).collect();
    let mut buffer = std::ptr::null_mut();
    // NetUserGetInfo allocates a USER_INFO_10 record until NetApiBufferFree.
    if unsafe { NetUserGetInfo(std::ptr::null(), wide.as_ptr(), 10, &mut buffer) } == 0
        && !buffer.is_null()
    {
        let name = unsafe { (*buffer.cast::<USER_INFO_10>()).usri10_full_name };
        let full = if name.is_null() {
            None
        } else {
            let length = unsafe { lstrlenW(name) };
            String::from_utf16(unsafe { std::slice::from_raw_parts(name, length as usize) }).ok()
        };
        unsafe { NetApiBufferFree(buffer.cast()) };
        if let Some(full) = full.filter(|full| !full.trim().is_empty()) {
            return Some(full);
        }
    }
    username
        .into_string()
        .ok()
        .filter(|name| !name.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, fs, io, path::PathBuf};

    use publish::{Checkpoint, with_checkpoints};
    use serde_json::json;

    use super::{Interface, Settings, SettingsFile};

    impl Settings for Interface {
        fn interface(&self) -> &Interface {
            self
        }

        fn interface_mut(&mut self) -> &mut Interface {
            self
        }
    }

    #[test]
    fn refuses_to_publish_over_an_external_edit_during_staging() {
        thread_local! {
            static EDIT: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
        }
        const EXTERNAL: &str = r#"{"appearance":"dark","author":"Outside Folio"}"#;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, "{}").unwrap();
        EDIT.with(|edit| *edit.borrow_mut() = path.clone());
        let hook = |point| {
            if point == Checkpoint::Check {
                EDIT.with(|edit| fs::write(&*edit.borrow(), EXTERNAL).unwrap());
            }
        };
        let changes = json!({"appearance":"light"}).as_object().unwrap().clone();
        let error = with_checkpoints(hook, || {
            SettingsFile::<Interface>::publish(&path, changes).unwrap_err()
        });
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), EXTERNAL);
        assert_eq!(directory.path().read_dir().unwrap().count(), 1);
    }
}
