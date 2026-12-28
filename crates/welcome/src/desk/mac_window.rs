//! A window of some app of the Mac, in miniature.

use gpui::{Bounds, BoxShadow, Div, FontWeight, Hsla, ParentElement, Pixels, Styled, black, div, point, px, rgb};

use freshcoat_ui::motion::smoothstep;

/// The font of macOS.
pub const SYSTEM: &str = ".SystemUIFont";
/// Of the bar at the top.
pub const TOOLBAR: f32 = 42.0;

/// A white that stays quiet on a dark picture.
pub fn paper() -> Hsla {
    rgb(0xFAF9F8).into()
}

pub fn ink() -> Hsla {
    rgb(0x1D1D1F).into()
}

/// Second and third in rank.
pub fn faint() -> Hsla {
    ink().opacity(0.52)
}

pub fn text(size: f32) -> Div {
    div().font_family(SYSTEM).text_size(px(size)).line_height(px((size * 1.32).round())).whitespace_nowrap().text_color(ink())
}

pub fn bold(size: f32) -> Div {
    text(size).font_weight(FontWeight::SEMIBOLD)
}

/// `shown` 0..1: it comes from a little below. What is put in lies under its three buttons.
pub fn mac_window(room: Bounds<Pixels>, unit: f32, shown: f32, inside: Div) -> Div {
    let radius = px(17.0 * unit);
    let shadow = |y: f32, blur: f32, alpha: f32| BoxShadow {
        offset: point(px(0.0), px(y * unit)),
        blur_radius: px(blur * unit),
        spread_radius: px(0.0),
        color: black().opacity(alpha),
        inset: false,
    };
    let light = |index: usize, color: u32| {
        let side = px(10.5 * unit);
        let at = px((16.0 + 17.5 * index as f32) * unit);
        div()
            .absolute()
            .left(at)
            .top(px(15.5 * unit))
            .size(side)
            .rounded_full()
            .bg(rgb(color))
            .border_1()
            .border_color(black().opacity(0.1))
    };
    div()
        .absolute()
        .left(room.left())
        .top(room.top() + px(74.0 * unit * (1.0 - shown)))
        .w(room.size.width)
        .h(room.size.height)
        .opacity(smoothstep(0.0, 0.7, shown))
        .rounded(radius)
        .shadow(vec![shadow(20.0, 30.0, 0.34), shadow(3.0, 6.0, 0.16)])
        .bg(paper())
        .child(inside.absolute().inset_0().rounded(radius).overflow_hidden())
        .child(light(0, 0xFF5F57))
        .child(light(1, 0xFEBC2E))
        .child(light(2, 0x28C840))
        .child(div().absolute().inset_0().rounded(radius).border_1().border_color(black().opacity(0.14)))
}
