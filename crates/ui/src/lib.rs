//! What Freshcoat's pages are made of: colours and sizes, poster type, motion, controls, icons, and a window to try them in.
//!
//! `init` comes first, once, before a window opens. The root of a page sets `theme::SANS`, `text::BODY` and `theme::fg()`.

pub mod controls;
pub mod fade;
pub mod icons;
pub mod lab;
pub mod lights;
pub mod motion;
pub mod poster;
pub mod sound;
#[cfg(test)]
mod tests;
pub mod theme;

use std::borrow::Cow;

pub use controls::*;
use gpui::{App, Div, Styled, div, px};
pub use icons::{Icon, icon};
pub use lights::is_full_screen;
pub use motion::{FADE, Follow, HOVER, Many, Motion, PRESS, Presence, SNAPPY, SOFT, SPRING};
pub use poster::{Poster, poster, poster_width};
pub use theme::{MONO, SANS, fg, ground, hot, info, leading, line, look, mix, mono, muted, safe, sans, space, text, warn};

/// The fonts, bezel in our colours, and the keys of the controls.
pub fn init(cx: &mut App) {
    let mut fonts = poster::fonts();
    fonts.extend([
        Cow::Borrowed(&include_bytes!("../assets/fonts/IBMPlexSans-Variable.ttf")[..]),
        Cow::Borrowed(&include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf")[..]),
        Cow::Borrowed(&include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf")[..]),
    ]);
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("Freshcoat's fonts are missing: {error:#}");
    }
    poster::install(cx.text_system().clone());
    theme::dress(cx);
    if let Err(error) = bezel::ui::init(bezel::theme::appearance::AppearanceMode::Dark, cx) {
        eprintln!("bezel started without its fonts: {error:#}");
    }
    controls::bind(cx);
}

/// The root of a page: fills the window and sets the type and colour everything in it inherits.
pub fn page() -> Div {
    div().size_full().relative().font_family(SANS).text_size(px(text::BODY)).line_height(px(leading(text::BODY))).text_color(fg())
}
