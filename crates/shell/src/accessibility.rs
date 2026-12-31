//! Connect semantic actions to the app's existing commands.
use gpui_kit::{App, Context, Window, accesskit::ActionData};

pub fn listen<W: 'static>(
    cx: &Context<W>,
    handler: impl Fn(&mut W, &mut Window, &mut Context<W>) + 'static,
) -> impl Fn(Option<&ActionData>, &mut Window, &mut App) + 'static {
    let view = cx.weak_entity();
    move |_, window, cx| {
        let _ = view.update(cx, |view, cx| handler(view, window, cx));
    }
}

#[cfg(debug_assertions)]
pub mod fixture;
