//! Starting an app: platform defaults and the requests to open files.
use std::path::PathBuf;

/// What the system, or another process of this app, asks the running one.
pub enum Request {
    Open(Vec<PathBuf>),
    /// The installer waits to replace or remove the app.
    #[cfg(target_os = "windows")]
    Close,
}

/// The local path of a `file:` URL that the system asked the app to open.
pub fn file_url_path(input: &str) -> Option<PathBuf> {
    let url = url::Url::parse(input).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    url.to_file_path().ok()
}

#[cfg(test)]
#[test]
fn decodes_local_file_urls() {
    let (prefix, root) = if cfg!(windows) {
        ("C:/", "C:\\")
    } else {
        ("", "/")
    };
    for (host, escaped, name) in [
        ("", "Mutual%20NDA.folio", "Mutual NDA.folio"),
        (
            "localhost",
            "Se%C3%B1ora%20%E5%A5%91%E7%B4%84.folio",
            "Señora 契約.folio",
        ),
        ("", "%2520%23.folio", "%20#.folio"),
    ] {
        let url = format!("file://{host}/{prefix}{escaped}");
        assert_eq!(
            file_url_path(&url),
            Some(PathBuf::from(root).join(name)),
            "{url}"
        );
    }
    assert_eq!(file_url_path("https://example.test/Agreement.folio"), None);
    assert_eq!(file_url_path("folio:/Agreement.folio"), None);
    assert_eq!(file_url_path("not a URL"), None);
}

/// Draw interface text without macOS font smoothing, which thickens every
/// stem. The text then matches Safari, Word and SynckHub. An explicit
/// `AppleFontSmoothing` setting for the app still wins: these are only
/// registration defaults, read by GPUI once at startup.
#[cfg(target_os = "macos")]
pub fn register_font_smoothing_default() {
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSDictionary, NSNumber, NSString, NSUserDefaults, ns_string};

    let value = NSNumber::new_i32(0);
    let defaults = NSDictionary::<NSString, AnyObject>::from_slices(
        &[ns_string!("AppleFontSmoothing")],
        &[&value],
    );
    // SAFETY: the dictionary has an NSString key and an NSNumber value.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
}

/// Inter is the default interface face in every app.
pub fn register_interface_fonts(cx: &gpui_kit::App) -> gpui_kit::Result<()> {
    use std::borrow::Cow;

    cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!("../../../assets/fonts/Inter-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf")),
    ])
}

/// Asks `may_end` before the system ends the app: Quit in the Dock, and logging
/// out or shutting down. Without this macOS ends it with its unsaved work.
/// `may_end` answers at once; if not, it is up to it to ask and to quit.
#[cfg(target_os = "macos")]
pub fn before_the_system_quits(
    cx: &gpui_kit::App,
    may_end: impl Fn(&mut gpui_kit::App) -> bool + 'static,
) {
    use objc2::{
        MainThreadMarker, ffi,
        runtime::{AnyObject, Imp, Sel},
        sel,
    };
    use objc2_app_kit::NSApplication;
    use std::cell::OnceCell;

    // NSApplicationTerminateReply.
    const CANCEL: usize = 0;
    const NOW: usize = 1;

    thread_local! {
        static MAY_END: OnceCell<Box<dyn Fn() -> bool>> = const { OnceCell::new() };
    }

    // macOS calls this between events, never with a sheet or a dialog open.
    unsafe extern "C-unwind" fn should_terminate(
        _delegate: *mut AnyObject,
        _: Sel,
        _app: *mut AnyObject,
    ) -> usize {
        let now = MAY_END.with(|may_end| may_end.get().is_none_or(|may_end| may_end()));
        if now { NOW } else { CANCEL }
    }

    let app = cx.to_async();
    let asked = MAY_END.with(|asked| asked.set(Box::new(move || app.update(&may_end))));
    assert!(asked.is_ok(), "one question before the system quits");
    let main = MainThreadMarker::new().expect("GPUI runs on the main thread");
    let delegate = NSApplication::sharedApplication(main)
        .delegate()
        .expect("GPUI's application delegate");
    // GPUI's delegate does not answer this. SAFETY: the function has the type
    // of `applicationShouldTerminate:`, which the encoding says.
    let added = unsafe {
        let delegate: &AnyObject = delegate.as_ref();
        ffi::class_addMethod(
            std::ptr::from_ref(delegate.class()).cast_mut(),
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<
                unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize,
                Imp,
            >(should_terminate),
            c"Q@:@".as_ptr(),
        )
    };
    assert!(added.as_bool(), "GPUI's delegate answers this itself");
}
