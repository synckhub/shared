//! The colours of the interface, which are those of SynckHub Desktop.
use gpui_kit::{App, Hsla, component::ActiveTheme as _, rgb, white};

use crate::settings::{AccentColor, Interface};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub paper: Hsla,
    pub ribbon: Hsla,
    /// What the page lies on, darker than all else.
    pub surround: Hsla,
    /// All that is around the page: the row of the path, the icons, the panels
    /// and the status bar.
    pub panel: Hsla,
    pub rail_active: Hsla,
    pub ink: Hsla,
    pub document_ink: Hsla,
    pub muted: Hsla,
    pub status_ink: Hsla,
    pub border: Hsla,
    pub hover: Hsla,
    /// Behind what is selected.
    pub selection: Hsla,
    /// Behind text that is selected, a little stronger.
    pub text_selection: Hsla,
    /// The top row, the main buttons and the edges of what is selected.
    pub accent: Hsla,
    /// The accent for words and thin lines.
    pub accent_ink: Hsla,
    /// What leads somewhere, blue with every accent.
    pub link: Hsla,
    pub markup: Hsla,
    pub occurrence: Hsla,
    pub highlight: Hsla,
    /// The row of the tabs, and what is written on it.
    pub title: Hsla,
    pub title_ink: Hsla,
    pub title_hover: Hsla,
    /// The row of the tabs while the window is in the background: Word mutes it then.
    pub title_away: Hsla,
    /// The strip beside a page by which one takes its parts.
    pub gutter: Hsla,
    pub accent_hover: Hsla,
    /// A step from the panels: what lies on them, and their buttons under the
    /// pointer.
    pub panel_step: Hsla,
}

impl Palette {
    pub fn interface(cx: &App) -> Self {
        let dark = cx.theme().is_dark();
        Self::shade(dark, cx).ink(cx.global::<Interface>().interface_text.ink(dark))
    }

    /// The light or the dark one, with the accent chosen in Settings.
    pub fn shade(dark: bool, cx: &App) -> Self {
        let interface = cx.try_global::<Interface>();
        Self::new(
            dark,
            interface.map_or_else(AccentColor::default, |one| one.accent_color),
        )
    }

    /// The interface text colour chosen in Settings.
    /// Stands for no colour where the colour of a fill is shown.
    pub fn no_fill(self) -> Hsla {
        self.muted.opacity(0.35)
    }

    pub fn ink(self, ink: Hsla) -> Self {
        Self { ink, ..self }
    }

    pub fn new(dark: bool, accent: AccentColor) -> Self {
        let color = |light, dark_color| rgb(if dark { dark_color } else { light }).into();
        let tones = Tones::of(accent, dark);
        let [accent, accent_hover, title_away] = tones.fills.map(|tone| rgb(tone).into());
        let accent_ink = rgb(tones.ink).into();
        let [selection, text_selection] = tones.behind.map(|tone| rgb(tone).into());
        let ink = color(0x242424, 0xeeeeee);
        let muted = color(0x616161, 0xb8b8b8);
        Self {
            dark,
            paper: color(0xffffff, 0x1f1f1f),
            ribbon: color(0xffffff, 0x252525),
            surround: color(0xe4e4e4, 0x141414),
            panel: color(0xf5f5f5, 0x282828),
            rail_active: if dark {
                rgb(0x444444).into()
            } else {
                selection
            },
            ink,
            document_ink: color(0x111111, 0xffffff),
            muted,
            status_ink: muted,
            border: color(0xd6d6d6, 0x424242),
            hover: color(0xeeeeee, 0x363636),
            selection,
            text_selection,
            accent,
            accent_ink,
            link: color(0x245aa4, 0x9cccff),
            markup: color(0xb0442e, 0xfa9e84),
            occurrence: color(0xe6e8f7, 0x33394d),
            highlight: color(0xf8d34e, 0xf8d34e),
            title: accent,
            title_ink: white(),
            title_hover: accent_hover,
            title_away,
            gutter: color(0xf5f5f5, 0x292929),
            accent_hover,
            panel_step: color(0xe4e4e4, 0x3c3c3c),
        }
    }

    /// As it is while the window is in the background.
    pub fn inactive(self) -> Self {
        Self {
            title: self.title_away,
            ..self
        }
    }
}

/// All that an accent colour changes.
struct Tones {
    /// Of the top row and the main buttons, under the pointer, and of the row in the background.
    /// White is written on them.
    fills: [u32; 3],
    /// Of words and thin lines.
    ink: u32,
    /// Behind what is selected, and behind selected text.
    behind: [u32; 2],
}

impl Tones {
    fn of(accent: AccentColor, dark: bool) -> Self {
        let (fills, ink, behind) = match (accent, dark) {
            (AccentColor::Green, false) => (
                [0x107c41, 0x288c56, 0x58a37c],
                0x0e6e39,
                [0xcfe6d8, 0xb8e0c8],
            ),
            (AccentColor::Green, true) => (
                [0x1d6640, 0x28794d, 0x2b4537],
                0x7fd0a0,
                [0x27432f, 0x2d5c41],
            ),
            (AccentColor::Blue, false) => (
                [0x195abe, 0x2f6cc8, 0x5286d7],
                0x245aa4,
                [0xc7d7ec, 0xb9d7fc],
            ),
            (AccentColor::Blue, true) => (
                [0x24569c, 0x3066b0, 0x2c3f5c],
                0x9cccff,
                [0x2c3a52, 0x35577b],
            ),
            (AccentColor::Orange, false) => (
                [0xb5532d, 0xc2663f, 0xcb8a6d],
                0xa1461f,
                [0xf2dccf, 0xf5d2bd],
            ),
            (AccentColor::Orange, true) => (
                [0x8c4628, 0xa05535, 0x4f392f],
                0xf0a583,
                [0x49342a, 0x69432f],
            ),
            (AccentColor::Red, false) => (
                [0xad423b, 0xbb574f, 0xc97f78],
                0x9c352e,
                [0xf4dcd8, 0xf5cfc9],
            ),
            (AccentColor::Red, true) => (
                [0x823630, 0x96463f, 0x4c3431],
                0xf0a199,
                [0x48302d, 0x693c37],
            ),
        };
        Self { fills, ink, behind }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandFamily {
    Blue,
    Green,
    Orange,
    Red,
    Neutral,
}

impl CommandFamily {
    pub fn color(self, p: Palette) -> Hsla {
        let (light, dark) = match self {
            Self::Blue => (0x2b579a, 0x6ca0f2),
            Self::Green => (0x107c41, 0x54b054),
            Self::Orange => (0xca5010, 0xf0954a),
            Self::Red => (0xc4314b, 0xf07885),
            Self::Neutral => return p.ink,
        };
        rgb(if p.dark { dark } else { light }).into()
    }
}
