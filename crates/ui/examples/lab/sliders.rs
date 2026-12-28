//! The rows to pull, in every state and on every palette that comes with Freshcoat.

use std::collections::HashMap;

use freshcoat_kit::{Palette, RGB};
use freshcoat_ui::{Paint, Phase, ROW_GAP, Slider, dice_row, die, flowing, look, sans, segmented, slider, swatch, text, theme};
use gpui::{Context, Div, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render, Styled, Window, div, px, rgb};

use crate::{column, part, row};

pub struct Sliders {
    values: HashMap<&'static str, f32>,
    palette: usize,
    pattern: u32,
    drawn: usize,
    said: String,
    done: usize,
    focus: FocusHandle,
}

fn paint(colors: [RGB; 5]) -> Paint {
    Paint::new([colors[1], colors[2], colors[3]].map(|color| gpui::Rgba { r: color.r, g: color.g, b: color.b, a: 1.0 }))
}

fn percent(value: f32) -> String {
    format!("{:.0} %", value * 100.0)
}

fn degrees(value: f32) -> String {
    format!("{value:.0}°").replace('-', "\u{2212}")
}

impl Sliders {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let values = HashMap::from([("Angle", -90.0), ("Rows", 4.0), ("Softness", 0.0), ("Glow", 1.0)]);
        Self { values, palette: 0, pattern: 1815, drawn: 0, said: String::new(), done: 0, focus: cx.focus_handle() }
    }

    pub fn dress(&mut self, palette: usize, cx: &mut Context<Self>) {
        self.palette = palette.min(Palette::ALL.len() - 1);
        cx.notify();
    }

    fn one(&self, name: &'static str, range: std::ops::RangeInclusive<f32>, cx: &mut Context<Self>) -> Slider {
        let own = cx.entity();
        let middle = (range.start() + range.end()) / 2.0;
        slider(name, self.values.get(name).copied().unwrap_or(middle), range)
            .label(name)
            .standard(middle)
            .arrows(Some(self.focus.clone()))
            .on_change(move |value, phase, _, cx| {
                own.update(cx, |own, cx| {
                    own.values.insert(name, value);
                    own.done += usize::from(phase == Phase::Done);
                    own.said = format!("{name} {value} {phase:?}, {} done", own.done);
                    cx.notify();
                })
            })
    }

    fn states(&self, paint: Paint, cx: &mut Context<Self>) -> Div {
        column(ROW_GAP)
            .child(self.one("Glass", 0.0..=1.0, cx).format(percent).paint(paint))
            .child(self.one("Angle", -90.0..=90.0, cx).format(degrees).paint(paint))
            .child(self.one("Rows", 2.0..=8.0, cx).step(1.0).format(|value| format!("{value:.0}")).paint(paint))
            .child(self.one("Softness", 0.0..=1.0, cx).format(percent).paint(paint))
            .child(self.one("Glow", 0.0..=1.0, cx).format(percent).paint(paint))
            .child(self.one("Zoom", 1.0..=3.0, cx).format(|value| format!("{value:.1}×")).paint(paint))
            .child(self.one("A name that is much too long for this row", 0.0..=1.0, cx).format(percent).paint(paint))
            .child(self.one("Wild", 0.0..=1.0, cx).ends("Calm", "Wild").at_once().paint(paint))
            .child(self.one("Off", 0.0..=1.0, cx).format(percent).paint(paint).disabled(true))
            .child(self.one("Without a picture", 0.0..=1.0, cx).format(percent))
            .child(div().w(px(104.0)).child(self.one("Narrow", 0.0..=1.0, cx).ends("Calm", "Wild").paint(paint)))
    }

    /// What stands between sliders.
    fn others(&self, cx: &mut Context<Self>) -> Div {
        let (own, rolls, types, picks) = (cx.entity(), cx.entity(), cx.entity(), cx.entity());
        let throw = die("throw", move |_, cx| {
            own.update(cx, |own, cx| {
                // Far from where they were, without real dice.
                for (at, name) in ["Glass", "Angle", "Rows", "Zoom"].into_iter().enumerate() {
                    let (from, to) = [(0.0, 1.0), (-90.0, 90.0), (2.0, 8.0), (1.0, 3.0)][at];
                    let share = (own.values.get(name).map_or(0.5, |value| (value - from) / (to - from)) + 0.37 + 0.11 * at as f32).fract();
                    own.values.insert(name, from + (to - from) * share);
                }
                cx.notify();
            })
        });
        let roll = move |_: &mut Window, cx: &mut gpui::App| {
            rolls.update(cx, |own, cx| {
                own.pattern = 100 + (own.pattern * 7 + 1231) % 5901;
                cx.notify();
            })
        };
        let kept = move |next: u32, _: &mut Window, cx: &mut gpui::App| {
            types.update(cx, |own, cx| {
                own.pattern = next.clamp(100, 6000);
                cx.notify();
            })
        };
        let drawn = segmented("drawn", ["Points", "Lines"], self.drawn, move |drawn, _, cx| {
            picks.update(cx, |own, cx| {
                own.drawn = drawn;
                cx.notify();
            })
        });
        column(ROW_GAP)
            .child(row().justify_between().child(sans(text::LABEL).child("Throw the first ones")).child(throw.tip("Throw all of these")))
            .child(dice_row("pattern", "Pattern", self.pattern, roll, kept).tip("Another pattern"))
            .child(drawn.label("Drawn as"))
    }

    fn palettes(&self, cx: &mut Context<Self>) -> Div {
        let flat = |code: u32| [RGB::code(code); 5];
        let more = [("White", flat(0xFFFFFF)), ("Black", flat(0)), ("One yellow", flat(0xFFD23F)), ("One blue", flat(0x0000FF))];
        let near = ("Nearly white", [0xFBFAF7, 0xF6F1EA, 0xF3EDE6, 0xF7F3F0, 0xFFFFFF].map(RGB::code));
        let all: Vec<_> = Palette::ALL.iter().map(|palette| (palette.title, palette.colors)).chain(more).chain([near]).collect();
        let rows = all.into_iter().enumerate().map(|(i, (name, colors))| {
            let value = 1.0 - (i % 5) as f32 * 0.14;
            let slider = slider(("palette", i), self.values.get(name).copied().unwrap_or(value), 0.0..=1.0).label(name).format(percent);
            let own = cx.entity();
            div().w(gpui::relative(0.485)).child(slider.paint(paint(colors)).on_change(move |value, _, _, cx| {
                own.update(cx, |own, cx| {
                    own.values.insert(name, value);
                    cx.notify();
                })
            }))
        });
        div().flex().flex_wrap().justify_between().gap_y(px(ROW_GAP)).children(rows)
    }
}

impl Render for Sliders {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focus.is_focused(window) && window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
        let now = flowing("paint", paint(Palette::ALL[self.palette].colors), false, window, cx);
        let own = cx.entity();
        let dots = Palette::ALL.iter().enumerate().map(|(i, palette)| {
            let own = own.clone();
            swatch(("dot", i), rgb(u32::from_str_radix(&palette.colors[2].hex(), 16).unwrap_or(0)))
                .dot(14.0)
                .on(self.palette == i)
                .on_click(move |_, _, cx| own.update(cx, |own, cx| own.dress(i, cx)))
        });
        div()
            .size_full()
            .flex()
            .gap(px(look::GAP))
            .track_focus(&self.focus)
            .child(
                column(look::GAP)
                    .w(px(300.0))
                    .flex_none()
                    .child(part("States", self.states(now, cx)))
                    .child(part("Beside them", self.others(cx)))
                    .child(row().flex_wrap().gap(px(9.0)).children(dots))
                    .child(sans(text::META).text_color(theme::fg().opacity(0.7)).child(self.said.clone())),
            )
            .child(column(look::GAP).w(px(560.0)).flex_none().child(part("Colours", self.palettes(cx))))
    }
}
