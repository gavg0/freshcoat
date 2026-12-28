use freshcoat_kit::Date;
use gpui::{Div, FontWeight, Hsla, ParentElement, Styled, black, div, prelude::FluentBuilder, px, rgb};

use crate::desk::{
    mac_time::{Kind, written},
    mac_window::{TOOLBAR, bold, faint, paper, text},
};

/// Folders are blue, papers have the colour of what they are. Behind it how many days ago they changed.
const FILES: [(&str, Option<u32>, i64, &str); 10] = [
    ("House", None, 0, "—"),
    ("Recipes", None, 1, "—"),
    ("Floor plan.pdf", Some(0xE2574C), 0, "2.1 MB"),
    ("Letter to the landlord.pages", Some(0xF0923B), 4, "48 KB"),
    ("Spring budget.numbers", Some(0x3DAE5B), 4, "312 KB"),
    ("Sourdough, third try.txt", Some(0x9A9AA0), 11, "4 KB"),
    ("Talk about tiles.key", Some(0x3C8DF0), 14, "18.4 MB"),
    ("Train tickets.pdf", Some(0xE2574C), 21, "96 KB"),
    ("Garden, before.jpg", Some(0x8B6FD8), 25, "5.2 MB"),
    ("Garden, after.jpg", Some(0x8B6FD8), 25, "5.6 MB"),
];
const ROW: f32 = 27.0;
const HEAD: f32 = 24.0;

pub fn inside(unit: f32, now: Date) -> Div {
    let day = |days: i64| match days {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        days => Date::from_second(now.as_second() - days * 86_400).map_or_else(|_| String::new(), |date| written(Kind::Date, date)),
    };
    let at = |points: f32| px(points * unit);
    let type_size = 12.0 * unit;
    let sign = |color: Option<u32>| match color {
        None => div().w(at(15.0)).h(at(11.5)).rounded(at(2.5)).bg(rgb(0x54AEEB)),
        Some(color) => div().w(at(11.5)).h(at(14.5)).ml(at(1.75)).mr(at(1.75)).rounded(at(2.0)).bg(Hsla::from(rgb(color)).opacity(0.82)),
    };
    let row = |index: usize, (name, color, days, weight): (&'static str, Option<u32>, i64, &'static str)| {
        div()
            .h(at(ROW))
            .mx(at(8.0))
            .px(at(10.0))
            .rounded(at(6.0))
            .flex()
            .items_center()
            .when(index.is_multiple_of(2), |el| el.bg(black().opacity(0.035)))
            .child(div().flex_1().min_w_0().flex().items_center().gap(at(9.0)).child(sign(color)).child(text(type_size).child(name)))
            .child(text(type_size).w(at(92.0)).text_color(faint()).child(day(days)))
            .child(text(type_size).w(at(58.0)).flex().justify_end().text_color(faint()).child(weight))
    };
    let small = || text(type_size * 0.9).font_weight(FontWeight::MEDIUM).text_color(faint());
    let toolbar = div()
        .h(at(TOOLBAR))
        .pl(at(84.0))
        .pr(at(16.0))
        .flex()
        .items_center()
        .gap(at(12.0))
        .child(text(type_size * 1.5).text_color(faint()).child("\u{2039}"))
        .child(text(type_size * 1.5).text_color(faint().opacity(0.25)).child("\u{203a}"))
        .child(bold(type_size * 1.1).child("Documents"));
    let head = div()
        .h(at(HEAD))
        .px(at(18.0))
        .flex()
        .items_center()
        .child(small().flex_1().child("Name"))
        .child(small().w(at(92.0)).child("Changed"))
        .child(small().w(at(58.0)).flex().justify_end().child("Size"));
    div().bg(paper()).child(toolbar).child(head).children(FILES.into_iter().enumerate().map(|(index, one)| row(index, one)))
}
