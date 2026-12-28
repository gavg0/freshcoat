//! What of the day lies in the window: the switch, the dotted line, the sun or the hand, and the times.

use freshcoat_film::grab;
use freshcoat_kit::IntervalSetup;
use freshcoat_ui::{
    Follow, Icon, Motion, SANS, fg, ground, icon, mix,
    motion::{lerp, smoothstep},
    over, poster, poster_width, sans,
};
use gpui::{
    App, Bounds, BoxShadow, Context, CursorStyle, Div, ElementId, Font, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    Pixels, Render, SharedString, StatefulInteractiveElement, Styled, TextRun, Window, black, canvas, div, fill, font, linear_color_stop,
    linear_gradient, point, prelude::FluentBuilder, px, rgb, size, white,
};

use super::{Day, path::Spot, sunlit::Sunlit};
use crate::{
    desk::{
        mac_time::{Kind, time_of, written},
        menu_bar::{self, Menus, menu_bar},
    },
    press::{feel, quick},
    words::Scale,
};

const MENUS: Menus = Menus { app: "Finder", menus: &["File", "Edit", "View", "Go", "Window", "Help"] };
const SLIDES: Motion = Motion::Spring { response: 0.34, damping: 0.86 };
pub const CHOICE: &str = "You choose this for each collection.";

pub fn small(scale: Scale) -> f32 {
    (17.0 * scale.unit).max(13.0)
}

pub fn switch_high(scale: Scale) -> f32 {
    (50.0 * scale.unit).max(38.0)
}

/// Where the time of a light stands.
fn under(spot: Spot, scale: Scale) -> [f32; 2] {
    [spot.at[0], spot.at[1] + spot.size[1] / 2.0 + 18.0 * scale.unit]
}

/// "Every 30 min", "Every hour"
fn rhythm(setup: &IntervalSetup) -> String {
    match setup.minutes {
        60 => "Every hour".to_owned(),
        1440 => "Every day".to_owned(),
        _ => format!("Every {}", setup.short()),
    }
}

fn time(kind: Kind, minutes: f32) -> SharedString {
    time_of(kind, minutes.rem_euclid(1440.0) as u32 % 1440).into()
}

/// Something so wide with its middle at a place.
fn middle([x, y]: [f32; 2], wide: f32, high: f32) -> Div {
    div().absolute().left(px(x - wide / 2.0)).top(px(y - high / 2.0)).w(px(wide)).h(px(high)).flex().items_center().justify_center()
}

fn wide(text: &str, size: f32, window: &Window) -> f32 {
    let font = Font { weight: FontWeight::SEMIBOLD, ..font(SANS) };
    let run = TextRun { len: text.len(), font, color: white(), background_color: None, underline: None, strikethrough: None };
    window.text_system().layout_line(text, px(size), &[run], None).width.into()
}

impl Day {
    fn date(&self, minutes: f32, kind: Kind, cx: &App) -> String {
        let model = self.model.read(cx);
        let midnight = model.schedule().midnight(model.now());
        // From noon to noon, so a day with 23 or 25 hours is still the next one.
        let days = f64::from((minutes / 1440.0).floor());
        written(kind, freshcoat_kit::adding(midnight, days * 86_400.0 + 43_200.0))
    }

    fn switch(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let scale = self.scale;
        let (high, type_size, edge) = (switch_high(scale), (17.0 * scale.unit).max(14.0), 4.0);
        let labels: [SharedString; 2] = ["With the sun".into(), rhythm(&self.setup).into()];
        let pad = 20.0 * scale.unit.max(0.75);
        // As wide as the longest rhythm, or − and + would run away from the pointer that presses them.
        let steps = IntervalSetup::STEPS.into_iter().map(|step| rhythm(&IntervalSetup::new(step)));
        let longest = steps.map(|step| wide(&step, type_size, window)).fold(0.0, f32::max);
        let wides = [wide(&labels[0], type_size, window), longest].map(|wide| wide + 2.0 * pad);
        let own = cx.entity();
        let state = window.use_keyed_state("switch", cx, |_, _| Follow::new(0.0, SLIDES));
        let on = f32::from(self.is_clock);
        let on = state.update(cx, |state, _| {
            state.to(on);
            state.now(window)
        });
        let thumb = div()
            .absolute()
            .top(px(edge))
            .bottom(px(edge))
            .left(px(edge + on * wides[0]))
            .w(px(lerp(wides[0], wides[1], on)))
            .rounded(px(high * 0.2))
            .bg(fg());
        let halves = labels.into_iter().enumerate().map(|(index, label)| {
            let id = ElementId::NamedInteger("rhythm".into(), index as u64);
            let (touch, feels) = quick(&id, false, window, cx);
            let lit = if index == 1 { on } else { 1.0 - on }.clamp(0.0, 1.0);
            let ink = mix(fg().opacity(0.72 + 0.28 * feels.hover), ground(), lit);
            let own = own.clone();
            let half = div()
                .id(id)
                .h_full()
                .w(px(wides[index]))
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_color(ink)
                .opacity(1.0 - 0.25 * feels.press)
                .child(label);
            feel(half, &touch).on_click(move |_, _, cx| {
                own.update(cx, |own, cx| {
                    own.touched();
                    own.turn(index == 1);
                    cx.notify();
                });
            })
        });
        let halves: Vec<_> = halves.collect();
        div()
            .relative()
            .flex_none()
            .h(px(high))
            .p(px(edge))
            .w(px(wides[0] + wides[1] + 2.0 * edge))
            .flex()
            .rounded(px(high * 0.26))
            .bg(over(fg().opacity(0.02), ground().opacity(0.8)))
            .font_family(SANS)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(type_size))
            .child(thumb)
            .children(halves)
    }

    fn controls(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let own = cx.entity();
        let there = smoothstep(0.2, 0.7, self.round.at());
        let mut step = |id: &'static str, sign: Icon, direction: i64| {
            let own = own.clone();
            let is_end = self.setup.stepped(direction) == self.setup;
            step_button(
                id,
                sign,
                is_end,
                switch_high(self.scale),
                Box::new(move |cx| {
                    own.update(cx, |own, cx| {
                        own.set_step(direction);
                        cx.notify();
                    })
                }),
                window,
                cx,
            )
        };
        let steps = (there > 0.0).then(|| {
            let [less, more] = [step("less", Icon::Minus, -1), step("more", Icon::Plus, 1)];
            div().relative().left(px(-10.0 * (1.0 - there))).opacity(there).flex().gap(px(8.0)).child(less).child(more)
        });
        div()
            .block_mouse_except_scroll()
            .absolute()
            .left(px(self.scale.side()))
            .top(px(self.switch_top()))
            .flex()
            .gap(px(10.0))
            .child(self.switch(window, cx))
            .children(steps)
    }

    fn dots(&self) -> impl IntoElement + use<> {
        let path = self.path();
        let lights: Vec<Spot> = (0..6).map(|index| path.light(Sunlit::place(index))).collect();
        let dots = path.dots(&lights, self.handle(), self.knob() / 2.0);
        let (shown, radius) = (1.0 - smoothstep(0.35, 0.8, path.round), 1.5 * self.scale.unit.max(0.8));
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                for [x, y] in dots.into_iter().filter(|_| shown > 0.0) {
                    let room = Bounds::new(point(px(x - radius), px(y - radius)), size(px(2.0 * radius), px(2.0 * radius)));
                    window.paint_quad(fill(room, fg().opacity(0.72 * shown)).corner_radii(px(radius)));
                }
            },
        )
        .absolute()
        .inset_0()
    }

    /// The sun, which turns into the end of the hand.
    fn handle_element(&self) -> Div {
        let (at, side, round) = (self.handle(), self.knob(), self.path().round);
        let color = |sun: u32, hand: Hsla| mix(rgb(sun).into(), hand, round);
        let glow = |spread: f32, alpha: f32| BoxShadow {
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(26.0 * self.scale.unit),
            spread_radius: px(spread * self.scale.unit),
            color: Hsla::from(rgb(0xFFB84A)).opacity(alpha * (1.0 - round)),
            inset: false,
        };
        let shade = BoxShadow {
            offset: point(px(0.0), px(3.0)),
            blur_radius: px(14.0),
            spread_radius: px(0.0),
            color: black().opacity(0.35 * round),
            inset: false,
        };
        let halo = side + 20.0 * self.scale.unit * (1.0 + 0.5 * self.over.at());
        let light = linear_gradient(150.0, linear_color_stop(color(0xFFF0C2, fg()), 0.1), linear_color_stop(color(0xFFB52E, fg()), 0.9));
        let arrows = |sign: Icon, beside: f32| {
            div()
                .absolute()
                .left(px(side * (0.5 + beside) - side * 0.16))
                .top(px(side * 0.34))
                .child(icon(sign, side * 0.32).text_color(ground()))
        };
        middle(at, halo, halo).rounded_full().bg(Hsla::from(rgb(0xFFC061)).opacity(0.28 * (1.0 - round))).child(
            div().relative().flex_none().size(px(side)).rounded_full().bg(light).shadow(vec![glow(6.0, 0.5), shade]).when(
                round > 0.4,
                |el| {
                    el.child(
                        div()
                            .absolute()
                            .inset_0()
                            .opacity(smoothstep(0.4, 1.0, round))
                            .child(arrows(Icon::ChevronLeft, -0.13))
                            .child(arrows(Icon::ChevronRight, 0.13)),
                    )
                },
            ),
        )
    }

    fn time_place(&self) -> [f32; 2] {
        let [x, y] = self.handle();
        [x, y - self.knob() / 2.0 - 34.0 * self.scale.unit]
    }

    /// 1 unless the sun carries its time over that room, as it does in a small window.
    fn free_of_time(&self, room: &Bounds<Pixels>) -> f32 {
        let ([x, y], unit) = (self.time_place(), self.scale.unit);
        let beside = (x - f32::from(room.center().x)).abs() - f32::from(room.size.width) / 2.0 - 52.0 * unit;
        let below = (y - f32::from(room.center().y)).abs() - f32::from(room.size.height) / 2.0 - 16.0 * unit;
        let gap = beside.max(below);
        smoothstep(0.0, 24.0, gap).max(smoothstep(0.0, 0.3, self.path().round))
    }

    /// The times on the arc.
    fn sun_times(&self) -> Div {
        let (path, scale) = (self.path(), self.scale);
        let shown = 1.0 - smoothstep(0.0, 0.3, path.round);
        let own = div().absolute().inset_0().opacity(shown);
        if shown <= 0.0 {
            return own;
        }
        let type_size = (15.0 * scale.unit).max(11.0);
        let times = (0..6).map(|index| {
            let at = under(path.light(Sunlit::place(index)), scale);
            let words = sans(type_size).font_weight(FontWeight::SEMIBOLD).text_color(fg()).whitespace_nowrap();
            let words = words.px(px(type_size * 0.5)).rounded(px(type_size * 0.5)).bg(ground().opacity(0.62));
            middle(at, 120.0, type_size * 1.4).child(words.child(time(Kind::Time, self.lit.start(index))))
        });
        let (now, large) = (time(Kind::Clock, self.time()), 30.0 * scale.unit);
        own.children(times).child(middle(self.time_place(), 200.0, large).child(poster(now, large, 118.0).color(fg())))
    }

    /// What the ring says in its middle.
    fn clock(&self, cx: &App) -> Div {
        let (path, scale, dial) = (self.path(), self.scale, self.dial());
        let shown = smoothstep(0.7, 1.0, path.round);
        let room = path.inner() * 2.0;
        let own = middle(path.middle(), room, room).flex_col().opacity(shown);
        if shown <= 0.0 {
            return own;
        }
        let (now, next) = (self.time(), dial.next(self.time()));
        let large = if dial.has_days() { self.date(now, Kind::Date, cx) } else { time(Kind::Clock, now).to_string() };
        let next = if dial.has_days() {
            format!("next one on {}", self.date(next, Kind::Date, cx))
        } else {
            format!("next one at {}", time(Kind::Time, next))
        };
        // As large as the widest time, so that nothing beats like a heart while the hand is pulled.
        let widest = if dial.has_days() { poster_width(&large, 1.0, 118.0) } else { poster_width("20:44", 1.0, 118.0) };
        let type_size = (room * 0.78 / widest).min(76.0 * scale.unit);
        let row = |text: String, size: f32, ink: f32| {
            sans(size).font_weight(FontWeight::MEDIUM).text_color(fg().opacity(ink)).whitespace_nowrap().child(text)
        };
        own.gap(px(9.0 * scale.unit))
            .child(div().h(px(type_size * 0.86)).flex().items_center().child(poster(large, type_size, 118.0).color(fg())))
            .child(row(next, (17.0 * scale.unit).max(12.0), 0.95).mt(px(6.0 * scale.unit)))
            .child(row(dial.says(), (14.0 * scale.unit).max(11.0), 0.7))
    }
}

/// A square button with a sign, as high as the switch beside it.
fn step_button(
    id: &'static str,
    sign: Icon,
    is_end: bool,
    high: f32,
    on: Box<dyn Fn(&mut App)>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let id = ElementId::from(id);
    let (own, now) = quick(&id, is_end, window, cx);
    let hover = now.hover * (1.0 - now.on);
    let side = high * now.scale(1.04).min(1.0 + 0.04 * hover);
    let body = div()
        .flex_none()
        .size(px(side))
        .rounded(px(high * 0.26))
        .bg(over(fg().opacity(0.02 + 0.13 * hover), ground().opacity(0.8)))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(sign, high * 0.4).text_color(fg().opacity(1.0 - 0.65 * now.on)));
    let el = div().id(id).flex_none().size(px(high)).flex().items_center().justify_center().child(body);
    feel(el, &own).when(!is_end, |el| el.on_click(move |_, _, cx| on(cx)))
}

impl Render for Day {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let told = self.told.at();
        let root = div().absolute().inset_0().overflow_hidden().opacity(told);
        let (scale, day) = (self.scale, self.date(self.time(), Kind::ShortDay, cx));
        let moves = menu_bar::Moves {
            shown: 1.0,
            bounce: 1.0,
            date: day.into(),
            time: time(Kind::Time, self.time()),
            widest: time_of(Kind::Time, 22 * 60 + 48).into(),
        };
        let own = cx.weak_entity();
        let hand = grab(move |grab, _, cx| _ = own.update(cx, |own, cx| own.grabbed(grab, cx)));
        let cursor = if self.is_held() { CursorStyle::ClosedHand } else { CursorStyle::OpenHand };
        let room = self.small_line_room();
        let ink = 0.85 * self.free_of_time(&room);
        let choice = sans(small(scale)).absolute().left(room.left()).top(room.top()).whitespace_nowrap().text_color(fg().opacity(ink));
        root.child(hand.when(self.over.target() > 0.0, |el| el.cursor(cursor)))
            .child(self.dots())
            .child(self.sun_times())
            .child(self.clock(cx))
            .child(self.handle_element())
            .child(self.controls(window, cx))
            .child(choice.child(CHOICE))
            .child(menu_bar(&MENUS, &moves, scale.unit, window))
    }
}
