use freshcoat_film::grab;
use freshcoat_kit::Date;
use freshcoat_ui::{Icon, fg, ground, icon, motion::smoothstep, over, poster, poster_width};
use gpui::{
    Bounds, BoxShadow, Context, CursorStyle, Div, FontWeight, Hsla, IntoElement, ParentElement, Render, SharedString, Styled, Window,
    black, canvas, div, linear_color_stop, linear_gradient, point, px, rgb, size, white,
};

use super::{LockScreen, files, notes, track};
use crate::{
    desk::{
        letters,
        mac_time::{Kind, time_of, written},
        mac_window::{SYSTEM, mac_window},
        menu_bar::{self, HIGH, Menus, menu_bar},
    },
    mine::inks,
};

/// Of the numerals, at 1440 points.
const CLOCK: f32 = 208.0;
const MENUS: Menus = Menus { app: "Finder", menus: &["File", "Edit", "View", "Go", "Window", "Help"] };

/// So much of the window as lies between two places, with things in it that lie where they would without this.
fn between(left: f32, right: f32, wide: f32, inside: Div) -> Div {
    let inside = inside.absolute().left(px(-left)).top_0().bottom_0().w(px(wide));
    div().absolute().top_0().bottom_0().left(px(left)).w(px((right - left).max(0.0))).overflow_hidden().child(inside)
}

impl LockScreen {
    fn clock(&mut self, cx: &Context<Self>) -> Div {
        let unit = self.scale.unit;
        let now = self.model.read(cx).now();
        let time: SharedString = written(Kind::Clock, now).into();
        if self.glass.as_ref().is_none_or(|(known, _)| *known != time) {
            self.glass = Some((time.clone(), letters::glass(&time)));
        }
        // Glass takes a little of the light behind it.
        let (type_size, ink) = (CLOCK * unit, Hsla::from(rgb(0xEEF3FF)));
        let words = |size: f32| div().font_family(SYSTEM).font_weight(FontWeight::SEMIBOLD).text_size(px(size));
        let date = words(30.0 * unit).line_height(px(38.0 * unit)).text_color(ink.opacity(0.92)).child(written(Kind::Day, now));
        let clock = match self.glass.as_ref().and_then(|(_, shape)| shape.clone()) {
            Some(shape) => div()
                .w(px(shape.wide * type_size))
                .h(px(shape.high * type_size))
                .child(canvas(|_, _, _| (), move |room, (), window, cx| shape.paint(room, ink, window, cx)).size_full()),
            None => words(type_size).line_height(px(type_size)).text_color(ink.opacity(0.8)).child(time),
        };
        let row = div().absolute().left_0().right_0().top(px(92.0 * unit)).flex().flex_col().items_center();
        row.gap(px(16.0 * unit)).child(date).child(clock)
    }

    fn windows(&self, now: Date) -> [Div; 2] {
        let unit = self.scale.unit;
        // The window's own menu bar keeps its height when everything else gets smaller.
        let below = (HIGH - 70.0 * unit).max(0.0);
        let room = |left: f32, top: f32, wide: f32, high: f32| {
            let at = point(px(self.scale.width / 2.0 + (left - 720.0) * unit), px(top * unit + below));
            Bounds::new(at, size(px(wide * unit), px(high * unit)))
        };
        [
            mac_window(room(270.0, 104.0, 640.0, 420.0), unit, 1.0, notes::inside(unit)),
            mac_window(room(790.0, 214.0, 500.0, 366.0), unit, 1.0, files::inside(unit, now)),
        ]
    }

    fn track(&self, cx: &Context<Self>) -> Div {
        let (scale, unit, locked) = (self.scale, self.scale.unit, self.track.locked());
        let [left, top, wide, high] = track::room(scale);
        let (x, side, over_it) = (self.track.x(scale), track::knob(scale), self.over.at());
        let [bright, deep] = inks(&self.mine.read(cx).now().colors);
        // Light words have to stand on it, whatever the picture is made of.
        let calm = |color: Hsla, most: f32| Hsla { l: color.l.min(most), ..color };
        let fill = linear_gradient(
            90.0,
            linear_color_stop(calm(deep, 0.3).opacity(0.62), 0.0),
            linear_color_stop(calm(bright, 0.46).opacity(0.86), 1.0),
        );
        let fill = div().absolute().left_0().top_0().bottom_0().w(px(x - left + high / 2.0)).rounded_full().bg(fill);
        let type_size = (31.0 * unit).max(17.0);
        let pad = 44.0 * unit;
        let word = |text: &'static str| poster(text, type_size, 128.0).color(fg());
        let words = |text: &'static str, is_left: bool| {
            let long = poster_width(text, type_size, 128.0);
            let own = if is_left { left + pad } else { left + wide - pad - long };
            // The lock pushes them away before it lies on them.
            let far = if is_left { x - side / 2.0 - own - long } else { own - x - side / 2.0 };
            let there = smoothstep(0.0, 70.0 * unit, far);
            let ink = if is_left { 0.45 + 0.55 * locked } else { 0.5 + 0.5 * (1.0 - locked) };
            let el = div().absolute().left(px(own - left)).top(px((high - type_size * 0.7) / 2.0)).opacity(there * ink);
            el.child(word(text))
        };
        let shadow = |far: f32, blur: f32, alpha: f32| BoxShadow {
            offset: point(px(0.0), px(far * unit)),
            blur_radius: px(blur * unit),
            spread_radius: px(0.0),
            color: black().opacity(alpha),
            inset: false,
        };
        let sign = side * 0.36;
        let open = 1.0 - smoothstep(0.42, 0.58, locked);
        let one = |which: Icon, shown: f32| {
            let at = px((side - sign) / 2.0);
            div().absolute().left(at).top(at).opacity(shown).child(icon(which, sign).text_color(ground()))
        };
        let large = side * (1.0 + 0.03 * over_it - 0.04 * self.down.at());
        let knob = div()
            .absolute()
            .left(px(x - left - large / 2.0))
            .top(px((high - large) / 2.0))
            .size(px(large))
            .rounded_full()
            .bg(freshcoat_ui::mix(fg(), white(), 0.5 * over_it))
            .shadow(vec![shadow(4.0, 18.0, 0.4)])
            .child(one(Icon::Lock, 1.0 - open))
            .child(one(Icon::LockOpen, open));
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(wide))
            .h(px(high))
            .rounded_full()
            .bg(over(fg().opacity(0.03), ground().opacity(0.74)))
            .shadow(vec![shadow(10.0, 34.0, 0.3)])
            .child(fill)
            .child(div().absolute().inset_0().rounded_full().border_1().border_color(fg().opacity(0.2)))
            .child(words("Locked", true))
            .child(words("Unlocked", false))
            .child(knob)
    }

    /// The end of the lock screen, down to the track and on below it.
    fn edge(&self) -> Div {
        let (scale, x) = (self.scale, self.track.edge(self.scale));
        let wide = 4.0 * scale.unit.max(0.75);
        let shade = linear_gradient(90.0, linear_color_stop(black().opacity(0.4), 0.0), linear_color_stop(black().opacity(0.0), 1.0));
        let there = smoothstep(0.0, 50.0, x) * smoothstep(0.0, 50.0, scale.width - x);
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(x - wide / 2.0))
            .opacity(there)
            .child(div().absolute().top_0().bottom_0().left(px(wide)).w(px(34.0 * scale.unit)).bg(shade))
            .child(div().absolute().top_0().bottom_0().left_0().w(px(wide)).bg(white().opacity(0.82 + 0.18 * self.over.at())))
    }
}

impl Render for LockScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let told = self.told.at();
        let root = div().absolute().inset_0().overflow_hidden().opacity(told);
        if told <= 0.0 {
            self.early += 1;
            if self.early > 4 {
                return root;
            }
        }
        // All of it in one frame takes too long the first time.
        let is_due = |step| told > 0.0 || self.early == step;
        let (has_clock, has_bar, has_windows) = (is_due(1), is_due(2), is_due(3));
        let (scale, edge) = (self.scale, self.track.edge(self.scale));
        let now = self.model.read(cx).now();
        let moves = menu_bar::Moves {
            shown: 1.0,
            bounce: 1.0,
            date: written(Kind::ShortDay, now).into(),
            time: written(Kind::Time, now).into(),
            widest: time_of(Kind::Time, 22 * 60 + 48).into(),
        };
        let mut desk = div().bg(black().opacity(0.14));
        if has_windows && (edge < scale.width || told <= 0.0) {
            desk = desk.children(self.windows(now));
        }
        if has_bar {
            desk = desk.child(menu_bar(&MENUS, &moves, scale.unit, window));
        }
        let clock = (has_clock && edge > 0.0).then(|| between(0.0, edge, scale.width, div().child(self.clock(cx))));
        let own = cx.weak_entity();
        let hand = grab(move |grab, _, cx| _ = own.update(cx, |own, cx| own.grabbed(grab, cx)));
        let cursor = match self.track.is_held() {
            true => CursorStyle::ClosedHand,
            false if self.over.target() > 0.0 => CursorStyle::OpenHand,
            false => CursorStyle::Arrow,
        };
        root.children(clock)
            .child(between(edge, scale.width, scale.width, desk))
            .child(self.edge())
            .child(self.track(cx))
            .child(hand.cursor(cursor))
    }
}
