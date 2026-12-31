use gpui_kit::{App, Pixels, Size, point, px, size};

use crate::settings::{Interface, InterfaceSize};

#[cfg(any(test, feature = "test-support"))]
pub mod written;

pub const S2: Pixels = px(2.);
pub const S3: Pixels = px(3.);
pub const S4: Pixels = px(4.);
pub const S6: Pixels = px(6.);
pub const S8: Pixels = px(8.);
pub const S12: Pixels = px(12.);
pub const S16: Pixels = px(16.);
pub const S24: Pixels = px(24.);
pub const S32: Pixels = px(32.);

pub const BAR: Pixels = px(36.);
/// The title of a panel, level with the names of the ribbon.
pub const PANEL_HEADER: Pixels = px(46.);
pub const STATUS_BAR: Pixels = px(28.);
pub const RIBBON_CARD: Pixels = px(32.);
pub const RIBBON_TABS_HEIGHT: Pixels = px(30.);
/// The name of one tab always has a place.
pub const RIBBON_TAB_ROOM: Pixels = px(56.);
/// Between the title bar and the ribbon. Only the open tab crosses it.
pub const RIBBON_GAP: Pixels = px(6.);
/// Over the names of the ribbon.
pub const RIBBON_TOP: Pixels = S2;
pub const RIBBON_UNDERLINE_HEIGHT: Pixels = px(3.);
pub const RIBBON_UNDERLINE_RADIUS: Pixels = px(1.5);
pub const RIBBON_TAB_FIT_TOLERANCE: Pixels = px(0.5);
pub const RIBBON_GROUP_GAP: Pixels = S12;
pub const ROW_GAP: Pixels = Pixels::ZERO;
pub const ROW_INSET: Pixels = S8;
pub const INDENT: Pixels = S16;
pub const ICON: Pixels = S16;
pub const RIBBON_ICON: Pixels = px(16.);
pub const SMALL_ICON: Pixels = S12;
/// The box of a setting in the ribbon that is on or off.
pub const TICK: Pixels = px(14.);
pub const ICON_GAP: Pixels = S6;
pub const CONTROL_PAD: Pixels = S8;
pub const RAIL: Pixels = px(40.);
pub const RAIL_BUTTON: Pixels = px(28.);
pub const RAIL_ICON: Pixels = px(18.);
/// The boxes of the icons whose drawing fills more, or less, of it than the others do. So all look
/// as large.
pub const FULL_RAIL_ICON: Pixels = px(16.);
pub const LOOSE_RAIL_ICON: Pixels = px(20.);
pub const PANEL_PAD: Pixels = S12;
pub const NOTE_POPOVER_WIDTH: Pixels = px(280.);
pub const NOTE_EDITOR_WIDTH: Pixels = px(380.);
pub const UPDATE_WIDTH: Pixels = px(420.);
/// The bar to dictate with, which floats over the end of a text.
pub const DICTATION_BUTTON_WIDTH: Pixels = px(36.);
/// For a language with its country, as in `ES MX`.
pub const DICTATION_LONG_LANGUAGE_WIDTH: Pixels = px(56.);
/// The wave takes the place of the dots.
pub const DICTATION_WAVE_HEIGHT: Pixels = px(10.);
pub const DICTATION_WAVE_WIDTH: Pixels = px(48.);
pub const DICTATION_PROBLEM_WIDTH: Pixels = px(380.);
/// How far its bump with the dots rises over it.
pub const DICTATION_GRIP: Pixels = px(13.);
pub const DICTATION_GRIP_WIDTH: Pixels = px(92.);
/// At each side of it.
pub const DICTATION_GRIP_CURVE: Pixels = px(20.);
pub const LOCAL_AI_PANEL_WIDTH: Pixels = px(380.);
pub const LOCAL_AI_OUTPUT_HEIGHT: Pixels = px(240.);
pub const FORM_ROW: Pixels = BAR;
pub const FORM_LABEL: Pixels = px(128.);
pub const RADIUS: Pixels = S4;
pub const RADIUS_POPOVER: Pixels = S6;
pub const RADIUS_CARD: Pixels = S8;
pub const RADIUS_FULL: Pixels = px(9999.);
pub const SEPARATOR: Pixels = px(1.);
/// The line around something that is chosen.
pub const LINE: Pixels = px(1.5);
/// How high the field to choose a colour is.
pub const COLOR_FIELD: Pixels = px(140.);
pub const DIVIDER: Size<Pixels> = size(SEPARATOR, S16);
pub const DIALOG_PAD: Pixels = S16;
pub const DIALOG_GAP: Pixels = S12;
pub const DIALOG_S: Pixels = px(440.);
pub const DIALOG_M: Pixels = px(560.);
pub const DIALOG_L: Pixels = px(840.);

// Window and surface extents are fixed independently of the interface size.
pub const WINDOW: Size<Pixels> = size(px(1200.), px(780.));
pub const WINDOW_MIN: Size<Pixels> = size(px(840.), px(440.));
#[cfg(debug_assertions)]
pub const CAPTURE_WINDOW: Size<Pixels> = size(px(1440.), px(840.));
#[cfg(debug_assertions)]
pub const CAPTURE_DESIGN: Size<Pixels> = size(px(1440.), px(900.));
#[cfg(debug_assertions)]
pub const CAPTURE_NARROW: Size<Pixels> = size(px(840.), px(720.));
pub const TRAFFIC_LIGHTS_WIDTH: Pixels = px(82.);
pub const TRAFFIC_LIGHT_POSITION: gpui_kit::Point<Pixels> = point(S12, px(14.));
#[cfg(target_os = "windows")]
pub const CAPTION_BUTTON_WIDTH: Pixels = px(46.);
#[cfg(target_os = "windows")]
pub const CAPTION_ICON: Pixels = px(14.);
pub const APP_MENU_WIDTH: Pixels = BAR;
/// The icon of the app in the title bar.
pub const APP_SIGN: Pixels = px(20.);
/// The assistants' models, and beside them how hard they think.
pub const MODEL_LIST: Size<Pixels> = size(px(256.), px(240.));
pub const MODEL_EFFORTS: Pixels = px(144.);
pub const STATUS_TEXT_MAX_WIDTH: Pixels = px(360.);
pub const TAB_ACTION_RESERVE: Pixels = px(44.);
/// The button at the end of the tabs that restarts into a newer version.
pub const TITLE_UPDATE_WIDTH: Pixels = px(76.);
pub const TAB_HEIGHT: Pixels = px(30.);
/// The feet of the open tab are as wide.
pub const TAB_RADIUS: Pixels = S8;
pub const TAB_MIN_WIDTH: Pixels = px(108.);
pub const TAB_MAX_WIDTH: Pixels = px(220.);
pub const TOOLTIP_MAX_WIDTH: Pixels = px(480.);
pub const SIDEBAR_MIN: Pixels = px(196.);
pub const SIDEBAR_MAX: Pixels = px(448.);
/// How far a closed side reaches for a panel dragged to it.
pub const SIDEBAR_LANDING: Pixels = px(120.);
pub const DOCUMENT_MIN: Pixels = px(360.);
pub const DRAG_LABEL_MAX_WIDTH: Pixels = px(248.);
pub const START_MAX_WIDTH: Pixels = px(960.);
pub const START_LOGO: Pixels = px(52.);
pub const START_TILE_MIN_WIDTH: Pixels = px(140.);
pub const START_TILE_HEIGHT: Pixels = px(108.);
pub const START_LOW_TILE_HEIGHT: Pixels = px(56.);
pub const START_TILE_ICON: Pixels = px(36.);
pub const START_PART_ICON: Pixels = px(20.);
pub const START_FILE_ICON: Pixels = px(24.);
pub const SETTINGS: Size<Pixels> = size(px(920.), px(660.));
pub const SETTINGS_NAVIGATION: Pixels = px(200.);
pub const SETTINGS_SELECT_WIDTH: Pixels = px(200.);
pub const FIELDS_MAX_WIDTH: Pixels = px(880.);
pub const FIELD_NAME_MIN_WIDTH: Pixels = px(96.);
/// Room for "100%", so the buttons beside it stay where they are.
pub const ZOOM_VALUE: Pixels = px(44.);
pub const FIELD_SEARCH_WIDTH: Pixels = px(164.);
pub const FIELD_USES_WIDTH: Pixels = px(64.);
pub const IMAGE_DETAILS_MAX_HEIGHT: Pixels = px(120.);
pub const NOTICE_MAX_HEIGHT: Pixels = px(124.);
pub const RECOVERY_MAX_HEIGHT: Pixels = px(420.);
#[cfg(debug_assertions)]
pub const EXPLORER_CAPTURE_MENU: gpui_kit::Point<Pixels> = point(px(234.), px(156.));
pub const EXPLORER_CAPTURE_DRAG_LEFT: Pixels = px(152.);
pub const PICKER_TOP: Pixels = px(84.);
pub const PICKER_RESULTS_MAX_HEIGHT: Pixels = px(320.);
pub const LONG_MENU_MAX_HEIGHT: Pixels = px(460.);
/// Room beside a thing on a slide for when it comes and goes.
pub const ORDER_MARKS_WIDTH: Pixels = px(64.);
pub const SEND_LABEL_WIDTH: Pixels = px(96.);
/// The clause or line beside each place in the Terms panel.
pub const TERM_PLACE_WIDTH: Pixels = px(44.);
pub const INCLUDE_WIDTH: Pixels = px(280.);
pub const INCLUDE_HEIGHT: Pixels = px(240.);
pub const SEND_FORMATS_WIDTH: Pixels = px(240.);
/// Room for "10.5" in the box for a text size.
pub const TEXT_SIZE_WIDTH: Pixels = px(46.);
/// The letters of a name in a sign of the size `S24`.
pub const SIGN_TEXT: Pixels = px(10.);
pub const RIBBON_STYLE_WIDTH: Pixels = px(120.);
pub const RIBBON_STYLE_SHORT: Pixels = px(76.);
pub const SCROLLBAR_TRACK: Pixels = px(14.);
pub const SCROLLBAR_THUMB: Pixels = px(7.);
pub const SCROLLBAR_THUMB_ACTIVE: Pixels = px(10.);
pub const SCROLLBAR_THUMB_ACTIVE_RADIUS: Pixels = px(5.);

pub const fn text_px(size: InterfaceSize) -> u8 {
    match size {
        InterfaceSize::Compact => 12,
        InterfaceSize::Standard => 13,
        InterfaceSize::Large => 14,
    }
}

pub fn text(cx: &App) -> Pixels {
    px(f32::from(text_px(cx.global::<Interface>().interface_size)))
}

pub fn text_small(cx: &App) -> Pixels {
    text(cx) - SEPARATOR
}

pub fn text_caption(cx: &App) -> Pixels {
    text(cx) - S2
}

pub fn text_title(cx: &App) -> Pixels {
    match cx.global::<Interface>().interface_size {
        InterfaceSize::Compact => px(18.),
        InterfaceSize::Standard => px(20.),
        InterfaceSize::Large => px(22.),
    }
}

pub fn text_mono(cx: &App) -> Pixels {
    text_small(cx)
}

pub fn row(cx: &App) -> Pixels {
    match cx.global::<Interface>().interface_size {
        InterfaceSize::Compact => S24,
        InterfaceSize::Standard => px(28.),
        InterfaceSize::Large => S32,
    }
}

pub fn row_double(cx: &App) -> Pixels {
    row(cx) + S16
}

pub fn control(cx: &App) -> Pixels {
    row(cx)
}

pub fn control_small(cx: &App) -> Pixels {
    control(cx) - S4
}

pub const fn control_mini() -> Pixels {
    px(20.)
}
