//! Where the introduction is: one number from the first scene to the last. Buttons and keys play it on, fingers on the trackpad
//! pull it, and when they let go it springs to the scene it was thrown at.

use std::collections::VecDeque;

use freshcoat_ui::{Follow, Motion};

use crate::scene::LAST;

/// How long the way out of each scene plays, in seconds.
const PLAYS: [f32; LAST] = [1.75, 1.9, 2.2, 2.1, 1.8];
/// Every scene more that is still to go makes it that much longer: whoever presses on quickly wants to get there.
const MORE: f32 = 0.45;
/// Without a swing, and no faster than its first moment.
const RESPONSE: f32 = 1.05;
const OMEGA: f32 = std::f32::consts::TAU / RESPONSE;
/// Of the window's height: scrolling that far is one scene.
const REACH: f32 = 0.6;
/// Let go past this it goes on to the scene.
const ENOUGH: f32 = 1.0 / 3.0;
/// Or with this much speed, in scenes a second.
const THROWN: f32 = 0.55;
/// The fingers' speed is that of their last moments. Were they still for `STILL` before they let go, it is none.
const LATELY: f64 = 0.08;
const STILL: f64 = 0.06;
/// So many points tell whether the fingers go up and down or sideways.
const DECIDED: f32 = 4.0;
/// A pull that says nothing for so long goes on to its scene by itself: macOS doesn't always tell that the fingers are gone.
pub const PAUSE: f64 = 1.0;
/// Momentum follows the fingers at once, and its gaps are only those of a busy Mac. What comes later than this without fingers is
/// a smooth wheel.
const TRAILS: f64 = 1.0;
/// Between two pushes of a smooth wheel.
const QUIET: f64 = 0.3;
/// Two events of one notch.
const NOTCH: f64 = 0.05;
/// How far a wheel without notches has to turn for a scene.
const TURNED: f32 = 24.0;
/// Words are gone as soon as the picture breaks, and come up when the next one has mostly arrived.
const BREAKS: f32 = 0.06;
const ARRIVES: f32 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fingers {
    Down,
    /// Also what follows after them: macOS's momentum looks the same.
    Move,
    Up,
}

/// A scroll as the window gets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    /// In points, from a trackpad or a smooth wheel.
    Points(Fingers, [f32; 2]),
    Notch([f32; 2]),
}

#[derive(Debug)]
struct Pull {
    since: f64,
    /// The scene it began on, or the one the window was on its way to.
    from: usize,
    scrolled: [f32; 2],
    axis: Option<usize>,
    travel: f32,
    lately: VecDeque<(f64, f32)>,
}

#[derive(Debug, Default)]
enum Hand {
    #[default]
    None,
    /// Two fingers are on the trackpad, and since when. They have it from the first point they move.
    Rests(f64),
    Pulls(Pull),
    /// They rested for so long that the window went on without them. If they move again they have it back.
    Paused(Pull),
    /// They are still there, but something else has moved the window on: what is left of this gesture counts for nothing.
    Spent,
    /// The fingers are gone, and since when nothing came after them.
    After(f64),
}

pub struct Place {
    at: Follow,
    target: usize,
    hand: Hand,
    notched: f64,
    /// A smooth one: when it turned last, how far, and how far back since.
    wheel: (f64, f32, f32),
    /// The lab holds it between two scenes.
    pinned: bool,
}

impl Place {
    pub fn new() -> Self {
        let at = Follow::new(0.0, Motion::Ease(PLAYS[0]));
        Self { at, target: 0, hand: Hand::None, notched: f64::NEG_INFINITY, wheel: (f64::NEG_INFINITY, 0.0, 0.0), pinned: false }
    }

    /// Turned round in the middle of a throw it can swing a hair past either end, where no scene is.
    pub fn at(&self) -> f32 {
        self.at.at().clamp(0.0, LAST as f32)
    }

    /// Where it goes, or would go if the fingers let go now.
    pub fn going(&self) -> usize {
        match &self.hand {
            Hand::Pulls(pull) => self.thrown(pull, 0.0),
            _ => self.target,
        }
    }

    pub fn is_held(&self) -> bool {
        self.pinned || matches!(self.hand, Hand::Pulls(_))
    }

    pub fn is_moving(&self) -> bool {
        self.is_held() || self.at.is_moving()
    }

    /// The window rests on it.
    pub fn is_on(&self, scene: usize) -> bool {
        !self.is_moving() && self.target == scene
    }

    /// Its words are up.
    pub fn is_told(&self, scene: usize) -> bool {
        let off = (self.at() - scene as f32).abs();
        let leaves = matches!(&self.hand, Hand::Pulls(pull) if pull.from == scene) || self.pinned;
        self.going() == scene && off < if leaves { BREAKS } else { ARRIVES }
    }

    pub fn step(&mut self, dt: f32) {
        if self.is_held() {
            return;
        }
        self.at.step(dt);
        let to = self.target as f32;
        // The end of a way is exact, or a last hundredth of a picture would hang about.
        if self.at.is_moving() && (self.at() - to).abs() < 0.0008 && self.at.speed().abs() < 0.03 {
            self.at.snap(to);
        }
    }

    pub fn go(&mut self, scene: usize) {
        let scene = scene.min(LAST);
        let was_pulled = matches!(self.hand, Hand::Pulls(_));
        if matches!(self.hand, Hand::Pulls(_) | Hand::Paused(_)) {
            self.hand = Hand::Spent;
        }
        if !was_pulled && scene == self.target && !self.pinned {
            return;
        }
        (self.target, self.pinned) = (scene, false);
        let left = scene as f32 - self.at();
        let way = self.at().min(scene as f32) as usize;
        let mut seconds = PLAYS[way.min(LAST - 1)] + MORE * (left.abs() - 1.0);
        // From the speed it has it may not swing over.
        let mut speed = self.at.speed();
        if speed * left.signum() > 0.0 {
            seconds = seconds.min(2.9 * left / speed);
        } else {
            // Turned round it swings on for a while, but not up to an end.
            let room = if speed > 0.0 { LAST as f32 - self.at() } else { self.at() };
            let most = swing(left.abs(), room) / seconds;
            speed = speed.clamp(-most, most);
        }
        self.head(Motion::Ease(seconds), speed);
    }

    pub fn next(&mut self) {
        self.turn_to(1.0);
    }

    pub fn back(&mut self) {
        self.turn_to(-1.0);
    }

    /// In the middle of a pull it only ends that one: on to where the fingers were going, or back to where they came from.
    fn turn_to(&mut self, way: f32) {
        let is_against = matches!(&self.hand, Hand::Pulls(pull) if (self.at() - pull.from as f32) * way < 0.0);
        self.go(if is_against { self.target } else { (self.target as f32 + way).clamp(0.0, LAST as f32) as usize });
    }

    fn head(&mut self, motion: Motion, speed: f32) {
        let mut follow = Follow::new(self.at(), motion);
        follow.to(self.target as f32);
        follow.push(speed);
        self.at = follow;
    }

    /// The fingers can be gone without having said so: the window lost them. A mouse can't move under two fingers. Whether that
    /// ended a pull.
    pub fn let_go(&mut self, now: f64) -> bool {
        let was_pulled = matches!(self.hand, Hand::Pulls(_));
        match self.hand {
            Hand::Pulls(_) | Hand::Paused(_) | Hand::Spent => self.release(now),
            Hand::Rests(_) => self.hand = Hand::None,
            Hand::None | Hand::After(_) => {}
        }
        was_pulled
    }

    /// To be asked `PAUSE` after every scroll. Whether the pull was over.
    pub fn pause(&mut self, now: f64) -> bool {
        // A clock of the window's is never quite on time.
        if !matches!(&self.hand, Hand::Pulls(pull) if now - pull.since >= PAUSE - 0.01) {
            return false;
        }
        if let Hand::Pulls(pull) = std::mem::take(&mut self.hand) {
            self.settle(&pull, 0.0);
            self.hand = Hand::Paused(pull);
        }
        true
    }

    /// Whether this still belongs to a gesture that began here, for whoever doesn't want it any more.
    pub fn trails(&mut self, scroll: Scroll, now: f64) -> bool {
        let Scroll::Points(fingers, _) = scroll else { return false };
        let is_ours = match self.hand {
            _ if fingers == Fingers::Down => false,
            Hand::None => false,
            Hand::Rests(since) => now - since < PAUSE,
            Hand::After(last) => now - last < TRAILS,
            _ => true,
        };
        self.hand = match fingers {
            _ if !is_ours => Hand::None,
            Fingers::Up => Hand::After(now),
            _ if matches!(self.hand, Hand::After(_)) => Hand::After(now),
            _ => return true,
        };
        is_ours
    }

    /// `high` is the window's height, `now` any clock in seconds.
    pub fn scroll(&mut self, scroll: Scroll, high: f32, now: f64) {
        match scroll {
            Scroll::Notch(delta) => {
                let way = delta[longer(delta)];
                if way != 0.0 && now - std::mem::replace(&mut self.notched, now) > NOTCH {
                    self.turn(way);
                }
            }
            Scroll::Points(Fingers::Down, delta) => {
                // The end of the one before got lost.
                if let Hand::Pulls(pull) = std::mem::replace(&mut self.hand, Hand::Rests(now)) {
                    self.settle(&pull, 0.0);
                }
                self.pull(delta, high, now);
            }
            Scroll::Points(Fingers::Up, delta) => {
                self.pull(delta, high, now);
                self.release(now);
            }
            Scroll::Points(Fingers::Move, delta) => match &mut self.hand {
                Hand::Rests(since) if now - *since < PAUSE => self.pull(delta, high, now),
                Hand::Pulls(_) | Hand::Paused(_) => self.pull(delta, high, now),
                Hand::Spent => {}
                Hand::After(last) if now - *last < TRAILS => *last = now,
                // Fingers that rest and then move begin once more. Without that they were lifted, and this is a wheel.
                Hand::Rests(_) | Hand::After(_) | Hand::None => {
                    self.hand = Hand::None;
                    self.smooth_wheel(delta, now);
                }
            },
        }
    }

    fn turn(&mut self, way: f32) {
        if way < 0.0 { self.next() } else { self.back() }
    }

    /// One push of it is one scene, however far it runs on.
    fn smooth_wheel(&mut self, delta: [f32; 2], now: f64) {
        let (last, turned, back) = self.wheel;
        let (turned, back) = if now - last < QUIET { (turned, back) } else { (0.0, 0.0) };
        let by = delta[longer(delta)];
        let is_against = turned.abs() >= TURNED && turned * by < 0.0;
        // A push can tremble a little. Only as much as another push is one the other way.
        if is_against && (back + by).abs() < TURNED {
            self.wheel = (now, turned, back + by);
            return;
        }
        let more = if is_against { back + by } else { turned + by };
        self.wheel = (now, more, 0.0);
        if (is_against || turned.abs() < TURNED) && more.abs() >= TURNED {
            self.turn(more);
        }
    }

    fn pull(&mut self, delta: [f32; 2], high: f32, now: f64) {
        if delta == [0.0; 2] {
            return;
        }
        self.hand = match std::mem::take(&mut self.hand) {
            Hand::Rests(_) => {
                self.pinned = false;
                // Caught on its way it goes on from there: one flick more is one scene more.
                let from = self.target;
                Hand::Pulls(Pull { since: now, from, scrolled: [0.0; 2], axis: None, travel: 0.0, lately: VecDeque::new() })
            }
            Hand::Paused(pull) => {
                self.target = pull.from;
                Hand::Pulls(Pull { travel: self.at() - pull.from as f32, lately: VecDeque::new(), ..pull })
            }
            hand => hand,
        };
        let at = self.at();
        let Hand::Pulls(pull) = &mut self.hand else { return };
        pull.since = now;
        pull.scrolled = [pull.scrolled[0] + delta[0], pull.scrolled[1] + delta[1]];
        if pull.axis.is_none() && pull.scrolled[longer(pull.scrolled)].abs() >= DECIDED {
            pull.axis = Some(longer(pull.scrolled));
        }
        let by = -delta[pull.axis.unwrap_or(longer(pull.scrolled))] / (REACH * high.max(1.0));
        let [first, last] = [pull.from.saturating_sub(1), (pull.from + 1).min(LAST)];
        // After several quick presses the window can be further away than that.
        let to = (at + by).clamp((first as f32).min(at), (last as f32).max(at));
        pull.travel += to - at;
        pull.lately.push_back((now, to));
        while pull.lately.len() > 2 && now - pull.lately[1].0 > LATELY {
            pull.lately.pop_front();
        }
        self.at.snap(to);
    }

    fn release(&mut self, now: f64) {
        if let Hand::Pulls(pull) = std::mem::replace(&mut self.hand, Hand::After(now)) {
            self.settle(&pull, speed(&pull.lately, now));
        }
    }

    fn settle(&mut self, pull: &Pull, speed: f32) {
        self.target = self.thrown(pull, speed);
        let left = self.target as f32 - self.at();
        let most = OMEGA * left.abs() * 0.96;
        self.head(Motion::Spring { response: RESPONSE, damping: 1.0 }, speed.clamp(-most, most));
    }

    /// The scene a pull ends on that lets go with this speed.
    fn thrown(&self, pull: &Pull, speed: f32) -> usize {
        let off = self.at() - pull.from as f32;
        let on = if speed.abs() >= THROWN {
            // Against the way it came from, it is only taken back.
            if speed * pull.travel > 0.0 { speed.signum() } else { 0.0 }
        } else if off.abs() > ENOUGH {
            off.signum()
        } else {
            0.0
        };
        (pull.from as f32 + on).clamp(0.0, LAST as f32) as usize
    }

    /// Between two scenes, until something else is asked for.
    pub fn pin(&mut self, share: f32) {
        let from = if self.pinned { self.at() as usize } else { self.target.min(LAST - 1) };
        (self.pinned, self.target) = (true, from + usize::from(share > ENOUGH));
        self.at.snap(from as f32 + share.clamp(0.0, 0.999));
    }

    pub fn unpin(&mut self) {
        if std::mem::take(&mut self.pinned) {
            self.head(Motion::Spring { response: RESPONSE, damping: 1.0 }, 0.0);
        }
    }
}

fn longer(delta: [f32; 2]) -> usize {
    usize::from(delta[1].abs() >= delta[0].abs())
}

/// The most speed, times the seconds an ease takes, that swings on for no more than `room` before it turns round to go `left`.
fn swing(left: f32, room: f32) -> f32 {
    // It is furthest at t = s / (3s + 6 left), and there it has got left * t² (3 - t) / (1 - 3t). The 3 - t counts as 3 here.
    let share = room.max(0.0) / left.max(1e-3);
    let t = ((9.0 * share * share + 12.0 * share).sqrt() - 3.0 * share) / 6.0;
    6.0 * left * t / (1.0 - 3.0 * t).max(1e-3)
}

fn speed(lately: &VecDeque<(f64, f32)>, now: f64) -> f32 {
    match (lately.front(), lately.back()) {
        (Some(first), Some(last)) if now - last.0 < STILL && last.0 > first.0 => (last.1 - first.1) / (last.0 - first.0) as f32,
        _ => 0.0,
    }
}
