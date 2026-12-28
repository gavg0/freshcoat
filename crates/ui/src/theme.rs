//! Every colour and size the views use. Views hold no hex codes and no sizes of their own.

use bezel::theme::{AppExt, Theme};
use gpui::{App, Div, Hsla, Styled, div, px, rgb};

pub fn ground() -> Hsla {
    rgb(0x121011).into()
}
pub fn panel() -> Hsla {
    rgb(0x1A1718).into()
}
pub fn line() -> Hsla {
    rgb(0x35302D).into()
}
pub fn fg() -> Hsla {
    rgb(0xECE6DC).into()
}
pub fn muted() -> Hsla {
    rgb(0xA39A90).into()
}
/// The one accent: focus, what is on right now, deleting.
pub fn hot() -> Hsla {
    rgb(0xE0552F).into()
}
pub fn safe() -> Hsla {
    rgb(0xB9D48A).into()
}
pub fn warn() -> Hsla {
    rgb(0xFFD23F).into()
}
pub fn info() -> Hsla {
    rgb(0x9DB8FF).into()
}

/// The colours to look for a picture by, from red round to pink, and white with the greys.
pub fn hues() -> [Hsla; 8] {
    [0xD9402A, 0xF09A3A, 0xF0D060, 0x2FA57A, 0x2F5BFF, 0x7D4FE0, 0xF0709A, 0xE9E1D5].map(|hue| rgb(hue).into())
}

pub mod space {
    pub const XXS: f32 = 4.0;
    pub const XS: f32 = 8.0;
    pub const S: f32 = 12.0;
    pub const M: f32 = 16.0;
    pub const L: f32 = 20.0;
    pub const XL: f32 = 28.0;
    pub const XXL: f32 = 40.0;
    pub const PAGE: f32 = 48.0;
}

pub mod text {
    pub const META: f32 = 12.0;
    pub const LABEL: f32 = 13.0;
    pub const BODY: f32 = 14.0;
    pub const STAT: f32 = 34.0;
    pub const UNIT: f32 = 24.0;
    pub const HEADING: f32 = 44.0;
    pub const TITLE: f32 = 64.0;
}

/// Sizes of the controls that lie on a picture.
pub mod look {
    /// So far down the window can be moved by its top.
    pub const BAR: f32 = 58.0;
    pub const BUTTON: f32 = 38.0;
    pub const SMALL_BUTTON: f32 = 32.0;
    /// What stands on a large picture.
    pub const TALL_BUTTON: f32 = 46.0;
    pub const TALL_RADIUS: f32 = 14.0;
    pub const RADIUS: f32 = 12.0;
    pub const PANEL_RADIUS: f32 = 20.0;
    pub const TILE_RADIUS: f32 = 12.0;
    pub const STRIP_RADIUS: f32 = 10.0;
    pub const STRIP_GAP: f32 = 6.0;
    pub const GAP: f32 = 14.0;
}

pub const SANS: &str = "IBM Plex Sans";
pub const MONO: &str = "IBM Plex Mono";

/// Plex Sans at `size`, on a `div` to go on from. The colour is the parent's, which is `fg` at the root of a page.
pub fn sans(size: f32) -> Div {
    div().font_family(SANS).text_size(px(size)).line_height(px(leading(size)))
}

/// Plex Mono at `size`.
pub fn mono(size: f32) -> Div {
    div().font_family(MONO).text_size(px(size)).line_height(px(leading(size)))
}

/// The line height CoreText gives Plex: 1.3 em, on whole points.
pub fn leading(size: f32) -> f32 {
    (size * 1.3).round()
}

/// `from` at 0, `to` at 1.
pub fn mix(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let (a, b, t) = (from.to_rgb(), to.to_rgb(), t.clamp(0.0, 1.0));
    let at = |a: f32, b: f32| a + (b - a) * t;
    gpui::Rgba { r: at(a.r, b.r), g: at(a.g, b.g), b: at(a.b, b.b), a: at(a.a, b.a) }.into()
}

/// bezel's own colours show in text fields only: caret, selection and placeholder. Before `bezel::ui::init`.
pub(crate) fn dress(cx: &mut App) {
    cx.set_palette(|_| {
        let mut theme = Theme::dark();
        theme.caret = hot();
        theme.selection = fg().opacity(0.24);
        theme.text = fg();
        theme.text_faint = fg().opacity(0.42);
        theme
    });
}
