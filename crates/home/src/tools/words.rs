//! What is written on the tools: quietly on a strip, large on the one that is open.

use freshcoat_ui::{
    motion::lerp,
    poster,
    poster::{HEIGHT, WIDE, poster_width},
    sans, tipped,
};
use freshcoat_wall::parts::dot;
use gpui::{Div, FontWeight, InteractiveElement, ParentElement, SharedString, Styled, div, prelude::FluentBuilder, px};

use super::library::Facts;
use crate::{
    Tool,
    layout::{Foot, Stage},
};

/// Under the small names and over the large ones.
const LINE: f32 = 17.0;
const SMALL_LINE: f32 = 13.5;
const STRIP_NAME: f32 = 45.0;

/// As wide as on the open tool, and all three as large as the longest one can be.
fn strip_name(room: f32) -> f32 {
    let longest = Tool::ALL.into_iter().map(|tool| poster_width(tool.title(), 1.0, WIDE)).fold(0.1, f32::max);
    (room / longest).min(STRIP_NAME)
}

/// On a strip: its name and one line.
pub fn strip(tool: Tool, width: f32, facts: &Facts, waits: Option<&str>) -> Div {
    let (left, right) = (28.0_f32.min(width * 0.1), 24.0_f32.min(width * 0.09));
    let room = width - left - right;
    let is_narrow = room < 190.0;
    let line = match tool {
        Tool::Studio => waits.map_or("Make your own".into(), |name| format!("{name} is waiting").into()),
        Tool::Shuffle => if is_narrow { "New, without end" } else { "New ones, without end" }.into(),
        Tool::Library => facts.strip(is_narrow),
    };
    let size = lerp(SMALL_LINE, LINE, ((width - 170.0) / 90.0).clamp(0.0, 1.0));
    let has_dot = tool == Tool::Library && facts.on.is_set;
    div()
        .absolute()
        .left(px(left))
        .bottom(px(32.0))
        .w(px(room))
        .flex()
        .flex_col()
        .gap(px(13.0))
        .child(poster(tool.title(), strip_name(room), WIDE))
        .child(
            sans(size)
                .font_weight(FontWeight::MEDIUM)
                .flex()
                .items_center()
                .gap(px(9.0))
                .opacity(0.92)
                .children(has_dot.then(|| dot(9.0)))
                .child(div().min_w_0().truncate().child(line)),
        )
}

/// The large name, and what stands over it in all the `width` there is. `drop` is how much of "Drop it here" there is instead, from 0 to 1.
pub fn open(tool: Tool, foot: &Foot, width: f32, over: Option<Div>, drop: f32) -> Div {
    let name = |text: &'static str, room: f32| poster(text, foot.name, WIDE).fit(room);
    let high = foot.name * HEIGHT;
    div()
        .absolute()
        .left(px(Stage::LEFT))
        .bottom(px(foot.name_bottom))
        .w(px(width))
        .flex()
        .flex_col()
        .gap(px(if foot.is_above { 15.0 } else { 22.0 }))
        .children(over.map(|over| over.opacity(1.0 - drop)))
        .child(
            div()
                .relative()
                .w(px(width))
                .h(px(high))
                .child(div().absolute().inset_0().opacity(1.0 - drop).child(name(tool.title(), foot.room)))
                .when(drop > 0.0, |el| el.child(div().absolute().inset_0().opacity(drop).child(name("Drop it here", width)))),
        )
}

fn line() -> Div {
    sans(LINE).font_weight(FontWeight::MEDIUM).flex().items_center().gap(px(9.0)).whitespace_nowrap()
}

/// One calm line over the name.
pub fn said(text: impl Into<SharedString>) -> Div {
    line().child(div().min_w_0().truncate().child(text.into()))
}

/// What is on, and until when.
pub fn on_now(facts: &Facts) -> Div {
    if !facts.on.is_set {
        return said(facts.nothing());
    }
    let whole: SharedString = facts.line();
    line().child(dot(10.0)).child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(facts.title.clone())).child(
        match &facts.problem {
            Some(_) => div().min_w_0().child(tipped(div().id("problem").truncate().opacity(0.92).child(whole.clone()), whole)),
            None => div().flex_none().opacity(0.92).child(whole),
        },
    )
}
