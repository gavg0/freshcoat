use gpui::{Div, ParentElement, Styled, black, div, prelude::FluentBuilder, px, rgb, svg, white};

use crate::desk::{
    mac_time::{Kind, time_of},
    mac_window::{TOOLBAR, bold, faint, ink, paper, text},
};

const FOLDERS: [(&str, &str); 6] =
    [("All notes", "31"), ("Ideas", "6"), ("Kitchen", "4"), ("Travel", "9"), ("Reading", "7"), ("Work", "5")];
const OPEN: usize = 3;
const DONE: [(&str, bool); 6] = [
    ("Flights, both before noon", true),
    ("A room near Graça, quiet side", true),
    ("Tram 28 before eight", false),
    ("The tile museum, closed on Mondays", false),
    ("A day in Sintra if it’s clear", false),
    ("Two evenings with nothing planned", false),
];
/// The yellow of a folder of notes.
const YELLOW: u32 = 0xE0A200;
const TICK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M1.6 5.4 4 7.8 8.5 2.4" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

pub fn inside(unit: f32) -> Div {
    let at = |points: f32| px(points * unit);
    let type_size = 12.5 * unit;
    let folder = |index: usize, (name, count): (&'static str, &'static str)| {
        div()
            .h(at(27.0))
            .px(at(10.0))
            .rounded(at(7.0))
            .flex()
            .items_center()
            .gap(at(8.0))
            .when(index == OPEN, |el| el.bg(black().opacity(0.075)))
            .child(div().w(at(13.0)).h(at(10.0)).rounded(at(2.5)).border(at(1.4)).border_color(rgb(YELLOW)))
            .child(text(type_size).flex_1().child(name))
            .child(text(type_size * 0.92).text_color(faint()).child(count))
    };
    let sidebar = div()
        .absolute()
        .left(at(7.0))
        .top(at(7.0))
        .bottom(at(7.0))
        .w(at(178.0))
        .rounded(at(12.0))
        .bg(rgb(0xF3F2F1))
        .border_1()
        .border_color(black().opacity(0.06))
        .pt(at(TOOLBAR))
        .px(at(8.0))
        .flex()
        .flex_col()
        .gap(at(1.0))
        .child(bold(type_size * 0.88).pl(at(10.0)).pb(at(4.0)).text_color(faint()).child("Notes"))
        .children(FOLDERS.into_iter().enumerate().map(|(index, one)| folder(index, one)));
    let tick = |(what, is_done): (&'static str, bool)| {
        let circle = div().flex_none().size(at(15.0)).rounded_full().flex().items_center().justify_center();
        let circle = if is_done {
            circle.bg(rgb(YELLOW)).child(svg().data(TICK).size(at(9.0)).text_color(white()))
        } else {
            circle.border(at(1.3)).border_color(black().opacity(0.24))
        };
        let words = text(type_size * 1.06).when(is_done, |el| el.text_color(faint()));
        div().h(at(26.0)).flex().items_center().gap(at(10.0)).child(circle).child(words.child(what))
    };
    let note = div()
        .absolute()
        .left(at(214.0))
        .right(at(26.0))
        .top(at(TOOLBAR + 8.0))
        .child(text(type_size * 0.88).text_color(faint()).pb(at(10.0)).child(format!("Yesterday, {}", time_of(Kind::Time, 21 * 60 + 14))))
        .child(bold(23.0 * unit).pb(at(8.0)).child("Lisbon in May"))
        .child(text(type_size * 1.06).text_color(ink().opacity(0.85)).child("Six days, no car, and most of it on foot."))
        .child(text(type_size * 1.06).text_color(ink().opacity(0.85)).pb(at(14.0)).child("Mira knows somebody with a roof terrace."))
        .children(DONE.map(tick));
    div().bg(paper()).child(note).child(sidebar)
}
