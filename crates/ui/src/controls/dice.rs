//! A die that throws something anew, and the row of a picture's pattern: four digits that run like drums.

use std::{f32::consts::PI, rc::Rc};

use bezel::icons;
use gpui::{
    App, CursorStyle, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Transformation, Window, canvas, div, percentage, point, prelude::FluentBuilder, px,
};

use super::{
    Field,
    slider::{HIGH, PAD, plate, well, words, write},
    tipped, touch, wire_silent,
};
use crate::{
    motion::{Follow, Motion, lerp, smoothstep},
    sound::{self, DIE_STOPS, DRUM_STOPS, Sound},
    theme::fg,
};

macro_rules! face {
    ($($x:literal $y:literal),*) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">"#,
            r#"<rect width="18" height="18" x="3" y="3" rx="4.5"/>"#,
            $(r#"<circle fill="currentColor" stroke="none" r="1.65" cx=""#, $x, r#"" cy=""#, $y, r#""/>"#,)*
            "</svg>"
        )
        .as_bytes()
    };
}

const FACES: [&[u8]; 6] = [
    face!("12" "12"),
    face!("8.5" "15.5", "15.5" "8.5"),
    face!("8" "16", "12" "12", "16" "8"),
    face!("8.5" "8.5", "15.5" "8.5", "8.5" "15.5", "15.5" "15.5"),
    face!("8" "8", "16" "8", "12" "12", "8" "16", "16" "16"),
    face!("8.5" "7.75", "15.5" "7.75", "8.5" "12", "15.5" "12", "8.5" "16.25", "15.5" "16.25"),
];
const TURN: f32 = DIE_STOPS[0];
/// The other face comes up this far round.
const SHOWS: f32 = 0.42;

type OnClick = Rc<dyn Fn(&mut Window, &mut App)>;
type OnType = Rc<dyn Fn(u32, &mut Window, &mut App)>;

struct Throw {
    turn: Follow,
    from: f32,
    face: usize,
    before: usize,
    count: usize,
    /// Nobody needs the tip again before the mouse has been elsewhere.
    is_known: bool,
}

impl Throw {
    /// Goes round once more. In the middle of it, it only goes on to the end of the next round.
    fn again(&mut self) {
        if !self.turn.is_moving() {
            self.turn.snap(0.0);
        }
        self.before = self.shown();
        self.from = self.turn.at();
        self.turn.to((self.from + 0.75).ceil());
        self.count += 1;
        self.is_known = true;
        self.face = other_face(self.before, self.count);
    }

    fn part(&self) -> f32 {
        let way = self.turn.target() - self.from;
        if way <= 0.0 { 1.0 } else { ((self.turn.at() - self.from) / way).clamp(0.0, 1.0) }
    }

    fn shown(&self) -> usize {
        if self.part() < SHOWS { self.before } else { self.face }
    }
}

/// Never the same one twice.
pub(crate) fn other_face(face: usize, count: usize) -> usize {
    (face + 1 + (count * 7 + face * 3) % 5) % 6
}

/// A die to click on. It turns and shows another face.
#[derive(IntoElement)]
pub struct Die {
    id: ElementId,
    has_plate: bool,
    tip: Option<SharedString>,
    on_click: OnClick,
}

pub fn die(id: impl Into<ElementId>, on_click: impl Fn(&mut Window, &mut App) + 'static) -> Die {
    Die { id: id.into(), has_plate: false, tip: None, on_click: Rc::new(on_click) }
}

impl Die {
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }
    fn plate(mut self) -> Self {
        self.has_plate = true;
        self
    }
}

impl RenderOnce for Die {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), false, false, window, cx);
        let throw = window.use_keyed_state(super::child_id(&self.id, "throw"), cx, |_, _| Throw {
            turn: Follow::new(0.0, Motion::EaseOut(TURN)),
            from: 0.0,
            face: 4,
            before: 4,
            count: 0,
            is_known: false,
        });
        let is_over = own.read(cx).is_over();
        let (turn, part, face, is_known) = throw.update(cx, |throw, _| {
            throw.is_known &= is_over;
            (throw.turn.now(window), throw.part(), throw.shown(), throw.is_known)
        });
        let size = 17.0 * lerp(1.0, 0.86, now.press);
        let ink = if self.has_plate { fg() } else { fg().opacity(lerp(0.62, 1.0, now.hover)) };
        let drawing = icons::icon(FACES[face]).size(px(size)).text_color(ink);
        let drawing = drawing.with_transformation(Transformation::rotate(percentage(turn.fract())));
        let hop = 3.0 * (PI * part).sin().max(0.0);
        let el = div()
            .id(self.id)
            .flex_none()
            .w(px(30.0))
            .h(px(26.0))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .when(self.has_plate, |el| el.bg(fg().opacity(lerp(0.12, 0.2, now.hover))))
            .child(div().relative().top(px(-hop)).child(drawing));
        let on_click = self.on_click;
        let sound = if self.has_plate { Sound::Drums } else { Sound::Die };
        wire_silent(el, &own, false).when_some(self.tip.filter(|_| !is_known), tipped).on_click(move |_, window, cx| {
            throw.update(cx, |throw, cx| {
                throw.again();
                cx.notify();
            });
            sound::play(sound, cx);
            on_click(window, cx);
        })
    }
}

/// From the row's right side to its digits, which stand beside the die.
const BESIDE: f32 = 44.0;
/// From one digit of a drum to the next.
const STEP: f32 = 21.0;

struct Drums {
    number: u32,
    at: [Follow; 4],
    is_thrown: bool,
    typing: Option<(Entity<Field>, Subscription)>,
}

pub(crate) fn digits(number: u32) -> [u32; 4] {
    [1000, 100, 10, 1].map(|of| number / of % 10)
}

/// Where a drum at `at` stops for `digit`: at least `least` digits further on, or the short way without.
pub(crate) fn stop(at: f32, digit: u32, least: Option<f32>) -> f32 {
    let digit = digit as f32;
    match least {
        Some(least) => digit + 10.0 * ((at + least - digit) / 10.0).ceil(),
        None => digit + 10.0 * ((at - digit) / 10.0).round(),
    }
}

impl Drums {
    fn new(number: u32) -> Self {
        let at = digits(number).map(|digit| Follow::new(digit as f32, Motion::EaseOut(0.3)));
        Self { number, at, is_thrown: false, typing: None }
    }

    fn turn(&mut self, number: u32) {
        let is_thrown = std::mem::take(&mut self.is_thrown);
        if self.number == number {
            return;
        }
        self.number = number;
        for (index, (drum, digit)) in self.at.iter_mut().zip(digits(number)).enumerate() {
            let place = index as f32;
            if !drum.is_moving() {
                drum.snap(drum.at().rem_euclid(10.0));
            }
            let (least, seconds) = if is_thrown { (Some(5.0 + 3.0 * place), DRUM_STOPS[index]) } else { (None, 0.36) };
            drum.set_motion(Motion::EaseOut(seconds));
            drum.to(stop(drum.at(), digit, least));
        }
    }
}

/// The row of a number from 0 to 9999 that is thrown: its name, four digits, a die.
#[derive(IntoElement)]
pub struct DiceRow {
    id: ElementId,
    label: SharedString,
    number: u32,
    tip: Option<SharedString>,
    on_roll: OnClick,
    on_type: OnType,
}

/// `on_roll` asks for another number, `on_type` brings one that somebody typed.
pub fn dice_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    number: u32,
    on_roll: impl Fn(&mut Window, &mut App) + 'static,
    on_type: impl Fn(u32, &mut Window, &mut App) + 'static,
) -> DiceRow {
    DiceRow { id: id.into(), label: label.into(), number, tip: None, on_roll: Rc::new(on_roll), on_type: Rc::new(on_type) }
}

impl DiceRow {
    /// Of the die.
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }
}

/// "1815", " 0415 ", "No. 27": the number in it.
pub(crate) fn number_in(text: &str) -> Option<u32> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

impl RenderOnce for DiceRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let number = self.number;
        let drums = window.use_keyed_state(self.id.clone(), cx, |_, _| Drums::new(number));
        let (at, field) = drums.update(cx, |drums, _| {
            drums.turn(number);
            (drums.at.each_mut().map(|drum| drum.now(window)), drums.typing.as_ref().map(|(field, _)| field.clone()))
        });
        let (own, now) = touch(super::child_id(&self.id, "row"), false, false, window, cx);
        let (over, types) = touch(super::child_id(&self.id, "number"), false, false, window, cx);
        let wide = f32::from(words("0", fg(), None, window).width());
        let (label, is_typing) = (self.label, field.is_some());
        let face = canvas(
            |_, _, _| (),
            move |row, (), window, cx| {
                plate(row, now.hover, 1.0, window);
                let name = words(label.clone(), fg(), None, window);
                write(&name, row.left() + px(PAD), row, window, cx);
                if is_typing {
                    return;
                }
                let mut beside = row;
                beside.size.width -= px(BESIDE - PAD);
                well(beside, 4.0 * wide + 12.0, types.hover, window);
                for (index, at) in at.into_iter().enumerate() {
                    let left = row.right() - px(BESIDE) - px(wide * (4 - index) as f32);
                    for digit in (at - 1.0).floor() as i32..=(at + 1.0).ceil() as i32 {
                        let away = (digit as f32 - at) * STEP;
                        let seen = 1.0 - smoothstep(4.0, HIGH / 2.0, away.abs());
                        if seen > 0.0 {
                            let line = words(digit.rem_euclid(10).to_string(), fg().opacity(seen), None, window);
                            let mut place = row;
                            place.origin = point(row.left(), row.top() + px(away));
                            write(&line, left, place, window, cx);
                        }
                    }
                }
            },
        );
        let (typed, on_type) = (drums.clone(), self.on_type);
        let place = || div().absolute().right(px(BESIDE - 6.0)).top(px(5.0)).h(px(HIGH - 10.0));
        let value = match field {
            Some(field) => place().child(field).into_any_element(),
            None => {
                let el = place().id("number").w(px(4.0 * wide + 12.0)).cursor(CursorStyle::IBeam);
                let el = wire_silent(el, &over, false).on_click(move |_, window, cx| {
                    let (weak, on_type) = (typed.downgrade(), on_type.clone());
                    let typing = super::field::ask(format!("{number:04}"), window, cx, move |text, window, cx| {
                        weak.update(cx, |drums, cx| {
                            drums.typing = None;
                            cx.notify();
                        })
                        .ok();
                        if let Some(next) = text.and_then(|text| number_in(&text)).filter(|next| *next != number) {
                            on_type(next, window, cx);
                        }
                    });
                    typed.update(cx, |drums, cx| {
                        drums.typing = Some(typing);
                        cx.notify();
                    });
                });
                el.into_any_element()
            }
        };
        let on_roll = self.on_roll;
        let die = die("die", move |window, cx| {
            drums.update(cx, |drums, _| drums.is_thrown = true);
            on_roll(window, cx);
        });
        let die = Die { tip: self.tip, ..die.plate() };
        wire_silent(div().id(self.id), &own, false)
            .relative()
            .w_full()
            .h(px(HIGH))
            .child(face.absolute().inset_0())
            .child(value)
            .child(div().absolute().right(px(4.0)).top(px(4.0)).child(die))
    }
}
