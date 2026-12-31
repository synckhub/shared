//! Small widgets every app builds its chrome from.
use std::{
    borrow::Cow,
    cell::Cell,
    collections::HashMap,
    env,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, LazyLock, Mutex},
};

use fluent_bundle::FluentArgs;
use gpui_kit::{
    base::{TestTextExt, TooltipPositioner},
    component::{
        Icon, Sizable,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        input::{Input, InputState},
        menu::{PopupMenu, PopupMenuItem},
        tooltip::Tooltip,
    },
    prelude::*,
    *,
};

use crate::{
    icons,
    l10n::{tr, tr_args},
    metrics,
    palette::{CommandFamily, Palette},
};

pub fn icon(name: &'static str, size: Pixels, ink: Hsla) -> Icon {
    Icon::empty()
        .path(name)
        .size(size)
        .flex_shrink_0()
        .text_color(ink)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommandIcon {
    pub glyph: &'static str,
    pub ink: Hsla,
}

impl CommandIcon {
    pub fn new(glyph: &'static str, family: CommandFamily, p: Palette) -> Self {
        Self {
            glyph,
            ink: family.color(p),
        }
    }

    pub fn render(self, size: Pixels) -> Icon {
        icon(self.glyph, size, self.ink)
    }

    /// Grey, as the label beside it, when the command cannot run.
    pub fn disabled(mut self, disabled: bool, p: Palette) -> Self {
        if disabled {
            self.ink = p.muted.opacity(0.5);
        }
        self
    }

    pub fn menu(self) -> Icon {
        menu_icon_slot(self.render(metrics::ICON))
    }

    pub fn in_ribbon(self, p: Palette) -> RibbonIcon {
        RibbonIcon {
            sign: self,
            swatch: None,
            is_disabled: false,
            p,
        }
    }
}

/// An icon as the ribbon and its menus show it, with the colours of its command,
/// which stay the same whatever the accent of the app is.
#[derive(Clone, Copy)]
pub struct RibbonIcon {
    sign: CommandIcon,
    swatch: Option<Hsla>,
    is_disabled: bool,
    p: Palette,
}

/// The colours in the icons of the ribbon, and what they are on a dark ground.
const ON_DARK: [(&str, &str); 4] = [
    ("#2B7CD3", "#6CA0F2"),
    ("#E58A12", "#FFB84F"),
    ("#107C41", "#54B054"),
    ("#C4314B", "#F07885"),
];

impl RibbonIcon {
    /// The colour that the command gives, in the icons that show one.
    pub fn swatch(mut self, color: Hsla) -> Self {
        self.swatch = Some(color);
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    pub fn render(self, cx: &App) -> AnyElement {
        let (p, side) = (self.p, metrics::RIBBON_ICON);
        let Some((name, svg)) = icons::ribbon(self.sign.glyph) else {
            let sign = self.sign.disabled(self.is_disabled, p);
            return sign.render(side).into_any_element();
        };
        let paint = Paint {
            ink: if self.is_disabled { p.muted } else { p.ink }.into(),
            swatch: self.swatch.map(Into::into),
            is_dark: p.dark,
        };
        let svg = || Cow::Owned(paint.on(self.sign.glyph, svg).into_bytes());
        drawn(name, Some(paint), svg, side, cx)
            .when(self.is_disabled, |icon| icon.grayscale(true).opacity(0.5))
            .into_any_element()
    }

    /// The row of the command in a menu of the ribbon.
    pub fn item(self, label: SharedString) -> PopupMenuItem {
        pictured(label, move |cx| self.render(cx)).disabled(self.is_disabled)
    }
}

/// What an icon of the ribbon is drawn with.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Paint {
    ink: Rgba8,
    swatch: Option<Rgba8>,
    is_dark: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Rgba8(u32);

impl From<Hsla> for Rgba8 {
    fn from(color: Hsla) -> Self {
        Self(Rgba::from(color).into())
    }
}

impl std::fmt::Display for Rgba8 {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "#{:08x}", self.0)
    }
}

impl Paint {
    fn on(self, glyph: &str, svg: &str) -> String {
        let mut svg = svg.replace("currentColor", &self.ink.to_string());
        // What is put in has small letters, so it is never taken for a colour of the icon.
        if let (Some(color), Some(sample)) = (self.swatch, swatch(glyph)) {
            svg = svg.replace(sample, &color.to_string());
        }
        if self.is_dark {
            for (light, dark) in ON_DARK {
                svg = svg.replace(light, dark);
            }
        }
        svg
    }
}

/// The colour in an icon that stands for the one that the command gives.
fn swatch(glyph: &str) -> Option<&'static str> {
    match glyph {
        icons::regular::TEXT_COLOR => Some("#2B7CD3"),
        icons::regular::PAINT_BUCKET => Some("#FFD51C"),
        _ => None,
    }
}

/// The pictures that were drawn, by name, size and paint.
type Pictures = Mutex<HashMap<(&'static str, u32, Option<Paint>), Arc<RenderImage>>>;

/// An icon that is larger than it was drawn. A colour one would be blurred by
/// the screen, so it is drawn at its size.
pub fn picture(sign: CommandIcon, side: Pixels, cx: &App) -> AnyElement {
    if !icons::is_color_icon(sign.glyph) {
        return sign.render(side).into_any_element();
    }
    let svg = || icons::load(sign.glyph).expect("a colour icon");
    drawn(sign.glyph, None, svg, side, cx).into_any_element()
}

pub fn image(name: &'static str, svg: &[u8], side: Pixels, cx: &App) -> Img {
    drawn(name, None, || svg.to_vec().into(), side, cx)
}

fn drawn(
    name: &'static str,
    paint: Option<Paint>,
    svg: impl FnOnce() -> Cow<'static, [u8]>,
    side: Pixels,
    cx: &App,
) -> Img {
    static PICTURES: LazyLock<Pictures> = LazyLock::new(Pictures::default);
    // Its own size on a retina screen. One that is made smaller there gets dark traces on its edge.
    let pixels = (f32::from(side) * 2.) as u32;
    let picture = PICTURES
        .lock()
        .unwrap()
        .entry((name, pixels, paint))
        .or_insert_with(|| {
            let renderer = cx.svg_renderer();
            let svg = renderer.parse_svg(&svg()).expect("parse an icon");
            let side = DevicePixels(pixels as i32);
            renderer
                .render_parsed(&svg, SvgSize::ExactSize(size(side, side)))
                .expect("draw an icon")
        })
        .clone();
    img(picture).size(side).flex_shrink_0()
}

pub fn menu_icon_slot(icon: Icon) -> Icon {
    // PopupMenu sets icon size to XSmall. Keep its menu semantics and reserve
    // the 16-pixel icon column even for rows without a glyph.
    icon.min_w(metrics::ICON).min_h(metrics::ICON)
}

/// A long menu can be as high as the window before one has to scroll in it.
pub fn tall_menu(menu: PopupMenu, window: &Window) -> PopupMenu {
    menu.max_h(window.viewport_size().height - metrics::S32)
}

/// A menu item with a colour icon, which stands where the other items have
/// theirs.
pub fn picture_item(glyph: &'static str, label: SharedString) -> PopupMenuItem {
    pictured(label, move |_| {
        crate::explorer::tree_icon(glyph, Hsla::default())
    })
}

fn pictured(label: SharedString, picture: impl Fn(&App) -> AnyElement + 'static) -> PopupMenuItem {
    let name = label.clone();
    PopupMenuItem::element(move |window, cx| {
        let gap = window.rem_size() * 0.25;
        div()
            .relative()
            .flex_1()
            .text_size(metrics::text(cx))
            .child(
                div()
                    .absolute()
                    .left(-metrics::ICON - gap)
                    .top(Pixels::ZERO)
                    .bottom(Pixels::ZERO)
                    .flex()
                    .items_center()
                    .child(picture(cx)),
            )
            .child(label.clone())
    })
    .icon(menu_icon_slot(Icon::empty()))
    .accessibility_label(name)
}

/// The ground of a menu item that holds many things to choose from. The menu lights an item as a
/// whole, and here only the one under the pointer should be.
pub fn menu_grid(cx: &App) -> Div {
    div()
        .mx(rems(-0.5))
        .px(rems(0.5))
        .py(metrics::S4)
        .bg(gpui_kit::component::ActiveTheme::theme(cx).popover)
}

/// A menu item with a dot of its colour.
pub fn color_item(label: SharedString, color: Hsla, cx: &App) -> PopupMenuItem {
    let text = metrics::text(cx);
    let name = label.clone();
    PopupMenuItem::element(move |_, _| {
        div()
            .flex()
            .flex_1()
            .items_center()
            .gap(metrics::S8)
            .text_size(text)
            .child(
                div()
                    .size(metrics::SMALL_ICON)
                    .rounded(metrics::RADIUS_FULL)
                    .bg(color),
            )
            .child(label.clone())
    })
    .accessibility_label(name)
}

pub fn button(id: impl Into<ElementId>, p: Palette, cx: &App) -> Button {
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(p.ink)
                .hover(p.hover)
                .active(p.selection),
        )
        .h(metrics::control(cx))
        .px(metrics::CONTROL_PAD)
        .rounded(metrics::RADIUS)
        .tab_stop(true)
}

/// A small button in a row that is lit itself while one points at it.
pub fn row_button(id: impl Into<ElementId>, p: Palette, cx: &App) -> Button {
    button(id, p, cx).custom(
        ButtonCustomVariant::new(cx)
            .foreground(p.ink)
            .hover(p.border)
            .active(p.border),
    )
}

pub fn primary_button(id: impl Into<ElementId>, p: Palette, cx: &App) -> Button {
    button(id, p, cx).primary()
}

/// Whether a panel outlines itself. Only someone using the keyboard needs to
/// see where it went; a click already shows that.
pub fn shows_focus(focus: &FocusHandle, window: &Window) -> bool {
    focus.is_focused(window) && window.last_input_was_keyboard()
}

pub fn focus_outline(p: Palette) -> Div {
    div()
        .absolute()
        .inset(Pixels::ZERO)
        .border(metrics::SEPARATOR)
        .border_color(p.accent_ink)
}

pub fn input(state: &Entity<InputState>, cx: &App) -> Input {
    // Input::h sets the height of multiline fields. Set the frame style for
    // this single-line input.
    Styled::h(Input::new(state).small(), metrics::control(cx))
        .px(metrics::CONTROL_PAD)
        .py(Pixels::ZERO)
        .gap(metrics::ICON_GAP)
        .rounded(metrics::RADIUS)
        .text_size(metrics::text(cx))
        .line_height(metrics::text(cx) + metrics::S4)
}

pub fn tooltip(text: impl Into<SharedString>, cx: &App) -> Tooltip {
    tooltip_look(Tooltip::new(text.into()), cx)
}

fn tooltip_look(tooltip: Tooltip, cx: &App) -> Tooltip {
    tooltip
        .m(metrics::S12)
        .px(metrics::CONTROL_PAD)
        .py(metrics::S2)
        .gap(metrics::S12)
        .rounded(metrics::RADIUS_POPOVER)
        .text_size(metrics::text_small(cx))
}

/// A path as one reads it, from the home folder where it is there.
pub fn short_path(path: &Path) -> String {
    let home = env::home_dir();
    let inside = home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned));
    let shown = inside.map(|inside| match inside.as_os_str().is_empty() {
        true => PathBuf::from("~"),
        false => Path::new("~").join(inside),
    });
    shown
        .as_deref()
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

/// A path on one line. One that is too long is shortened in the middle, so that its last part
/// stays: `~/Library/Application Sup…/Deals`. Only a last part longer than `most` is itself.
pub fn path_label(path: &str, most: Length) -> Div {
    let (head, tail) = split_last(path);
    div()
        .flex()
        .min_w(Pixels::ZERO)
        .overflow_hidden()
        .whitespace_nowrap()
        .children(head.map(|head| {
            div()
                .min_w(Pixels::ZERO)
                .overflow_hidden()
                .text_ellipsis()
                .child(head.to_owned())
        }))
        .child(
            div()
                .flex_none()
                .max_w(most)
                .overflow_hidden()
                .text_ellipsis_middle()
                .child(tail.to_owned()),
        )
}

/// A path before the last part, and that part with its separator.
fn split_last(path: &str) -> (Option<&str>, &str) {
    let end = path.trim_end_matches(std::path::is_separator);
    match end.rfind(std::path::is_separator) {
        Some(at) if at > 0 => (Some(&end[..at]), &end[at..]),
        _ => (None, path),
    }
}

/// Shows where a file is while the pointer is on its element, centred on it.
pub fn path_hint<E: StatefulInteractiveElement + ParentElement + Styled>(
    element: E,
    path: &Path,
) -> E {
    let place = Rc::new(Cell::new(Bounds::default()));
    let (path, placed) = (path.to_owned(), place.clone());
    let observer = canvas(move |bounds, _, _| placed.set(bounds), |_, _, _, _| {});
    element
        .relative()
        .child(observer.absolute().inset(Pixels::ZERO))
        .tooltip(move |window, cx| {
            let hint = path_tooltip(&path, cx).build(window, cx);
            let place = place.get();
            cx.new(|_| Centred { hint, place }).into()
        })
}

/// A tooltip beside an element, as those of buttons, and not beside the pointer.
struct Centred {
    hint: AnyView,
    place: Bounds<Pixels>,
}

impl Render for Centred {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        TooltipPositioner::new(self.place).child(self.hint.clone())
    }
}

/// Where a file is, never wider than the window has room for.
fn path_tooltip(path: &Path, cx: &App) -> Tooltip {
    let path = short_path(path);
    Tooltip::element(move |window, _| {
        let room = window.viewport_size().width - metrics::S32 * 2.;
        path_label(&path, (room * 0.8).into()).max_w(room)
    })
    .map(|hint| tooltip_look(hint, cx))
}

pub trait ButtonLabel {
    fn label_text(self, label: impl Into<SharedString>, cx: &App) -> Self;
}

impl ButtonLabel for Button {
    fn label_text(self, label: impl Into<SharedString>, cx: &App) -> Self {
        let label = label.into();
        // Button applies its own text size to the label layer. Style the child
        // explicitly and provide the same accessible name as Button::label.
        self.accessibility_label(label.clone()).child(
            div()
                .min_w(Pixels::ZERO)
                .truncate()
                .text_size(metrics::text_small(cx))
                .child(label.clone().test_text(label)),
        )
    }
}
/// A notice above the document: a card as wide as the ribbon's, clear of the
/// panels beside it.
pub fn banner(p: Palette) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .flex_shrink_0()
        .gap(metrics::S8)
        .mx(metrics::S8)
        .mb(metrics::S8)
        .px(metrics::S12)
        .py(metrics::S6)
        .rounded(metrics::RADIUS_CARD)
        .bg(p.ribbon)
        .shadow_sm()
}

/// The first `length` characters of some text, on one line.
pub fn excerpt(source: &str, length: usize) -> String {
    let source = source.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = source.char_indices();
    if let Some((end, _)) = chars.nth(length) {
        let mut args = FluentArgs::new();
        args.set("excerpt", &source[..end]);
        return tr_args("review-truncated", &args).to_string();
    }
    if source.is_empty() {
        tr("review-whitespace").to_string()
    } else {
        source
    }
}

pub trait MenuTrigger {
    fn menu_trigger(self) -> Self;
}

impl MenuTrigger for Button {
    fn menu_trigger(self) -> Self {
        // The popover opens on the wrapper's mouse-down. A click handler exposes
        // Press on its trigger so GPUI sends the same in-process pointer event
        // when an accessibility client activates the button.
        self.on_click(|event, window, cx| {
            if matches!(event, gpui_kit::ClickEvent::Keyboard(_)) {
                window.dispatch_action(
                    Box::new(gpui_kit::base::actions::Confirm { secondary: false }),
                    cx,
                );
            }
        })
    }
}

#[cfg(test)]
mod path_tests {
    use super::split_last;

    #[test]
    fn a_path_keeps_its_last_part_whole() {
        assert_eq!(
            split_last("~/Deals/2026/Acme"),
            (Some("~/Deals/2026"), "/Acme")
        );
        assert_eq!(split_last("~/Deals/"), (Some("~"), "/Deals"));
        assert_eq!(split_last("/Volumes"), (None, "/Volumes"));
        assert_eq!(split_last("~"), (None, "~"));
    }
}
