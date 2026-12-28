//! Over and under the day of Sun: the sun's arc with the sun at the real time, the pointer, and the hours.

use freshcoat_ui::{fg, ground, hot, mono, muted, shadow, text};
use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, PathBuilder, Styled, Window, canvas, div, point, prelude::FluentBuilder, px,
};

use crate::{
    day::{self, DAY},
    frame::{Frame, LABELS, OVER_LABELS},
    page::{Scene, StagePage},
    sun::x_of,
};

/// The horizon is this far over the lights, and the sun at noon that much higher.
const HORIZON: f32 = 21.0;
const RISE: f32 = 25.0;
const KNOB: f32 = 14.0;

impl StagePage {
    /// The sun's way over the horizon, with the sun where it is now.
    pub(crate) fn arc(&mut self, scene: &Scene, now: f32, window: &Window) -> AnyElement {
        let (frame, sun) = (scene.frame, scene.day.sun());
        let base = frame.floor() - frame.track() - HORIZON;
        let much = if scene.is_empty() { 0.5 } else { 1.0 };
        let [rise, set] = sun.map(|minute| x_of(minute.clamp(0.0, DAY), &frame));
        let lines = canvas(
            |_, _, _| (),
            move |room, (), window, _| {
                let at = |x: f32, y: f32| room.origin + point(px(x), px(y));
                let mut horizon = PathBuilder::stroke(px(1.0));
                horizon.move_to(at(frame.left(), base));
                horizon.line_to(at(frame.left() + frame.room(), base));
                if let Ok(path) = horizon.build() {
                    window.paint_path(path, fg().opacity(0.13 * much));
                }
                let part = |from: f32, to: f32| {
                    let mut line = PathBuilder::stroke(px(1.5));
                    for step in 0..=48 {
                        let minute = from + (to - from) * step as f32 / 48.0;
                        let high = day::height(minute.clamp(sun[0], sun[1]), sun).unwrap_or(0.0);
                        let to = at(x_of(minute, &frame), base - RISE * high);
                        if step == 0 { line.move_to(to) } else { line.line_to(to) }
                    }
                    line.build().ok()
                };
                let middle = now.clamp(sun[0], sun[1]);
                for (from, to, much_of) in [(sun[0], middle, 0.72), (middle, sun[1], 0.34)] {
                    if let Some(path) = (to - from > 1.0).then(|| part(from, to)).flatten() {
                        window.paint_path(path, fg().opacity(much_of * much));
                    }
                }
            },
        )
        .absolute()
        .inset_0();
        let high = day::height(now, sun);
        self.track.up.to(f32::from(high.is_some()));
        let up = self.track.up.now(window);
        let (x, y) = (x_of(now, &frame), base - RISE * high.unwrap_or(0.0));
        let dot = |size: f32| div().absolute().left(px(x - size / 2.0)).top(px(y - size / 2.0)).size(px(size)).rounded(px(size / 2.0));
        let glow = |blur: f32, much: f32| gpui::BoxShadow {
            color: hot().opacity(much),
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(blur),
            spread_radius: px(1.0),
            inset: false,
        };
        let time = |minute: f32| mono(11.0).whitespace_nowrap().text_color(muted().opacity(much)).child(day::text(minute));
        let foot = base - 19.0;
        div()
            .absolute()
            .inset_0()
            .child(lines)
            .child(div().absolute().left(px(rise - 60.0)).w(px(50.0)).top(px(foot)).flex().justify_end().child(time(sun[0])))
            .child(div().absolute().left(px(set + 10.0)).top(px(foot)).child(time(sun[1])))
            .child(dot(10.0).bg(ground()).border_1().border_color(fg().opacity(0.7 * much)).opacity(1.0 - up))
            .when(up > 0.0, |el| el.child(dot(10.0).bg(hot()).shadow(vec![glow(12.0, 0.75), glow(4.0, 0.5)]).opacity(up * much)))
            .into_any_element()
    }

    /// 00:00 to 24:00, and brighter the time the pointer stands at.
    pub(crate) fn hours(&self, minute: f32, now: f32, frame: &Frame) -> AnyElement {
        const HALF: f32 = 22.0;
        let top = frame.floor() + OVER_LABELS;
        let label = |x: f32| {
            let from = (x - HALF).clamp(frame.left(), frame.left() + frame.room() - 2.0 * HALF);
            let el = mono(text::META).absolute().left(px(from)).w(px(2.0 * HALF)).top(px(top)).h(px(LABELS)).line_height(px(LABELS)).flex();
            if from == frame.left() {
                el.justify_start()
            } else if from < x - HALF {
                el.justify_end()
            } else {
                el.justify_center()
            }
        };
        let x = x_of(minute, frame);
        let is_now = self.track.pointer.is_none() || (minute - now).abs() < 0.5;
        let words = if is_now { "now".to_owned() } else { day::text(minute) };
        let hours = [0.0, 360.0, 720.0, 1080.0, DAY].map(|hour| {
            let at = x_of(hour, frame);
            // They make room for the time under the pointer.
            let much = ((at.clamp(frame.left() + HALF, frame.left() + frame.room() - HALF) - x).abs() - 34.0) / 16.0;
            let text = if hour == DAY { "24:00".to_owned() } else { day::text(hour) };
            label(at).text_color(muted()).opacity(much.clamp(0.0, 1.0)).child(text)
        });
        div()
            .absolute()
            .inset_0()
            .children(hours)
            .child(label(x).text_color(fg()).font_weight(FontWeight::MEDIUM).whitespace_nowrap().child(words))
            .into_any_element()
    }
}

pub(crate) fn pointer(minute: f32, frame: &Frame) -> AnyElement {
    let (x, top) = (x_of(minute, frame), frame.floor() - frame.track());
    div()
        .absolute()
        .inset_0()
        .child(
            div()
                .absolute()
                .left(px(x - 1.0))
                .top(px(top - 6.0))
                .w(px(2.0))
                .h(px(frame.track() + 10.0))
                .rounded(px(1.0))
                .bg(fg())
                .shadow(shadow(5.0, 0.0, 0.6)),
        )
        .child(
            div()
                .absolute()
                .left(px(x - KNOB / 2.0))
                .top(px(top - 2.0 - KNOB))
                .size(px(KNOB))
                .rounded(px(KNOB / 2.0))
                .bg(fg())
                .shadow(shadow(5.0, 0.0, 0.6)),
        )
        .into_any_element()
}
