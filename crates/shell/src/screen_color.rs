//! A colour that somebody takes from anywhere on the screen.

use async_channel::Sender;
use gpui_kit::{App, Window, component::menu::PopupMenuItem};

use crate::l10n::tr;

/// Lets the user click on a colour on the screen. Nothing happens if they give up.
pub fn pick(
    window: &mut Window,
    cx: &mut App,
    done: impl FnOnce([u8; 3], &mut Window, &mut App) + 'static,
) {
    let (sender, color) = async_channel::bounded(1);
    native::ask(sender);
    window
        .spawn(cx, async move |cx| {
            if let Ok(color) = color.recv().await {
                let _ = cx.update(|window, cx| {
                    window.activate_window();
                    done(color, window, cx);
                });
            }
        })
        .detach();
}

/// The item of a menu of colours for it. It gives the colour as `#1f4e79`.
pub fn item(done: impl Fn(&str, &mut Window, &mut App) + Clone + 'static) -> PopupMenuItem {
    PopupMenuItem::new(tr("color-from-screen")).on_click(move |_, window, cx| {
        let done = done.clone();
        pick(window, cx, move |color, window, cx| {
            done(&code(color), window, cx)
        });
    })
}

pub fn code([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

#[cfg(target_os = "macos")]
mod native {
    use std::cell::Cell;

    use block2::RcBlock;
    use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace};

    /// The magnifying glass of the system, which can see other programs without a permission.
    pub fn ask(sender: super::Sender<[u8; 3]>) {
        let sender = Cell::new(Some(sender));
        let done = RcBlock::new(move |color: *mut NSColor| {
            // SAFETY: It is a colour that lives as long as the call, or null if they gave up.
            let color = unsafe { color.as_ref() };
            let color =
                color.and_then(|own| own.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()));
            if let (Some(color), Some(sender)) = (color, sender.take()) {
                let parts = [
                    color.redComponent(),
                    color.greenComponent(),
                    color.blueComponent(),
                ];
                let _ = sender.try_send(parts.map(|part| (part * 255.).round() as u8));
            }
        });
        // SAFETY: It calls the block once, on this thread, and keeps itself until then.
        unsafe { NSColorSampler::new().showSamplerWithSelectionHandler(&done) };
    }
}

#[cfg(target_os = "windows")]
mod native {
    use std::{cell::RefCell, ptr::null_mut};

    use windows_sys::Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{GetDC, GetPixel, ReleaseDC},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CallNextHookEx, HC_ACTION, HHOOK, MSLLHOOKSTRUCT, SetWindowsHookExW,
            UnhookWindowsHookEx, WH_MOUSE_LL, WM_LBUTTONDOWN, WM_RBUTTONDOWN,
        },
    };

    thread_local! {
        static ASKED: RefCell<Option<(HHOOK, super::Sender<[u8; 3]>)>> = const { RefCell::new(None) };
    }

    /// The next click anywhere takes the colour there, and does nothing else. One with the
    /// right button gives up.
    pub fn ask(sender: super::Sender<[u8; 3]>) {
        end(None);
        // SAFETY: The hook is a function of this program, and this thread reads messages.
        let hook =
            unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(click), GetModuleHandleW(null_mut()), 0) };
        if !hook.is_null() {
            ASKED.set(Some((hook, sender)));
        }
    }

    fn end(color: Option<[u8; 3]>) {
        if let Some((hook, sender)) = ASKED.take() {
            // SAFETY: It was set by `ask` and is removed once.
            unsafe { UnhookWindowsHookEx(hook) };
            if let Some(color) = color {
                let _ = sender.try_send(color);
            }
        }
    }

    unsafe extern "system" fn click(code: i32, kind: WPARAM, about: LPARAM) -> LRESULT {
        let is_event = code == HC_ACTION as i32;
        match kind as u32 {
            WM_LBUTTONDOWN if is_event => {
                // SAFETY: For this kind of hook Windows gives this structure, and the picture of
                // the whole screen is given back.
                let pixel = unsafe {
                    let at = (*(about as *const MSLLHOOKSTRUCT)).pt;
                    let screen = GetDC(null_mut());
                    let pixel = GetPixel(screen, at.x, at.y);
                    ReleaseDC(null_mut(), screen);
                    pixel
                };
                let [red, green, blue, rest] = pixel.to_le_bytes();
                end((rest == 0).then_some([red, green, blue]));
                1
            }
            WM_RBUTTONDOWN if is_event => {
                end(None);
                1
            }
            // SAFETY: It gets what this one got.
            _ => unsafe { CallNextHookEx(null_mut(), code, kind, about) },
        }
    }
}
