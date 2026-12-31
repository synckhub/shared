//! What other programs put in the clipboard beside plain text.

/// The part of a page that was copied.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Html {
    pub fragment: String,
    /// The page before it, with its styles.
    pub context: Option<String>,
    pub source_url: Option<String>,
}

/// What a program gives for others that can hold its files in theirs.
#[derive(Clone, Debug, PartialEq)]
pub struct Embedded {
    /// `Embed Source`: a compound file with the whole file in it.
    pub file: Vec<u8>,
    /// `Object Descriptor`: which part of it was copied.
    pub about: Vec<u8>,
}

pub use native::*;

#[cfg(target_os = "macos")]
mod native {
    use super::{Embedded, Html};
    use gpui_kit::{ClipboardEntry, Image, ImageFormat};
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeHTML, NSPasteboardTypeRTF};
    use objc2_foundation::NSString;

    /// Adds the HTML of a copy beside the text that GPUI wrote.
    pub fn write_html(html: &str) {
        NSPasteboard::generalPasteboard()
            .setString_forType(&NSString::from_str(html), unsafe { NSPasteboardTypeHTML });
    }

    /// A picture that is there beside a text, which GPUI does not say.
    pub fn image() -> Option<ClipboardEntry> {
        // GPUI's macOS reader returns early when it finds plain text.
        let board = NSPasteboard::generalPasteboard();
        let types = board.types()?;
        for (kind, format) in [
            ("public.png", ImageFormat::Png),
            ("public.jpeg", ImageFormat::Jpeg),
            ("com.compuserve.gif", ImageFormat::Gif),
            ("org.webmproject.webp", ImageFormat::Webp),
            ("public.tiff", ImageFormat::Tiff),
            ("com.microsoft.bmp", ImageFormat::Bmp),
        ] {
            let kind = NSString::from_str(kind);
            if types.containsObject(&kind)
                && let Some(data) = board.dataForType(&kind)
            {
                return Some(ClipboardEntry::Image(Image::from_bytes(
                    format,
                    data.to_vec(),
                )));
            }
        }
        None
    }

    pub fn html() -> Option<Html> {
        NSPasteboard::generalPasteboard()
            .stringForType(unsafe { NSPasteboardTypeHTML })
            .map(|html| Html {
                fragment: html.to_string(),
                ..Html::default()
            })
    }

    pub fn rtf() -> Option<Vec<u8>> {
        NSPasteboard::generalPasteboard()
            .dataForType(unsafe { NSPasteboardTypeRTF })
            .map(|data| data.to_vec())
    }

    pub fn embedded() -> Option<Embedded> {
        let board = NSPasteboard::generalPasteboard();
        let types = board.types()?;
        let read = |kind: &str| {
            let kind = NSString::from_str(kind);
            let is_there = types.containsObject(&kind);
            is_there.then(|| board.dataForType(&kind))?
        };
        Some(Embedded {
            about: read("com.microsoft.Object-Descriptor")?.to_vec(),
            file: read("com.microsoft.Embed-Source")?.to_vec(),
        })
    }
}

#[cfg(target_os = "windows")]
mod native {
    use super::{Embedded, Html, html_clipboard, html_fragment};
    use std::{ptr, slice, str, thread, time::Duration};
    use windows::Win32::System::{
        Com::{
            DVASPECT_CONTENT, FORMATETC, STATFLAG_NONAME, STATSTG, STGC_DEFAULT, STGM_CREATE,
            STGM_READWRITE, STGM_SHARE_EXCLUSIVE,
            StructuredStorage::{
                CreateILockBytesOnHGlobal, IStorage, StgCreateDocfileOnILockBytes,
            },
            TYMED_ISTORAGE,
        },
        Ole::{OleGetClipboard, ReleaseStgMedium},
    };
    use windows_sys::Win32::System::{
        DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
            SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
    };

    struct Clipboard;

    impl Clipboard {
        /// Opening the clipboard prevents changes until the guard closes it. Programs that keep
        /// what was copied, Windows itself among them, do so for a moment after each change.
        fn open() -> Option<Self> {
            for wait in [0, 5, 10, 20, 40, 80] {
                thread::sleep(Duration::from_millis(wait));
                if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
                    return Some(Self);
                }
            }
            None
        }
    }

    impl Drop for Clipboard {
        fn drop(&mut self) {
            unsafe { CloseClipboard() };
        }
    }

    /// Adds the HTML of a copy beside the text that GPUI wrote.
    pub fn write_html(html: &str) {
        let mut data = html_clipboard(html).into_bytes();
        data.push(0);
        let Some(_clipboard) = Clipboard::open() else {
            return;
        };
        unsafe {
            let format = RegisterClipboardFormatW(windows_sys::w!("HTML Format"));
            let memory = GlobalAlloc(GMEM_MOVEABLE, data.len());
            if format == 0 || memory.is_null() {
                return;
            }
            let target = GlobalLock(memory);
            if target.is_null() {
                return;
            }
            ptr::copy_nonoverlapping(data.as_ptr(), target.cast::<u8>(), data.len());
            GlobalUnlock(memory);
            // The system owns the memory from here on.
            SetClipboardData(format, memory);
        }
    }

    pub fn html() -> Option<Html> {
        clipboard_format(windows_sys::w!("HTML Format"), |bytes| {
            html_fragment(str::from_utf8(bytes.split(|b| *b == 0).next()?).ok()?)
        })
    }

    pub fn rtf() -> Option<Vec<u8>> {
        clipboard_format(windows_sys::w!("Rich Text Format"), |bytes| {
            // CF_RTF is null-terminated, but an embedded binary group may contain nulls.
            let end = bytes.iter().rposition(|b| *b != 0)? + 1;
            Some(bytes[..end].to_vec())
        })
    }

    pub fn embedded() -> Option<Embedded> {
        let about = clipboard_format(windows_sys::w!("Object Descriptor"), |bytes| {
            Some(bytes.to_vec())
        })?;
        let format = unsafe { RegisterClipboardFormatW(windows_sys::w!("Embed Source")) };
        let wanted = FORMATETC {
            cfFormat: u16::try_from(format).ok()?,
            ptd: ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_ISTORAGE.0 as u32,
        };
        let file = unsafe {
            let mut medium = OleGetClipboard().ok()?.GetData(&wanted).ok()?;
            let is_storage = medium.tymed == TYMED_ISTORAGE.0 as u32;
            let file = (*medium.u.pstg).as_ref().filter(|_| is_storage);
            let file = file.and_then(|storage| compound_file(storage).ok());
            ReleaseStgMedium(&mut medium);
            file?
        };
        Some(Embedded { file, about })
    }

    /// The bytes that a storage has as a file.
    fn compound_file(storage: &IStorage) -> windows::core::Result<Vec<u8>> {
        unsafe {
            let bytes = CreateILockBytesOnHGlobal(None, true)?;
            let mode = STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE;
            let copy = StgCreateDocfileOnILockBytes(&bytes, mode, 0)?;
            storage.CopyTo(None, None, &copy)?;
            copy.Commit(STGC_DEFAULT.0 as u32)?;
            let mut about = STATSTG::default();
            bytes.Stat(&mut about, STATFLAG_NONAME.0 as u32)?;
            let mut file = vec![0; about.cbSize as usize];
            let mut read = 0;
            bytes.ReadAt(
                0,
                file.as_mut_ptr().cast(),
                file.len() as u32,
                Some(&mut read),
            )?;
            file.truncate(read as usize);
            Ok(file)
        }
    }

    fn clipboard_format<T>(
        name: windows_sys::core::PCWSTR,
        read: impl FnOnce(&[u8]) -> Option<T>,
    ) -> Option<T> {
        let _clipboard = Clipboard::open()?;
        let format = unsafe { RegisterClipboardFormatW(name) };
        if format == 0 {
            return None;
        }
        let data = unsafe { GetClipboardData(format) };
        if data.is_null() {
            return None;
        }
        let size = unsafe { GlobalSize(data) };
        let bytes = unsafe { GlobalLock(data) };
        if bytes.is_null() {
            return None;
        }
        let result = read(unsafe { slice::from_raw_parts(bytes.cast::<u8>(), size) });
        unsafe { GlobalUnlock(data) };
        result
    }
}

#[cfg(any(target_os = "windows", test))]
fn html_fragment(clipboard: &str) -> Option<Html> {
    // CF_HTML offsets refer to bytes. Get the context separately so Word's
    // stylesheet and browser source URL survive without pasting unselected text.
    let field = |name| {
        clipboard
            .lines()
            .take_while(|line| !line.trim_start().starts_with('<'))
            .find_map(|line| line.strip_prefix(name))
            .map(str::trim)
    };
    let offset = |name| field(name)?.parse::<usize>().ok();
    let start = offset("StartFragment:")?;
    let fragment = clipboard.get(start..offset("EndFragment:")?)?.to_owned();
    let context = offset("StartHTML:")
        .and_then(|begin| clipboard.get(begin..start))
        .map(str::to_owned);
    let source_url = field("SourceURL:").map(str::to_owned);
    Some(Html {
        fragment,
        context,
        source_url,
    })
}

/// A page in the form of CF_HTML, whose heading counts bytes.
#[cfg(any(target_os = "windows", test))]
fn html_clipboard(html: &str) -> String {
    const START: &str = "<!--StartFragment-->";
    let heading = |[page, end, from, to]: [usize; 4]| {
        format!(
            "Version:0.9\r\nStartHTML:{page:010}\r\nEndHTML:{end:010}\r\nStartFragment:{from:010}\r\nEndFragment:{to:010}\r\n"
        )
    };
    let page = heading([0; 4]).len();
    let from = html.find(START).map_or(0, |at| at + START.len());
    let to = html.rfind("<!--EndFragment-->").unwrap_or(html.len());
    heading([page, page + html.len(), page + from, page + to]) + html
}

#[cfg(test)]
mod tests {
    use super::{Html, html_clipboard, html_fragment};

    #[test]
    fn the_windows_form_of_a_copy_gives_back_its_fragment() {
        let page = "<html><head><style>p{margin:0}</style></head><body><!--StartFragment--><p>Café</p><!--EndFragment--></body></html>";
        let Html {
            fragment, context, ..
        } = html_fragment(&html_clipboard(page)).unwrap();
        assert_eq!(fragment, "<p>Café</p>");
        assert!(context.unwrap().starts_with("<html><head><style>"));
    }

    #[test]
    fn windows_html_clipboard_uses_utf8_fragment_byte_offsets() {
        let heading = "Version:1.0\r\nStartFragment:00000000\r\nEndFragment:00000000\r\n";
        let before = "<html><!-- café -->";
        let fragment = "<img src=\"data:image/png;base64,AA==\">";
        let start = heading.len() + before.len();
        let end = start + fragment.len();
        let clipboard = format!(
            "Version:1.0\r\nStartFragment:{start:08}\r\nEndFragment:{end:08}\r\n{before}{fragment}</html>"
        );
        assert_eq!(html_fragment(&clipboard).unwrap().fragment, fragment);
        assert!(html_fragment(&clipboard.replace("EndFragment:", "EndHTML:")).is_none());
    }

    #[test]
    fn windows_html_clipboard_keeps_row_tags_styles_and_source_url() {
        let fields = |html, start, end| {
            format!(
                "Version:1.0\r\nStartHTML:{html:08}\r\nStartFragment:{start:08}\r\nEndFragment:{end:08}\r\nSourceURL:https://example.test/agreements/\r\n"
            )
        };
        let context = "<html><head><style>td.mark {font-weight:bold}</style></head><body><p>Unselected café</p><table>";
        let fragment = "<tr><th>Party</th><th>Terms</th></tr><tr><td class='mark'>Buyer</td><td><a href='notice'>Notice</a></td></tr>";
        let html = fields(0, 0, 0).len();
        let start = html + context.len();
        let end = start + fragment.len();
        let data = format!(
            "{}{context}{fragment}</table></body></html>",
            fields(html, start, end)
        );
        assert_eq!(
            html_fragment(&data),
            Some(Html {
                fragment: fragment.into(),
                context: Some(context.into()),
                source_url: Some("https://example.test/agreements/".into()),
            })
        );
    }
}
