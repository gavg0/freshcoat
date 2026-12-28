//! The drawn menu bar. It is as high as the window's own buttons need, which lie in it.

use freshcoat_ui::motion::smoothstep;
use gpui::{
    Div, FontWeight, Hsla, ParentElement, SharedString, Styled, TextRun, Window, black, div, font, linear_color_stop, linear_gradient, px,
    svg, white,
};

use super::{mac_window::SYSTEM, sign::sign};

/// The buttons are 14 high and begin at 28, so this middle is theirs.
pub const HIGH: f32 = 70.0;
/// Where the menus begin, right of the buttons.
const MENUS_AT: f32 = 104.0;
const EDGE: f32 = 26.0;

const WIFI: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 15"><path d="M10 14.4 7.4 11.6a3.7 3.7 0 0 1 5.2 0Z"/><g fill="none" stroke="black" stroke-width="2"><path d="M4.75 8.7a7.5 7.5 0 0 1 10.5 0"/><path d="M1.6 5.4a12 12 0 0 1 16.8 0"/></g></svg>"#;
const BATTERY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 27 13"><rect x=".5" y=".5" width="23" height="12" rx="3.8" fill="none" stroke="black" stroke-opacity=".45"/><rect x="2" y="2" width="16.5" height="9" rx="2.5"/><path d="M25 4.4v4.2c.9-.3 1.5-1.2 1.5-2.1S25.9 4.7 25 4.4Z" fill-opacity=".5"/></svg>"#;

/// Whose menus they are.
pub struct Menus {
    pub app: &'static str,
    pub menus: &'static [&'static str],
}

/// What moves in it.
pub struct Moves {
    pub shown: f32,
    /// How large Freshcoat's sign is just now.
    pub bounce: f32,
    pub date: SharedString,
    pub time: SharedString,
    /// Of the widest time it will say, so that nothing beside it moves.
    pub widest: SharedString,
}

fn type_size(unit: f32) -> f32 {
    (14.5 * unit).clamp(12.5, 17.0)
}

fn width(text: &SharedString, size: f32, window: &Window) -> f32 {
    let font = gpui::Font { weight: FontWeight::MEDIUM, ..font(SYSTEM) };
    let run = TextRun { len: text.len(), font, color: white(), background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_line(text.clone(), px(size), &[run], None).width.into()
}

pub fn menu_bar(menus: &Menus, moves: &Moves, unit: f32, window: &Window) -> Div {
    let (size, ink) = (type_size(unit), white());
    let text = || div().font_weight(FontWeight::MEDIUM).whitespace_nowrap();
    let mark =
        |data: &'static [u8], wide: f32, high: f32| svg().data(data).flex_none().w(px(wide * size)).h(px(high * size)).text_color(ink);
    // No edge below, as on macOS: only as much of a shade as the words need.
    let shade = |from: Hsla| linear_gradient(180.0, linear_color_stop(from, 0.0), linear_color_stop(from.opacity(0.0), 1.0));
    let side = (size * 1.36).round();
    let row = |el: Div| el.absolute().top_0().h(px(HIGH)).flex().items_center().text_color(ink);
    let left = row(div())
        .left(px(MENUS_AT))
        .gap(px(size * 1.4))
        .child(text().font_weight(FontWeight::BOLD).child(menus.app))
        .children(menus.menus.iter().map(|name| text().child(*name)));
    let right = row(div())
        .right(px(EDGE))
        .gap(px(size * 1.05))
        .child(div().size(px(side)).flex().items_center().justify_center().child(sign(side * moves.bounce.max(0.0), ink)))
        .child(mark(BATTERY, 1.72, 0.83))
        .child(mark(WIFI, 1.15, 0.87))
        .child(text().child(moves.date.clone()))
        .child(text().w(px(width(&moves.widest, size, window) + 1.0)).ml(px(-size * 0.35)).child(moves.time.clone()));
    div()
        .absolute()
        .top(px(-26.0 * unit * (1.0 - moves.shown)))
        .left_0()
        .right_0()
        .h(px(HIGH))
        .opacity(smoothstep(0.0, 0.8, moves.shown))
        .font_family(SYSTEM)
        .text_size(px(size))
        .child(div().absolute().top_0().left_0().right_0().h(px(HIGH * 1.35)).bg(shade(black().opacity(0.5))))
        .child(left)
        .child(right)
}
