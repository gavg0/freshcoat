//! How one gets on from here, beside the button: the arrows, and two fingers on a trackpad.

use freshcoat_ui::{MONO, fg, ground, motion::smoothstep, over, r};
use gpui::{Div, FontWeight, ParentElement, Styled, div, px};

const KEY: f32 = 30.0;
const FINGER: f32 = 6.0;
/// The fingers go across the trackpad once in so many seconds.
const SWIPES: f32 = 2.4;

/// `since` seconds it is there.
pub fn hint(since: f32) -> Div {
    let keys = ["\u{2190}", "\u{2192}"].map(|key| cap().w(r(KEY)).child(key));
    div().flex().gap(px(6.0)).children(keys).child(trackpad(since.max(0.0) % SWIPES))
}

fn cap() -> Div {
    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h(r(KEY))
        .rounded(r(8.0))
        .bg(over(fg().opacity(0.02), ground().opacity(0.66)))
        .border_1()
        .border_color(fg().opacity(0.16))
        .font_family(MONO)
        .font_weight(FontWeight::MEDIUM)
        .text_size(r(15.0))
        .text_color(fg())
}

/// Two fingers that push the picture to the left, which goes on to the next one.
fn trackpad(clock: f32) -> Div {
    let gone = clock / SWIPES;
    let shown = smoothstep(0.0, 0.12, gone) * (1.0 - smoothstep(0.52, 0.68, gone));
    let left = 23.0 - 17.0 * smoothstep(0.1, 0.62, gone);
    let finger =
        |beside: f32, top: f32| div().absolute().left(r(left + beside)).top(r(top)).size(r(FINGER)).rounded_full().bg(fg().opacity(shown));
    let pad = div().relative().flex_none().w(r(34.0)).h(r(22.0)).rounded(r(5.0)).border_1().border_color(fg().opacity(0.5));
    let pad = pad.child(finger(0.0, 4.0)).child(finger(2.0, 11.0));
    cap().pl(r(5.0)).pr(r(10.0)).gap(r(8.0)).text_size(r(13.0)).child(pad).child("swipe")
}
