//! The timeline of Sun: the day from midnight to midnight, its six lights as long as they last, the sun's arc over them,
//! handles between them and a pointer that takes the window along.

use std::time::{Duration, Instant};

use freshcoat_kit::{Date, LightStart, PictureKind, PictureSlot, Recipe, SunLight};
use freshcoat_model::{Detail, picture, tip_on};
use freshcoat_ui::{
    FADE, Follow, HOVER, Many, Motion, Presence, SNAPPY, button, context_menu, fg, ground, muted, panel, picture_edge, poster,
    poster::BASELINE, sans, shadow, text,
};
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, Pixels, Point, StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    day::{self, DAY, Piece},
    frame::{ARC, Frame, INSET, LABELS, OVER_LABELS, PAD},
    hand::{Face, Held, Hold, minute_at},
    lift::cover,
    look::{lit, minute_of},
    page::{Scene, StagePage, after},
    parts::{video_seconds, video_sign},
    pointing::Look,
    sky::pointer,
};

/// Between two lights, and how round they are.
const GAP: f32 = 3.0;
const RADIUS: f32 = 8.0;
/// How far from a handle the mouse still takes it.
const REACH: f32 = 11.0;
/// The pointer stays where it was let go for a while, then it glides back.
const STAYS: Duration = Duration::from_millis(2600);
const BACK: Motion = Motion::Ease(0.9);
const FOLLOWS: Motion = Motion::Spring { response: 0.16, damping: 1.0 };
const BUBBLE: f32 = 360.0;
/// From the pointer to the edge a tip is about: half the tip's bubble, and the pointer's time stays free beside it.
const FREE: f32 = 156.0;

pub(crate) struct Track {
    /// When each light starts as it is drawn, in minutes of this day.
    pub shown: [f32; 6],
    starts: Option<[Follow; 6]>,
    held: Option<(usize, f32)>,
    /// Away from now while it is there.
    pub pointer: Option<Follow>,
    returns: bool,
    rests: Option<Task<()>>,
    chosen: Many<SunLight>,
    over: Many<SunLight>,
    handles: Many<usize>,
    drops: Many<SunLight>,
    pub mouse: Option<Point<Pixels>>,
    /// Where the mouse was last over the day. A name that fades stays there.
    name_at: f32,
    /// The handle under the mouse, since when.
    near: Option<(usize, Instant)>,
    bubble: Presence,
    bubble_of: usize,
    pub up: Follow,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            shown: [0.0; 6],
            starts: None,
            held: None,
            pointer: None,
            returns: false,
            rests: None,
            chosen: Many::new(FADE),
            over: Many::new(HOVER),
            handles: Many::new(HOVER),
            drops: Many::new(FADE),
            mouse: None,
            name_at: 0.0,
            near: None,
            bubble: Presence::new(false, FADE),
            bubble_of: 0,
            up: Follow::new(1.0, FADE),
        }
    }
}

impl Track {
    /// A start while it is in the hand.
    pub fn hold_start(&mut self, index: usize, minute: f32) {
        self.held = Some((index, minute));
    }

    /// Nothing but now, at once.
    pub fn forget_pointer(&mut self) {
        (self.pointer, self.returns, self.rests) = (None, false, None);
    }

    /// The pointer is held, or was let go a moment ago.
    fn is_led(&self) -> bool {
        self.pointer.is_some() && !self.returns
    }

    pub fn let_go(&mut self) -> Option<(usize, f32)> {
        self.held.take()
    }

    pub fn point_at(&mut self, minute: f32, scene: &Scene, now: Date) {
        let from = minute_of(&scene.day, now);
        let pointer = self.pointer.get_or_insert_with(|| Follow::new(from, FOLLOWS));
        pointer.to_with(minute, FOLLOWS);
        (self.returns, self.rests) = (false, None);
    }

    fn settle(&mut self, starts: [f32; 6], now: f32, window: &Window) {
        let own = self.starts.get_or_insert_with(|| starts.map(|start| Follow::new(start, SNAPPY)));
        for (index, (start, to)) in own.iter_mut().zip(starts).enumerate() {
            match self.held {
                Some((held, minute)) if held == index => start.snap(minute),
                _ => start.to(to),
            }
            self.shown[index] = start.now(window);
        }
        if let Some(pointer) = &mut self.pointer {
            if self.returns {
                pointer.to_with(now, BACK);
            }
            pointer.now(window);
            if self.returns && !pointer.is_moving() {
                (self.pointer, self.returns) = (None, false);
            }
        }
    }

    /// The time of a handle is up.
    pub fn is_bubble(&self) -> bool {
        self.bubble.is_shown()
    }

    /// The handle under the mouse.
    fn handle_at(&self, at: Point<Pixels>, frame: &Frame) -> Option<usize> {
        let y = f32::from(at.y) - (frame.floor() - frame.track());
        let is_on = (-3.0..frame.track() + 3.0).contains(&y);
        is_on.then(|| day::handle_at(f32::from(at.x) - frame.left(), frame.room(), &self.shown, REACH)).flatten()
    }
}

impl StagePage {
    pub(crate) fn set_start(&mut self, light: SunLight, start: Option<LightStart>, cx: &mut Context<Self>) {
        let id = self.id.clone();
        self.model.update(cx, |model, cx| model.set_start(light, start, &id, cx));
    }

    /// The pointer was let go: it waits a little, then it goes back to now.
    pub(crate) fn rest_pointer(&mut self, cx: &mut Context<Self>) {
        self.track.rests = Some(after(STAYS, cx, |own, _| {
            own.track.returns = true;
            // It passes other lights on its way, and the mouse still rests on this one.
            let at = own.track.mouse.zip(own.scene());
            if let Some(light) = at.and_then(|(at, scene)| own.light_at(at, &scene.frame)) {
                own.point(Some(Look::Light(light)));
            }
        }));
    }

    /// At once.
    pub(crate) fn return_pointer(&mut self) -> bool {
        let is_away = self.track.pointer.is_some() && !self.track.returns;
        self.track.returns |= is_away;
        self.track.rests = None;
        is_away
    }

    pub(crate) fn light_at(&self, at: Point<Pixels>, frame: &Frame) -> Option<SunLight> {
        let y = f32::from(at.y) - (frame.floor() - frame.track());
        (0.0..=frame.track()).contains(&y).then(|| day::light_at(minute_at(frame, at.x), &self.track.shown))
    }

    fn press_day(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(scene) = self.scene().filter(|scene| !scene.is_empty()) else { return };
        let frame = scene.frame;
        if let Some(index) = self.track.handle_at(event.position, &frame) {
            if event.click_count == 2 {
                return self.set_start(SunLight::ALL[index], None, cx);
            }
            let drag = day::StartDrag::new(index, &self.track.shown, minute_at(&frame, event.position.x));
            return self.hold(Hold::new(Held::Handle(drag), event.position, [0.0; 4]), cx);
        }
        let light = self.light_at(event.position, &frame);
        self.hold(Hold::new(Held::Pointer(light), event.position, [0.0; 4]).clicked(event.click_count, event.modifiers), cx);
        if light.is_none() {
            self.light = None;
            self.point(None);
            self.track.point_at(minute_at(&frame, event.position.x), &scene, self.model.read(cx).now());
        }
    }

    pub(crate) fn day(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (frame, now) = (scene.frame, minute_of(&scene.day, self.model.read(cx).now()));
        self.track.settle(scene.day.starts(&scene.all.sun), now, window);
        let ghost = scene.is_empty().then(|| self.ghost(cx)).flatten();
        let is_free = !self.is_dragging() && !scene.is_empty();
        let mouse = self.track.mouse.filter(|_| is_free);
        let near = mouse.and_then(|at| self.track.handle_at(at, &frame));
        let over = mouse.filter(|_| near.is_none()).and_then(|at| self.light_at(at, &frame));
        self.settle_day(near, over, scene, window);
        if scene.is_sun() {
            // Beside a handle it is still the light under the mouse. Where the pointer led it is shown already.
            let led = self.minute().filter(|_| self.track.is_led()).map(|minute| day::light_at(minute, &self.track.shown));
            let light = mouse.and_then(|at| self.light_at(at, &frame)).filter(|light| led != Some(*light));
            self.point_at(self.spare_at(scene).or(light.map(Look::Light)), cx);
        }

        let all = day::pieces(&self.track.shown);
        let [mut lights, mut rings] = [Vec::new(), Vec::new()];
        for piece in &all {
            let (light, ring) = self.piece(piece, scene, ghost.as_ref().map(|(_, recipe)| recipe), window, cx);
            lights.push(light);
            rings.push(ring);
        }
        let tags: Vec<AnyElement> = all.iter().filter_map(|piece| self.tag(piece, &all, &frame)).collect();
        let handles: Vec<AnyElement> = if scene.is_empty() { Vec::new() } else { (0..6).map(|i| self.handle(i, &frame, window)).collect() };
        let minute = self.minute().unwrap_or(now);
        let parts = |light: SunLight| all.iter().filter(|part| part.light == light).map(|part| spot(part, &frame)).collect();
        let buttons = self.light_button(parts, scene, window, cx);
        let spares = self.spares(scene, window, cx);
        let page = cx.entity();
        let cursor = if near.is_some() { CursorStyle::ResizeLeftRight } else { CursorStyle::PointingHand };
        let (over_left, over_top) = (INSET + 1.0, frame.floor() - frame.track() - ARC);
        let hears = div()
            .id("day")
            .w(px(frame.wide - 2.0 * over_left))
            .h(px(ARC + frame.track() + OVER_LABELS + LABELS))
            .cursor(cursor)
            .on_hover(cx.listener(|own, on: &bool, _, cx| {
                if !*on {
                    own.track.mouse = None;
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|own, event: &MouseMoveEvent, _, cx| {
                own.track.mouse = Some(event.position);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_day));
        let edge = div()
            .absolute()
            .left(px(free_edge(&self.track.shown, now, &frame) - 3.0))
            .top(px(over_top + ARC))
            .w(px(6.0))
            .h(px(frame.track()));
        let edge = tip_on("stage/day", (&self.model, &self.navigator), edge).waits(self.track.is_bubble() || self.track.pointer.is_some());
        let menu = context_menu("day-menu", hears).items(move |window, cx| StagePage::light_items(&page, window, cx));
        div()
            .absolute()
            .inset_0()
            .child(self.arc(scene, now, window))
            .children(lights)
            .children(rings)
            .children(handles)
            .when(!scene.is_empty(), |el| el.child(pointer(minute, &frame)))
            .child(edge.shown(scene.is_sun() && self.is_calm(scene)))
            .children(tags)
            .child(self.hours(minute, now, &frame))
            .child(div().absolute().occlude().left(px(over_left)).top(px(over_top)).child(menu))
            .children(buttons)
            .children(spares)
            .when(scene.is_empty(), |el| el.child(self.offer(ghost.map(|(slot, _)| slot), &frame, cx)))
            .into_any_element()
    }

    fn settle_day(&mut self, near: Option<usize>, over: Option<SunLight>, scene: &Scene, window: &Window) {
        let (light, drop) = (self.light_looked_at(), self.drop_light);
        let stays = scene.stays.as_ref().and_then(|stays| stays.light);
        let at = self.track.mouse.or(self.hold.as_ref().map(|hold| hold.at));
        let track = &mut self.track;
        if let Some(at) = at {
            track.name_at = f32::from(at.x);
        }
        for one in SunLight::ALL {
            // The one that stays keeps its mark while you look at another.
            let mark = if stays == Some(one) { if light.is_none() { 1.0 } else { 0.4 } } else { 0.0 };
            track.chosen.to(one, if light == Some(one) { 1.0 } else { mark });
            track.over.to(one, f32::from(over == Some(one)));
            track.drops.to(one, f32::from(drop == Some(one)));
        }
        let held = track.held.map(|(index, _)| index);
        for index in 0..6 {
            track.handles.to(index, f32::from(held.or(near) == Some(index)));
        }
        match (near, track.near) {
            (Some(index), Some((other, _))) if index == other => {}
            (Some(index), _) => track.near = Some((index, Instant::now())),
            (None, _) => track.near = None,
        }
        let rested = track.near.filter(|(_, since)| since.elapsed() > Duration::from_millis(120)).map(|(index, _)| index);
        if track.near.is_some() && rested.is_none() {
            window.request_animation_frame();
        }
        if let Some(index) = held.or(rested) {
            track.bubble_of = index;
        }
        track.bubble.show(held.or(rested).is_some());
    }

    /// One light's part of the day, and the ring it gets when it is chosen or would take what is held.
    fn piece(
        &mut self,
        piece: &Piece,
        scene: &Scene,
        ghost: Option<&Recipe>,
        window: &Window,
        cx: &Context<Self>,
    ) -> (AnyElement, AnyElement) {
        let (light, frame) = (piece.light, &scene.frame);
        let [left, wide] = spot(piece, frame);
        let held = self.held_over(light);
        let recipe = match (&held, ghost) {
            // A light of its own shows a picture as it is, the main one is lit.
            (Some(Face::Recipe(recipe)), _) if !self.is_main_held(scene) => Some((**recipe).clone()),
            (Some(Face::Recipe(recipe)), _) => Some(Recipe { light: recipe.light.or(Some(light)), ..(**recipe).clone() }),
            (_, Some(ghost)) => Some(Recipe { light: Some(light), ..ghost.clone() }),
            _ => lit(self.model.read(cx), &scene.all, light),
        };
        let image = held.and_then(|face| if let Face::Image(image) = face { Some(image) } else { None });
        let seconds = recipe.as_ref().and_then(|recipe| video_seconds(self.model.read(cx), recipe));
        let own = &mut self.track;
        let [chosen, over, drops] = [&mut own.chosen, &mut own.over, &mut own.drops].map(|many| many.now(&light, window).unwrap_or(0.0));
        let radius = RADIUS.min(wide / 2.0);
        let half = if piece.from == 0.0 { "a" } else { "b" };
        let waits = f32::from(scene.waiting.lights.contains(&light));
        let place = || div().absolute().left(px(left)).top(px(frame.floor() - frame.track())).w(px(wide)).h(px(frame.track()));
        let el = place()
            .opacity(if ghost.is_some() { 0.3 } else { 1.0 })
            .child(picture(format!("light-{}-{half}", light.title()), &self.model, recipe, Detail::Medium).radius(radius).waits(waits))
            .children(video_sign(seconds, wide).map(|sign| sign.opacity(1.0 - 0.45 * waits)))
            .children(image.map(|image| div().absolute().inset_0().child(cover(image, radius))))
            .when(over > 0.0, |el| el.child(div().absolute().inset_0().rounded(px(radius)).bg(fg().opacity(0.08 * over))));
        (el.into_any_element(), place().child(picture_edge(radius, chosen.max(drops))).into_any_element())
    }

    /// The name of the light under the mouse. Some are too narrow to hold it, so it stands over their lower edge.
    fn tag(&self, piece: &Piece, all: &[Piece], frame: &Frame) -> Option<AnyElement> {
        // The button stands there, and the first row says the name.
        let button = self.now_buttons.lights.at(&piece.light).unwrap_or(0.0).clamp(0.0, 1.0);
        let much = self.track.over.at(&piece.light)?.max(self.track.drops.at(&piece.light).unwrap_or(0.0)) * (1.0 - button);
        if much <= 0.0 {
            return None;
        }
        // The night has two parts, and the name goes where the mouse is.
        let x = self.track.name_at;
        let parts: Vec<[f32; 2]> = all.iter().filter(|other| other.light == piece.light).map(|part| spot(part, frame)).collect();
        let away = |[left, wide]: [f32; 2]| (left + wide / 2.0 - x).abs() - wide / 2.0;
        let [left, wide] = spot(piece, frame);
        if parts.iter().any(|part| away(*part) < away([left, wide])) {
            return None;
        }
        let room = 140.0;
        let from = (left + wide / 2.0 - room / 2.0).clamp(INSET + 6.0, frame.wide - INSET - 6.0 - room);
        let words = div()
            .px(px(9.0))
            .py(px(4.0))
            .rounded(px(8.0))
            .bg(ground().opacity(0.78))
            .child(sans(text::META).font_weight(FontWeight::MEDIUM).whitespace_nowrap().child(piece.light.title()));
        let el =
            div().absolute().left(px(from)).w(px(room)).top(px(frame.floor() - 34.0)).flex().justify_center().opacity(much).child(words);
        Some(el.into_any_element())
    }

    fn handle(&mut self, index: usize, frame: &Frame, window: &Window) -> AnyElement {
        let much = self.track.handles.now(&index, window).unwrap_or(0.0);
        let x = x_of(day::wrap(self.track.shown[index]), frame);
        let (wide, high) = (4.0 + 2.0 * much, frame.track() * (0.62 + 0.2 * much));
        div()
            .absolute()
            .left(px(x - wide / 2.0))
            .top(px(frame.floor() - frame.track() / 2.0 - high / 2.0))
            .w(px(wide))
            .h(px(high))
            .rounded(px(wide / 2.0))
            .bg(fg().opacity(0.86 + 0.14 * much))
            .shadow(shadow(4.0, 0.0, 0.5))
            .into_any_element()
    }

    /// The time a start is dragged to and what it means on every other day.
    pub(crate) fn bubble(&mut self, scene: &Scene, window: &mut Window, _: &mut Context<Self>) -> Option<AnyElement> {
        let much = self.track.bubble.now(window).min(1.0);
        if much <= 0.0 || !scene.is_sun() {
            return None;
        }
        let (index, frame) = (self.track.bubble_of, scene.frame);
        let (light, minute) = (SunLight::ALL[index], self.track.shown[index]);
        let start = if self.track.held.is_some() { scene.day.start(light, minute) } else { scene.all.sun.start(light) };
        let is_moved = self.track.held.is_none() && scene.all.sun.starts.contains_key(&light);
        let x = x_of(day::wrap(minute), &frame);
        let left = (x - BUBBLE / 2.0).clamp(INSET + PAD, frame.wide - INSET - PAD - BUBBLE);
        let bottom = frame.over_row() + 10.0 - 6.0 * (1.0 - much);
        const SIZE: f32 = 26.0;
        let words = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(sans(text::LABEL).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child(format!("{} starts", light.title())))
            .child(sans(text::LABEL).whitespace_nowrap().text_color(fg().opacity(0.78)).child(format!("{}, all year", start.text())))
            .when(is_moved, |el| {
                el.child(sans(text::META).whitespace_nowrap().text_color(muted()).child("Double click for the standard time"))
            });
        let glass = panel()
            .strong()
            .radius(14.0)
            .px(px(16.0))
            .py(px(11.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(div().pt(px(SIZE * (1.0 - BASELINE) * 0.3)).child(poster(day::text(minute), SIZE, 118.0)))
            .child(words);
        let el = div().absolute().left(px(left)).w(px(BUBBLE)).bottom(px(bottom)).flex().opacity(much).map(|el| {
            // Near an edge it stays over its handle as far as it can.
            let share = (x - left) / BUBBLE;
            if share < 0.4 {
                el.justify_start()
            } else if share > 0.6 {
                el.justify_end()
            } else {
                el.justify_center()
            }
        });
        Some(el.child(div().relative().child(div().absolute().inset_0().rounded(px(14.0)).bg(ground())).child(glass)).into_any_element())
    }

    /// A picture for an empty day: the first that looks good in six lights. One with words on it doesn't.
    fn ghost(&self, cx: &Context<Self>) -> Option<(PictureSlot, Recipe)> {
        let model = self.model.read(cx);
        let has_text = |recipe: &Recipe| recipe.layers.iter().any(|layer| layer.kind == freshcoat_kit::EffectKind::Text);
        let picture = model.pictures_of(PictureKind::Drawn).into_iter().find(|picture| !has_text(&picture.recipe))?;
        Some((PictureSlot::new(picture.id.clone()), picture.recipe.clone()))
    }

    fn offer(&self, ghost: Option<PictureSlot>, frame: &Frame, cx: &Context<Self>) -> AnyElement {
        let is_held = self.is_dragging();
        let words =
            if is_held { "Let go to show it in six lights" } else { "Drop a picture here and it changes with the light of the day" };
        let use_it = ghost.filter(|_| !is_held).map(|slot| {
            let name = crate::look::name_of(self.model.read(cx), &slot.picture);
            button("use-ghost", format!("Use {name}")).small().on_click(cx.listener(move |own, _, _, cx| {
                let id = own.id.clone();
                own.model.update(cx, |model, cx| model.use_in_six_lights(&slot.picture, &id, cx));
            }))
        });
        div()
            .absolute()
            .left(px(frame.left()))
            .w(px(frame.room()))
            .top(px(frame.floor() - frame.track()))
            .h(px(frame.track()))
            .flex()
            .items_center()
            .justify_center()
            .child(
                panel()
                    .studio()
                    .radius(14.0)
                    .min_h(px(48.0))
                    .pl(px(18.0))
                    .pr(px(if use_it.is_some() { 8.0 } else { 18.0 }))
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .child(sans(15.0).font_weight(FontWeight::MEDIUM).whitespace_nowrap().child(words))
                    .children(use_it),
            )
            .into_any_element()
    }
}

/// The handle to tell about: away from the pointer, or as far as it gets, and under the part of the tray without buttons.
fn free_edge(starts: &[f32; 6], now: f32, frame: &Frame) -> f32 {
    let worst = |x: f32| {
        let short = (FREE - (x - x_of(now, frame)).abs()).max(0.0);
        (short, (x - frame.left() - frame.room() * 0.7).abs())
    };
    let edges = starts.map(|start| x_of(day::wrap(start), frame));
    edges.into_iter().min_by(|a, b| worst(*a).partial_cmp(&worst(*b)).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or_default()
}

pub(crate) fn x_of(minute: f32, frame: &Frame) -> f32 {
    frame.left() + minute / DAY * frame.room()
}

/// Left and width of a light, with half a gap at each side that isn't an end of the day.
fn spot(piece: &Piece, frame: &Frame) -> [f32; 2] {
    let left = x_of(piece.from, frame) + if piece.from > 0.0 { GAP / 2.0 } else { 0.0 };
    let right = x_of(piece.to, frame) - if piece.to < DAY { GAP / 2.0 } else { 0.0 };
    [left, (right - left).max(1.0)]
}

#[cfg(test)]
#[path = "tests/sun.rs"]
mod tests;
