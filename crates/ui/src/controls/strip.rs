use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    App, Axis, Bounds, DispatchPhase, ElementId, HitboxBehavior, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Refineable, RenderOnce, ScrollHandle, StyleRefinement, Styled, Window,
    canvas, div, point, prelude::FluentBuilder, px,
};

use super::{
    Phase,
    scroller::{Build, beyond, track},
};
use crate::{
    fade::REACH,
    motion::{Follow, Motion},
    theme::look,
};

/// How far a hand goes before a press is a drag, and how long after one a click doesn't count.
const SLACK: f32 = 6.0;
const JUST: Duration = Duration::from_millis(120);
/// How many seconds of its speed a throw goes on, as SwiftUI predicts it.
const THROW: f32 = 0.25;
/// How far the ring around a tile reaches at most.
const RING: f32 = 6.0;
/// How far from an end a tile that is brought into view lies: outside of the fade.
const EDGE: f32 = REACH + 4.0;

/// A tile on its way out of its strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PullOut {
    pub index: usize,
    /// Where the hand took it and where it is now, in the window.
    pub from: Point<Pixels>,
    pub to: Point<Pixels>,
    /// Where the tile lay when it was taken.
    pub tile: Bounds<Pixels>,
    /// `Done` once it is let go.
    pub phase: Phase,
}

type OnPullOut = Rc<dyn Fn(&PullOut, &mut Window, &mut App) -> bool>;

/// What a press became once the hand had moved.
#[derive(Clone, Copy, PartialEq)]
enum Pull {
    Along,
    Out(usize, Bounds<Pixels>),
}

/// A tile to bring into view, and whether into the middle.
#[derive(Clone, Copy)]
struct Wanted(usize, bool);

#[derive(Default)]
struct State {
    /// Where the hand came down, and how far the strip was then.
    press: Option<(Point<Pixels>, f32)>,
    pull: Option<Pull>,
    wanted: Option<Wanted>,
    /// It was laid out once, so it can go somewhere instead of being there.
    is_known: bool,
    trail: VecDeque<(Instant, f32)>,
    throw: Option<Follow>,
    /// The offset set here last. Another one means the wheel has it.
    set: f32,
    dragged: Option<Instant>,
}

/// Where a strip is. Keep one in the page's state to scroll it, or let the strip have its own.
#[derive(Clone, Default)]
pub struct StripHandle {
    pub scroll: ScrollHandle,
    state: Rc<RefCell<State>>,
}

impl StripHandle {
    /// Whether the press that ends now was a drag. Clicks inside the strip are held back then anyway.
    pub fn just_dragged(&self) -> bool {
        self.state.borrow().dragged.is_some_and(|at| at.elapsed() < JUST)
    }

    fn at(&self) -> f32 {
        -f32::from(self.scroll.offset().x)
    }

    fn furthest(&self) -> f32 {
        f32::from(self.scroll.max_offset().x).max(0.0)
    }

    fn set(&self, at: f32) {
        self.scroll.set_offset(point(px(-at), self.scroll.offset().y));
        self.state.borrow_mut().set = at;
    }

    /// Scrolls there as a throw does.
    pub fn glide_to(&self, at: f32) {
        let from = self.at();
        let mut throw = Follow::new(from, Motion::EaseOut(0.35));
        throw.to(at.clamp(0.0, self.furthest()));
        let mut state = self.state.borrow_mut();
        (state.throw, state.set) = (Some(throw), from);
    }

    /// Glides as far as it takes to see the tile whole, clear of the fading ends. Before the strip is drawn for the first
    /// time it begins there. A tile that comes in with the next frame counts too.
    pub fn reveal(&self, index: usize) {
        self.state.borrow_mut().wanted = Some(Wanted(index, false));
    }

    /// Glides until the tile is in the middle, or as near to it as the strip goes.
    pub fn center(&self, index: usize) {
        self.state.borrow_mut().wanted = Some(Wanted(index, true));
    }

    /// Where a tile lies in the window.
    pub fn tile(&self, index: usize) -> Option<Bounds<Pixels>> {
        let bounds = self.scroll.bounds_for_item(index)?;
        Some(Bounds::new(bounds.origin + self.scroll.offset(), bounds.size))
    }

    fn tile_at(&self, at: Point<Pixels>) -> Option<(usize, Bounds<Pixels>)> {
        (0..).map_while(|index| Some((index, self.tile(index)?))).find(|(_, tile)| tile.contains(&at))
    }

    /// Goes to the tile somebody asked for, now that all of them have their places. Whether it is on its way.
    fn settle(&self) -> bool {
        let (wanted, is_first) = {
            let mut state = self.state.borrow_mut();
            (state.wanted.take(), !std::mem::replace(&mut state.is_known, true))
        };
        let Some(Wanted(index, middle)) = wanted else { return false };
        let Some(tile) = self.scroll.bounds_for_item(index) else { return false };
        let strip = self.scroll.bounds();
        let (left, right, room) =
            (f32::from(tile.left() - strip.left()), f32::from(tile.right() - strip.left()), f32::from(strip.size.width));
        let to = into_view(if middle { None } else { Some(self.at()) }, left, right, room, self.furthest());
        if is_first {
            self.set(to);
        } else if to != self.at() {
            self.glide_to(to);
        }
        true
    }

    /// Passes the tile on. Whether somebody took it.
    fn hand_over(
        &self,
        (index, tile): (usize, Bounds<Pixels>),
        to: Point<Pixels>,
        phase: Phase,
        f: &OnPullOut,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let press = self.state.borrow().press;
        press.is_some_and(|(from, _)| f(&PullOut { index, from, to, tile, phase }, window, cx))
    }
}

/// Where the strip has to be for something from `left` to `right` on it to be seen: as near as possible to where it is, or in
/// the middle.
pub(crate) fn into_view(at: Option<f32>, left: f32, right: f32, room: f32, furthest: f32) -> f32 {
    let (low, high) = (right + EDGE - room, left - EDGE);
    let to = match at {
        Some(at) if low <= high => at.clamp(low, high),
        _ => (low + high) / 2.0,
    };
    to.clamp(0.0, furthest.max(0.0))
}

/// Where a strip comes to rest that is let go at `at` with `speed`.
pub(crate) fn thrown(at: f32, speed: f32, furthest: f32) -> f32 {
    (at + speed * THROW).clamp(0.0, furthest.max(0.0))
}

/// Points a second over the last tenth of one.
fn speed(trail: &VecDeque<(Instant, f32)>, now: Instant) -> f32 {
    let Some((then, from)) = trail.iter().find(|(then, _)| now.duration_since(*then) < Duration::from_millis(100)) else { return 0.0 };
    let Some((_, to)) = trail.back() else { return 0.0 };
    (to - from) / now.duration_since(*then).as_secs_f32().max(0.008)
}

/// A row that scrolls with the trackpad and by pulling it, goes on a little when it is let go, and fades where there is more.
#[derive(IntoElement)]
pub struct DragStrip {
    id: ElementId,
    handle: Option<StripHandle>,
    gap: f32,
    pad: f32,
    round: f32,
    items: Vec<Build>,
    on_pull_out: Option<OnPullOut>,
    style: StyleRefinement,
}

pub fn drag_strip(id: impl Into<ElementId>) -> DragStrip {
    DragStrip {
        id: id.into(),
        handle: None,
        gap: look::STRIP_GAP,
        pad: 0.0,
        round: 0.0,
        items: Vec::new(),
        on_pull_out: None,
        style: StyleRefinement::default(),
    }
}

impl DragStrip {
    pub fn track(mut self, handle: &StripHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }
    /// Room at both ends, that scrolls along. A ring around a tile needs 4 points of it.
    pub fn pad(mut self, pad: f32) -> Self {
        self.pad = pad;
        self
    }
    /// Its tiles are cut with `clip` and that radius, so their corners stay round where they fade.
    pub fn round(mut self, radius: f32) -> Self {
        self.round = radius;
        self
    }
    pub fn item<E: IntoElement>(mut self, build: impl Fn() -> E + 'static) -> Self {
        self.items.push(Rc::new(move || build().into_any_element()));
        self
    }
    pub fn items<E: IntoElement>(mut self, count: usize, build: impl Fn(usize) -> E + 'static) -> Self {
        let build = Rc::new(build);
        self.items.extend((0..count).map(|i| {
            let build = build.clone();
            Rc::new(move || build(i).into_any_element()) as Build
        }));
        self
    }
    /// A pull that starts upwards on a tile takes it out: `f` hears every move of the hand and then `Phase::Done`, and draws
    /// the tile under the hand itself. When it says false to the first one, the strip scrolls as otherwise.
    pub fn on_pull_out(mut self, f: impl Fn(&PullOut, &mut Window, &mut App) -> bool + 'static) -> Self {
        self.on_pull_out = Some(Rc::new(f));
        self
    }
}

impl Styled for DragStrip {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for DragStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let own = window.use_keyed_state(self.id.clone(), cx, |_, _| StripHandle::default());
        let handle = self.handle.unwrap_or_else(|| own.read(cx).clone());
        let next = {
            let mut state = handle.state.borrow_mut();
            // gpui rounds and clamps what it is told.
            if (handle.at() - state.set).abs() > 1.0 {
                state.throw = None;
            }
            let next = state.throw.as_mut().map(|throw| (throw.now(window), throw.is_moving()));
            if let Some((_, false)) = next {
                state.throw = None;
            }
            next
        };
        if let Some((at, _)) = next {
            handle.set(at);
        }
        // The first frame shows nothing when it is about to begin somewhere else.
        let is_waiting = handle.state.borrow().wanted.is_some() && !handle.state.borrow().is_known;
        let before = beyond(&handle.scroll, Axis::Horizontal);
        let on_pull_out = self.on_pull_out;
        let hand = {
            let handle = handle.clone();
            canvas(
                {
                    let handle = handle.clone();
                    move |bounds, window, _| {
                        if handle.settle() || beyond(&handle.scroll, Axis::Horizontal) != before {
                            window.request_animation_frame();
                        }
                        // While it is pulled nothing in it is under the mouse, so letting go clicks nothing.
                        let behavior =
                            if handle.state.borrow().pull.is_some() { HitboxBehavior::BlockMouse } else { HitboxBehavior::Normal };
                        window.insert_hitbox(bounds, behavior)
                    }
                },
                move |_, hitbox, window, cx| {
                    let view = window.current_view();
                    if handle.state.borrow().press.is_some() {
                        cx.notify(view);
                    }
                    let can_hand_over = on_pull_out.is_some();
                    window.on_mouse_event({
                        let handle = handle.clone();
                        move |event: &MouseDownEvent, phase, window, _| {
                            if phase == DispatchPhase::Capture
                                && event.button == MouseButton::Left
                                && hitbox.is_hovered(window)
                                && (handle.furthest() > 0.0 || can_hand_over)
                            {
                                let at = handle.at();
                                let mut state = handle.state.borrow_mut();
                                (state.press, state.pull, state.throw, state.set) = (Some((event.position, at)), None, None, at);
                                state.trail.clear();
                            }
                        }
                    });
                    window.on_mouse_event({
                        let (handle, on_pull_out) = (handle.clone(), on_pull_out.clone());
                        move |event: &MouseMoveEvent, phase, window, cx| {
                            let Some((from, start)) = handle.state.borrow().press.filter(|_| phase == DispatchPhase::Capture) else {
                                return;
                            };
                            let way = event.position - from;
                            let (dx, dy) = (f32::from(way.x), f32::from(way.y));
                            let pull = handle.state.borrow().pull;
                            let now = Instant::now();
                            let out = match pull {
                                Some(Pull::Out(index, tile)) => Some((index, tile)),
                                None if -dy > dx.abs() && -dy >= SLACK => handle.tile_at(from),
                                _ => None,
                            };
                            if let (Some(tile), Some(f)) = (out, &on_pull_out)
                                && (handle.hand_over(tile, event.position, Phase::Changing, f, window, cx) || pull.is_some())
                            {
                                let mut state = handle.state.borrow_mut();
                                (state.pull, state.dragged) = (Some(Pull::Out(tile.0, tile.1)), Some(now));
                                return cx.notify(view);
                            }
                            if handle.furthest() <= 0.0 || (pull.is_none() && dx.abs() < SLACK) {
                                return;
                            }
                            let at = (start - dx).clamp(0.0, handle.furthest());
                            {
                                let mut state = handle.state.borrow_mut();
                                (state.pull, state.dragged) = (Some(Pull::Along), Some(now));
                                state.trail.push_back((now, at));
                                if state.trail.len() > 24 {
                                    state.trail.pop_front();
                                }
                            }
                            handle.set(at);
                            cx.notify(view);
                        }
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture || handle.state.borrow().press.is_none() {
                            return;
                        }
                        let now = Instant::now();
                        let (pull, speed) = {
                            let mut state = handle.state.borrow_mut();
                            (state.pull.take(), speed(&state.trail, now))
                        };
                        if let (Some(Pull::Out(index, tile)), Some(f)) = (pull, &on_pull_out) {
                            handle.hand_over((index, tile), event.position, Phase::Done, f, window, cx);
                        }
                        handle.state.borrow_mut().press = None;
                        if pull.is_some() {
                            handle.state.borrow_mut().dragged = Some(now);
                            cx.notify(view);
                        }
                        if pull == Some(Pull::Along) {
                            handle.glide_to(thrown(handle.at(), speed, handle.furthest()));
                        }
                    });
                },
            )
            .absolute()
            .inset_0()
        };
        // A ring around a tile reaches over and under the row, where the scrolling would cut it off.
        let row = track(Axis::Horizontal, &handle.scroll, [self.gap, self.round], [self.pad; 2], self.items, "track".into())
            .w_full()
            .my(px(-RING))
            .py(px(RING))
            .when(is_waiting, |el| el.opacity(0.0));
        let mut el = div().id(self.id).relative().w_full().min_w_0().child(row).child(hand);
        el.style().refine(&self.style);
        el
    }
}
