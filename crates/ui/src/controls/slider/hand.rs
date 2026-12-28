//! What the mouse and the keys do to a slider: pull it, click on it, take it past its end.

use std::{rc::Rc, time::Instant};

use gpui::{App, Bounds, Context, Entity, KeystrokeEvent, Pixels, Point, SharedString, Subscription, Window, point, px};

use super::{Job, read};
use crate::{
    controls::{Field, Phase, field::ask},
    motion::{Follow, HOVER, Motion, PRESS, Spring},
    sound::{self, Dial, MARKS, Sound},
};

/// With less way than this it was a click.
pub(crate) const TAP: f32 = 3.0;
/// So near the end of the fill it is taken where it is, and doesn't jump under the mouse.
const TAKE: f32 = 9.0;
/// A click so near a tenth means the tenth.
const NEAR: f32 = 0.022;
/// How far it gives way past its end.
pub(crate) const GIVES: f32 = 9.0;
const RESPONSE: f32 = 0.3245;
const DAMPING: f32 = 0.807;
/// The way to a place that was clicked, or to a value that came from elsewhere.
pub(super) const SWING: Motion = Motion::Spring { response: RESPONSE, damping: DAMPING };
/// Back from past the end.
const BACK: Motion = Motion::Spring { response: 0.3485, damping: 0.589 };
/// How far on a swing is in its first frame.
const FIRST: f32 = 0.012;
/// So near it is there.
const THERE: f32 = 2e-3;

pub(super) struct Hand {
    pub job: Rc<Job>,
    pub hover: Follow,
    pub grab: Follow,
    /// The mouse is where a click types.
    pub types: Follow,
    /// How many points it is longer than it is, to the left below zero.
    pub stretch: Follow,
    /// Where the fill ends, and how far what is drawn still is from there.
    base: f32,
    lag: Follow,
    press: Option<Press>,
    swing: Option<Swing>,
    pub typing: Option<(Entity<Field>, Subscription)>,
    /// This press only ended the typing.
    ends_typing: bool,
    keys: Option<Subscription>,
    pub was_drawn: bool,
    dial: Dial,
    /// Only the row swings, and lets it be heard.
    ticks: bool,
    _leaves: Subscription,
}

struct Press {
    from: Point<Pixels>,
    /// How far beside the end of the fill it was taken, if that is near.
    beside: Option<f32>,
    /// Once it pulls: the value, and whether anybody heard of another one.
    pulls: Option<(f32, bool)>,
    /// The second press of a double click has done what it does.
    is_spent: bool,
}

struct Swing {
    spring: Spring,
    to: f32,
    last: f32,
    clock: Option<Instant>,
}

/// What a frame of a swing comes to.
enum Step {
    Gone,
    There,
    On(Option<f32>),
}

/// Where things lie on a slider that is drawn.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub row: Bounds<Pixels>,
    /// From here on a click types.
    pub value: f32,
    /// What a click on the word at each end reaches.
    pub ends: Option<(f32, f32)>,
}

/// The share under `x`, for a row that begins at `left`, and how far past its end that is.
pub(crate) fn share_at(x: f32, left: f32, width: f32) -> (f32, f32) {
    let width = width.max(1.0);
    let share = (x - left) / width;
    let at = share.clamp(0.0, 1.0);
    (at, (share - at) * width)
}

/// How much it gives when a hand is so far past the end: less and less.
pub(crate) fn give(past: f32) -> f32 {
    GIVES * (past / 110.0).tanh()
}

/// Where a click at `share` goes.
pub(crate) fn meant(share: f32) -> f32 {
    let tenth = (share * 10.0).round() / 10.0;
    if (share - tenth).abs() <= NEAR { tenth } else { share }
}

impl Hand {
    pub fn new(job: Rc<Job>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Another app may be the one that hears where the mouse is let go.
        let leaves = cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                let own = cx.entity();
                window.defer(cx, move |window, cx| let_go(&own, window, cx));
            }
        });
        Self {
            base: job.scale.share(job.value),
            job,
            hover: Follow::new(0.0, HOVER),
            grab: Follow::new(0.0, PRESS),
            types: Follow::new(0.0, HOVER),
            stretch: Follow::new(0.0, BACK),
            lag: Follow::new(0.0, SWING),
            press: None,
            swing: None,
            typing: None,
            ends_typing: false,
            keys: None,
            was_drawn: false,
            dial: Dial::default(),
            ticks: false,
            _leaves: leaves,
        }
    }

    /// What is asked for in this frame. A value from elsewhere is swung over to.
    pub fn take(&mut self, job: Rc<Job>) {
        let share = job.scale.share(job.value);
        if !self.is_pulled() && self.swing.is_none() && share != self.base {
            // Less than anybody sees is no way to go.
            if (share - self.base).abs() < 1e-3 { self.base = share } else { self.jump(share, SWING) }
        }
        if job.is_disabled {
            self.drop_press();
            self.hover.to(0.0);
            self.types.to(0.0);
        }
        self.job = job;
    }

    /// Where the fill ends in this frame.
    pub fn shown(&mut self, window: &Window) -> f32 {
        (self.base + self.lag.now(window)).clamp(0.0, 1.0)
    }

    pub fn tick(&mut self, share: f32, cx: &App) {
        if self.ticks {
            self.dial.slide(share, cx);
            if self.lag.is_near(THERE) {
                self.ticks = false;
                sound::play(Sound::Land, cx);
            }
        }
    }

    /// It goes somewhere by itself, and what it says goes along.
    pub fn runs(&self) -> bool {
        self.lag.is_moving() && !self.is_pulled() && self.swing.is_none()
    }

    pub fn is_pulled(&self) -> bool {
        self.press.as_ref().is_some_and(|press| press.pulls.is_some())
    }

    pub fn is_down(&self) -> bool {
        self.press.is_some()
    }

    /// Whether it knows that already.
    pub fn points(&self, is_over: bool, types: bool) -> bool {
        (self.hover.target(), self.types.target()) == (f32::from(is_over), f32::from(types))
    }

    fn at(&self) -> f32 {
        (self.base + self.lag.at()).clamp(0.0, 1.0)
    }

    fn jump(&mut self, base: f32, motion: Motion) {
        let from = self.at();
        self.lag.set_motion(motion);
        self.lag.shift(from - base - self.lag.at());
        self.base = base;
    }

    fn drop_press(&mut self) -> Option<Press> {
        self.grab.to(0.0);
        self.stretch.to(0.0);
        self.press.take()
    }
}

fn tell(own: &Entity<Hand>, value: f32, phase: Phase, window: &mut Window, cx: &mut App) {
    if let Some(f) = own.read(cx).job.on_change.clone() {
        f(value, phase, window, cx);
    }
}

/// The mouse is on it or not, and over the value or not.
pub(super) fn point_at(own: &Entity<Hand>, is_over: bool, types: bool, window: &mut Window, cx: &mut App) {
    if is_over {
        sound::wake(cx);
    }
    if own.read(cx).points(is_over, types) {
        return;
    }
    own.update(cx, |own, cx| {
        own.hover.to(f32::from(is_over));
        own.types.to(f32::from(types));
        cx.notify();
    });
    listen(own, window, cx);
}

/// Hears the keys for as long as they mean something: arrows under the mouse, and any key ends a swing before others hear it.
fn listen(own: &Entity<Hand>, _: &mut Window, cx: &mut App) {
    let state = own.read(cx);
    let wants = state.swing.is_some() || (state.job.arrows.is_some() && state.hover.target() > 0.5);
    if wants && state.keys.is_none() {
        let weak = own.downgrade();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if let Some(own) = weak.upgrade() {
                hear(&own, event, window, cx);
            }
        });
        own.update(cx, |own, _| own.keys = Some(keys));
    } else if !wants && state.keys.is_some() {
        own.update(cx, |own, _| own.keys = None);
    }
}

fn hear(own: &Entity<Hand>, event: &KeystrokeEvent, window: &mut Window, cx: &mut App) {
    let state = own.read(cx);
    let (key, held) = (&event.keystroke.key, event.keystroke.modifiers);
    let way = match key.as_str() {
        "left" | "down" => -1.0,
        "right" | "up" => 1.0,
        _ => 0.0,
    };
    let has_keys = state.job.arrows.as_ref().is_some_and(|focus| focus.is_focused(window));
    let is_free = state.hover.target() > 0.5 && state.press.is_none() && state.typing.is_none();
    if way != 0.0 && has_keys && is_free && !held.platform && !held.control && !held.alt {
        let from = state.swing.as_ref().map_or(state.job.value, |swing| swing.to);
        let to = state.job.held(from + way * state.job.nudge * if held.shift { 10.0 } else { 1.0 });
        cx.stop_propagation();
        go(own, to, window, cx);
    } else {
        land(own, window, cx);
    }
}

/// Goes to a value, and whoever listens goes along. Until it is there it is one change.
pub(super) fn go(own: &Entity<Hand>, to: f32, window: &mut Window, cx: &mut App) {
    let state = own.read(cx);
    let job = state.job.clone();
    if state.swing.is_none() && to == job.value {
        // It may have been left between two steps.
        own.update(cx, |_, cx| cx.notify());
        return;
    }
    let share = job.scale.share(to);
    if !job.swings {
        return set(own, to, window, cx);
    }
    let is_new = own.update(cx, |own, cx| {
        cx.notify();
        if let Some(swing) = &mut own.swing {
            (swing.to, swing.spring.to) = (to, share);
            return false;
        }
        let at = own.at();
        own.base = at;
        own.dial.rest(at * MARKS);
        own.lag.snap(0.0);
        let mut spring = Spring::new(at, RESPONSE, DAMPING);
        spring.to = share;
        own.swing = Some(Swing { spring, to, last: job.value, clock: None });
        own.was_drawn = true;
        true
    });
    if is_new {
        listen(own, window, cx);
        follow(own.clone(), window);
    }
}

/// Is that value at once, and only the row goes there.
fn set(own: &Entity<Hand>, to: f32, window: &mut Window, cx: &mut App) {
    own.update(cx, |own, cx| {
        own.dial.rest(own.at() * MARKS);
        own.ticks = true;
        own.jump(own.job.scale.share(to), SWING);
        cx.notify();
    });
    tell(own, to, Phase::Done, window, cx);
}

fn follow(own: Entity<Hand>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        let now = Instant::now();
        let step = own.update(cx, |own, cx| {
            let was_drawn = std::mem::take(&mut own.was_drawn);
            let Some(swing) = &mut own.swing else { return Step::Gone };
            let gone = swing.clock.map_or(FIRST, |last| now.saturating_duration_since(last).as_secs_f32());
            swing.clock = Some(now);
            // A row that went away in the middle of it has nobody to swing for.
            if !was_drawn {
                return Step::There;
            }
            if !swing.spring.settle(gone, THERE) || swing.spring.at == swing.spring.to {
                sound::play(Sound::Land, cx);
                return Step::There;
            }
            own.base = swing.spring.at.clamp(0.0, 1.0);
            let value = own.job.at(own.base);
            let is_other = value != std::mem::replace(&mut swing.last, value);
            own.dial.slide(own.base, cx);
            cx.notify();
            Step::On(is_other.then_some(value))
        });
        match step {
            Step::Gone => {}
            Step::There => land(&own, window, cx),
            Step::On(value) => {
                if let Some(value) = value {
                    tell(&own, value, Phase::Changing, window, cx);
                }
                follow(own, window);
            }
        }
    });
}

/// A swing is where it was going, now.
pub(super) fn land(own: &Entity<Hand>, window: &mut Window, cx: &mut App) {
    let to = own.update(cx, |own, cx| {
        let swing = own.swing.take()?;
        own.jump(own.job.scale.share(swing.to), SWING);
        cx.notify();
        Some(swing.to)
    });
    if let Some(to) = to {
        tell(own, to, Phase::Done, window, cx);
        listen(own, window, cx);
    }
}

/// Before anybody else hears of the press.
pub(super) fn pressed_anywhere(own: &Entity<Hand>, is_over: bool, window: &mut Window, cx: &mut App) {
    let ends_typing = own.read(cx).typing.is_some();
    if ends_typing != own.read(cx).ends_typing {
        own.update(cx, |own, _| own.ends_typing = ends_typing);
    }
    if !is_over {
        land(own, window, cx);
    }
}

pub(super) fn down(own: &Entity<Hand>, place: Place, from: Point<Pixels>, count: usize, window: &mut Window, cx: &mut App) {
    if own.read(cx).ends_typing {
        return;
    }
    let standard = own.read(cx).job.standard.filter(|_| count == 2);
    own.update(cx, |own, cx| {
        let end = f32::from(place.row.left()) + own.at() * f32::from(place.row.size.width);
        let beside = f32::from(from.x) - end;
        let beside = (beside.abs() <= TAKE).then_some(beside);
        own.ticks = false;
        if own.swing.is_none() {
            own.dial.rest(own.at() * MARKS);
        }
        own.press = Some(Press { from, beside, pulls: None, is_spent: standard.is_some() });
        own.grab.to(1.0);
        cx.notify();
    });
    if let Some(standard) = standard {
        go(own, standard, window, cx);
    }
}

pub(super) fn moved(own: &Entity<Hand>, place: Place, to: Point<Pixels>, is_held: bool, window: &mut Window, cx: &mut App) {
    if !is_held {
        // The mouse was let go where nobody heard of it.
        return up(own, place, point(px(f32::MIN), px(f32::MIN)), window, cx);
    }
    let value = own.update(cx, |own, cx| {
        let job = own.job.clone();
        let is_pulled = own.is_pulled();
        let press = own.press.as_mut()?;
        let x = f32::from(to.x);
        if press.is_spent || (!is_pulled && (x - f32::from(press.from.x)).abs() < TAP) {
            return None;
        }
        let (share, past) = share_at(x - press.beside.unwrap_or(0.0), f32::from(place.row.left()), f32::from(place.row.size.width));
        let value = job.at(share);
        let (before, was_heard) =
            press.pulls.unwrap_or_else(|| (own.swing.as_ref().map_or(job.value, |swing| swing.last), own.swing.is_some()));
        let is_other = value != before;
        press.pulls = Some((value, was_heard || is_other));
        if !is_pulled {
            own.swing = None;
            own.jump(share, PRESS);
        }
        own.base = share;
        own.stretch.snap(give(past));
        own.dial.slide(share, cx);
        own.dial.push(share, past, cx);
        cx.notify();
        is_other.then_some(value)
    });
    if let Some(value) = value {
        tell(own, value, Phase::Changing, window, cx);
    }
}

pub(super) fn up(own: &Entity<Hand>, place: Place, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let Some(press) = own.update(cx, |own, cx| {
        own.ends_typing = false;
        let press = own.drop_press();
        if press.is_some() {
            cx.notify();
        }
        press
    }) else {
        return;
    };
    if let Some(pulled) = press.pulls {
        return end_pull(own, pulled, window, cx);
    }
    if press.is_spent || !place.row.contains(&at) {
        return;
    }
    let x = f32::from(at.x);
    if x >= place.value {
        land(own, window, cx);
        return begin_typing(own, window, cx);
    }
    let (share, _) = share_at(x, f32::from(place.row.left()), f32::from(place.row.size.width));
    let share = match place.ends {
        Some((first, _)) if x <= first => 0.0,
        Some((_, last)) if x >= last => 1.0,
        _ if press.beside.is_some_and(|beside| beside.abs() <= TAP) => return,
        _ => meant(share),
    };
    let to = own.read(cx).job.at(share);
    go(own, to, window, cx);
}

fn end_pull(own: &Entity<Hand>, (value, was_heard): (f32, bool), window: &mut Window, cx: &mut App) {
    // Between two steps it was the hand's, now it is the value's.
    own.update(cx, |own, _| own.jump(own.job.scale.share(value), SWING));
    if was_heard {
        tell(own, value, Phase::Done, window, cx);
    }
    listen(own, window, cx);
}

/// Nobody has it any more: it stays where it was pulled, and a swing is there.
fn let_go(own: &Entity<Hand>, window: &mut Window, cx: &mut App) {
    if own.read(cx).is_down() {
        let press = own.update(cx, |own, cx| {
            cx.notify();
            own.drop_press()
        });
        if let Some(pulled) = press.and_then(|press| press.pulls) {
            end_pull(own, pulled, window, cx);
        }
    }
    land(own, window, cx);
}

fn begin_typing(own: &Entity<Hand>, window: &mut Window, cx: &mut App) {
    let job = own.read(cx).job.clone();
    let words = SharedString::from((job.format)(job.value));
    let is_percent = words.ends_with('%');
    let weak = own.downgrade();
    let typing = ask(words, window, cx, move |typed, window, cx| {
        let Some(own) = weak.upgrade() else { return };
        let (job, is_pressed) = own.update(cx, |own, cx| {
            own.typing = None;
            cx.notify();
            (own.job.clone(), own.ends_typing)
        });
        let value = typed.and_then(|text| match &job.parse {
            Some(parse) => parse(&text),
            None => read(&text).map(|value| if is_percent { value / 100.0 } else { value }),
        });
        match value.map(|value| job.held(value)) {
            // What was pressed comes next, and this must be over by then.
            Some(value) if is_pressed && value != job.value => set(&own, value, window, cx),
            Some(value) => go(&own, value, window, cx),
            None => {}
        }
    });
    own.update(cx, |own, cx| {
        own.typing = Some(typing);
        cx.notify();
    });
}
