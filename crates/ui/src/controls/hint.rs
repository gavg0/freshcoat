//! A word about a control: a dot beside it with a halo that beats slowly, and a bubble that says it. It lies over everything
//! but menus, and what is under it goes on working.

use std::time::Instant;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point,
    SharedString, Size, StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px, size,
};

use super::{menu::has_menu, panel::shadow, touch, wire};
use crate::{
    motion::{FADE, Follow, SNAPPY, SPRING, lerp},
    theme::{fg, ground, mono, sans, text},
};

/// Where the bubble stands, seen from its control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Above,
    Below,
    Left,
    Right,
}

const DOT: f32 = 12.0;
const RING: f32 = 2.0;
/// What of the dot takes the mouse, and as far from the control as that.
const HIT: f32 = 26.0;
/// From the control to the bubble: the dot is between them.
const AWAY: f32 = 30.0;
const MARGIN: f32 = 16.0;
const RADIUS: f32 = 16.0;
const WIDEST: f32 = 264.0;
/// How far the bubble comes, and goes.
const TRAVEL: f32 = 16.0;
const BEAT: f32 = 1.5;
/// Then the halo rests, and nothing asks for frames any more.
const BEATS: f32 = 12.0;
/// A control that is this far away from one frame to the next has jumped, and its hint glides after it.
const JUMP: f32 = 24.0;
/// The bubble comes after its dot.
const LATER: f32 = 0.12;

/// Whether a menu is open or something is carried over the window: nothing is explained then.
pub fn is_occupied(cx: &App) -> bool {
    has_menu(cx) || cx.has_active_drag()
}

/// Where a hint is: the middle of its dot, and its bubble.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Put {
    pub side: Side,
    pub dot: Point<Pixels>,
    pub bubble: Bounds<Pixels>,
}

/// Puts a bubble at the wanted side of `control`, or at another one where it doesn't fit. `aim` is the point of the control
/// it is about. The bubble stays in the window, and off the control wherever there is room for both.
pub(crate) fn put(control: Bounds<Pixels>, aim: Point<Pixels>, bubble: Size<Pixels>, window: Size<Pixels>, wanted: Side) -> Put {
    put_away(px(AWAY), control, aim, bubble, window, wanted)
}

/// Without room for a dot.
fn put_close(control: Bounds<Pixels>, aim: Point<Pixels>, bubble: Size<Pixels>, window: Size<Pixels>, wanted: Side) -> Put {
    put_away(px(0.0), control, aim, bubble, window, wanted)
}

fn put_away(away: Pixels, control: Bounds<Pixels>, aim: Point<Pixels>, bubble: Size<Pixels>, window: Size<Pixels>, wanted: Side) -> Put {
    use Side::{Above, Below, Left, Right};
    let margin = px(MARGIN);
    let room = |side: Side| match side {
        Above => control.top() - away - margin - bubble.height,
        Below => window.height - control.bottom() - away - margin - bubble.height,
        Left => control.left() - away - margin - bubble.width,
        Right => window.width - control.right() - away - margin - bubble.width,
    };
    let others = match wanted {
        Above => [Above, Below, Right, Left],
        Below => [Below, Above, Left, Right],
        Left => [Left, Right, Below, Above],
        Right => [Right, Left, Below, Above],
    };
    let most = others.into_iter().reduce(|best, side| if room(side) > room(best) { side } else { best });
    let side = others.into_iter().find(|side| room(*side) >= px(0.0)).or(most).unwrap_or(wanted);
    let within = |at: Pixels, long: Pixels, all: Pixels| at.min(all - margin - long).max(margin);
    let x = within(aim.x - bubble.width / 2.0, bubble.width, window.width);
    let y = within(aim.y - bubble.height / 2.0, bubble.height, window.height);
    let origin = match side {
        Above => point(x, control.top() - away - bubble.height),
        Below => point(x, control.bottom() + away),
        Left => point(control.left() - away - bubble.width, y),
        Right => point(control.right() + away, y),
    };
    let origin = point(within(origin.x, bubble.width, window.width), within(origin.y, bubble.height, window.height));
    let beside = px(HIT / 2.0);
    // Under the straight part of the bubble's edge, never past its round corners.
    let along = |at: Pixels, from: Pixels, long: Pixels| at.max(from + px(RADIUS)).min(from + long - px(RADIUS));
    let dot = match side {
        Above => point(along(aim.x, origin.x, bubble.width), control.top() - beside),
        Below => point(along(aim.x, origin.x, bubble.width), control.bottom() + beside),
        Left => point(control.left() - beside, along(aim.y, origin.y, bubble.height)),
        Right => point(control.right() + beside, along(aim.y, origin.y, bubble.height)),
    };
    Put { side, dot, bubble: Bounds::new(origin, bubble) }
}

/// What a hint is about, in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct About {
    pub control: Bounds<Pixels>,
    pub aim: Point<Pixels>,
}

/// One hint on its way in or out. Whoever explains something keeps it, and draws it over the rest.
pub struct Hint {
    words: SharedString,
    wanted: Side,
    count: Option<(usize, usize)>,
    has_dot: bool,
    dot: Follow,
    bubble: Follow,
    leaves: bool,
    began: Instant,
    at: Option<Put>,
    /// As narrow as it gets without another line, so no word stands alone in the last one.
    wide: Option<f32>,
    /// What is left of the way after it.
    slide: [Follow; 2],
}

impl Hint {
    /// `side` is where the bubble goes if it fits there.
    pub fn new(words: impl Into<SharedString>, side: Side) -> Self {
        Self {
            words: words.into(),
            wanted: side,
            count: None,
            has_dot: true,
            dot: Follow::new(0.0, SPRING),
            bubble: Follow::new(0.0, SPRING),
            leaves: false,
            began: Instant::now(),
            at: None,
            wide: None,
            slide: [Follow::new(0.0, SNAPPY); 2],
        }
    }

    /// For what isn't about one spot: only the bubble, right at the side of the place it is given.
    pub fn without_dot(mut self) -> Self {
        self.has_dot = false;
        self
    }

    /// "1 of 3". Nothing for the only one.
    pub fn count(&mut self, at: usize, of: usize) {
        self.count = (of > 1).then_some((at, of));
    }

    pub fn leave(&mut self) {
        if !self.leaves {
            self.leaves = true;
            self.dot.to_with(0.0, FADE);
            self.bubble.to_with(0.0, FADE);
        }
    }

    pub fn is_gone(&self) -> bool {
        self.leaves && !self.dot.is_moving() && !self.bubble.is_moving()
    }

    /// Builds it for this frame, during prepaint: its size decides where it goes. Paint what comes back. Without `about` it
    /// stays where it was.
    pub fn draw(
        &mut self,
        about: Option<About>,
        next: impl Fn(&mut Window, &mut App) + Clone + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let gone = self.began.elapsed().as_secs_f32();
        if !self.leaves {
            self.dot.to(1.0);
            if gone >= LATER {
                self.bubble.to(1.0);
            }
        }
        let (dot, bubble) = (self.dot.now(window).max(0.0), self.bubble.now(window).max(0.0));
        let beats = self.has_dot && !self.leaves && gone < BEAT * BEATS;
        if beats {
            window.request_animation_frame();
        }
        let beat = if beats { 0.5 - 0.5 * (gone / BEAT * std::f32::consts::TAU).cos() } else { 0.0 };

        let free = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let wide = match self.wide {
            Some(wide) => wide,
            None => {
                let mut size_at = |wide: f32| self.says(wide, 0.0, |_, _| (), window, cx).layout_as_root(free, window, cx);
                let high = size_at(WIDEST).height;
                let narrower = (0..10).map(|step| WIDEST - 10.0 * step as f32);
                narrower.take_while(|wide| size_at(*wide).height <= high).last().unwrap_or(WIDEST)
            }
        };
        self.wide = Some(wide);
        let mut says = self.says(wide, bubble, next.clone(), window, cx);
        let wide = says.layout_as_root(free, window, cx);
        let place = if self.has_dot { put } else { put_close };
        let put = about.map(|about| place(about.control, about.aim, wide, window.viewport_size(), self.wanted));
        let Some(put) = put.or(self.at) else { return Vec::new() };
        let is_far = |way: Point<Pixels>| way.magnitude() > f64::from(JUMP);
        if let Some(way) = self.at.replace(put).map(|before| before.bubble.origin - put.bubble.origin).filter(|way| is_far(*way)) {
            for (slide, way) in self.slide.iter_mut().zip([way.x, way.y]) {
                slide.snap(slide.at() + f32::from(way));
                slide.to(0.0);
            }
        }
        let [x, y] = self.slide.each_mut().map(|slide| px(slide.now(window)));
        let back = px(TRAVEL * (1.0 - bubble));
        let back = match put.side {
            Side::Above => point(px(0.0), back),
            Side::Below => point(px(0.0), -back),
            Side::Left => point(back, px(0.0)),
            Side::Right => point(-back, px(0.0)),
        };
        says.prepaint_at(put.bubble.origin + back + point(x, y), window, cx);
        if !self.has_dot {
            return vec![says];
        }
        let mut mark = mark(dot, beat, !self.leaves, next);
        let room = size(px(HIT), px(HIT));
        mark.layout_as_root(room.map(AvailableSpace::Definite), window, cx);
        mark.prepaint_at(put.dot - point(room.width / 2.0, room.height / 2.0) + point(x, y), window, cx);
        vec![says, mark]
    }

    fn says(&self, wide: f32, shown: f32, next: impl Fn(&mut Window, &mut App) + 'static, window: &mut Window, cx: &mut App) -> AnyElement {
        // It comes after its dot: until then what is under it has the mouse.
        let is_on = !self.leaves && shown > 0.0;
        let (own, now) = touch("hint-next", false, !is_on, window, cx);
        let ink = ground();
        let count = self.count.map(|(at, of)| mono(text::META).text_color(ink.opacity(0.58)).child(format!("{at} of {of}")));
        let done = div()
            .id("hint-next")
            .debug_selector(|| "hint-next".into())
            .h(px(28.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .rounded(px(9.0))
            .bg(ink.opacity(0.09 + 0.07 * now.hover + 0.06 * now.press))
            .child(sans(text::LABEL).font_weight(FontWeight::SEMIBOLD).text_color(ink).child("Got it"));
        let done = wire(done, &own, !is_on).when(is_on, |el| el.on_click(move |_, window, cx| next(window, cx)));
        div()
            .max_w(px(wide))
            .when(is_on, |el| el.occlude())
            .rounded(px(RADIUS))
            .bg(fg())
            .shadow(shadow(18.0, 8.0, 0.36))
            .opacity(shown.min(1.0))
            .child(
                div()
                    .rounded(px(RADIUS))
                    .border_1()
                    // Only seen on a picture as pale as the bubble.
                    .border_color(ink.opacity(0.1))
                    .pt(px(13.0))
                    .pb(px(11.0))
                    .pl(px(15.0))
                    .pr(px(11.0))
                    .flex()
                    .flex_col()
                    .gap(px(9.0))
                    .child(sans(text::BODY).pr(px(6.0)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(self.words.clone()))
                    .child(div().flex().items_center().justify_between().gap(px(28.0)).child(div().children(count)).child(done)),
            )
            .into_any_element()
    }
}

/// The dot, a dark ring that sets it off from a light picture, and its halo, in the middle of what takes the mouse.
fn mark(shown: f32, beat: f32, is_on: bool, next: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    let round = |wide: f32| {
        let from = px((HIT - wide) / 2.0);
        div().absolute().left(from).top(from).size(px(wide)).rounded(px(wide / 2.0))
    };
    let dot = DOT * shown;
    let halo = dot + 2.0 * lerp(4.0, 9.0, beat) * shown;
    div()
        .id("hint-dot")
        .relative()
        .size(px(HIT))
        .opacity(shown.min(1.0))
        .child(round(halo).bg(fg().opacity(lerp(0.34, 0.1, beat))).border_1().border_color(ground().opacity(lerp(0.3, 0.12, beat))))
        .child(round(dot + 2.0 * RING * shown).bg(ground().opacity(0.82)))
        .child(round(dot).bg(fg()).shadow(shadow(4.0, 0.0, 0.5)))
        .when(is_on, |el| {
            el.cursor_pointer()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| next(window, cx))
        })
        .into_any_element()
}
