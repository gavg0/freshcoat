use std::time::Instant;

use gpui::Window;

use super::{Motion, Spring};

/// How far a quick one is in its first frame, in seconds: otherwise that frame would look like the one before.
const FIRST: f32 = 0.016;

/// A value that follows its target. Lives in an entity's state: give it a target whenever that changes and ask for its
/// value while rendering; it asks for the next frame itself for as long as it moves.
#[derive(Clone, Copy, Debug)]
pub struct Follow {
    at: f32,
    speed: f32,
    to: f32,
    motion: Motion,
    /// Where an ease began, how fast it was there and how long ago that is.
    from: (f32, f32, f32),
    /// Close enough to count as arrived, by how far it had to go.
    within: f32,
    /// When it was stepped last. It starts with the first frame after a new target, not with the target.
    clock: Option<Instant>,
}

impl Follow {
    pub fn new(at: f32, motion: Motion) -> Self {
        Self { at, speed: 0.0, to: at, motion, from: (at, 0.0, 0.0), within: 1e-4, clock: None }
    }

    /// Goes there from now on. The same target again changes nothing.
    pub fn to(&mut self, to: f32) {
        if to != self.to && to.is_finite() {
            self.head(to);
        }
    }

    /// Goes there another way than it was made with, and keeps that way.
    pub fn to_with(&mut self, to: f32, motion: Motion) {
        if to != self.to {
            self.set_motion(motion);
            self.to(to);
        }
    }

    pub fn set_motion(&mut self, motion: Motion) {
        if motion != self.motion {
            self.motion = motion;
            self.from = (self.at, self.speed, 0.0);
        }
    }

    fn head(&mut self, to: f32) {
        if !self.is_moving() {
            self.clock = None;
        }
        let at_once = match self.motion {
            Motion::EaseOut(seconds) if self.speed == 0.0 => Some(seconds),
            // Also on its way the other way: it turns round instead of slowing down first. And when it is there already it stops:
            // a pointer that came and went between two frames was never seen.
            Motion::Quick { up, down } => Some(if to > self.at { up } else { down }),
            _ => None,
        };
        if let Some(seconds) = at_once {
            self.speed = 2.0 * (to - self.at) / seconds.max(1e-3);
        }
        self.from = (self.at, self.speed, 0.0);
        self.within = ((to - self.at).abs() * 1e-3).clamp(1e-4, 0.05);
        self.to = to;
    }

    /// Nobody sees any more that it isn't there yet.
    pub(crate) fn is_near(&self, within: f32) -> bool {
        (self.at - self.to).abs() < within && self.speed.abs() < within * 12.0
    }

    /// Is there at once.
    pub fn snap(&mut self, at: f32) {
        *self = Self::new(at, self.motion);
    }

    /// Goes on from this speed, in units a second: what a hand leaves behind that lets go.
    pub fn push(&mut self, speed: f32) {
        self.speed = speed;
        self.head(self.to);
        self.within = self.within.max((speed.abs() * 1e-4).min(0.05));
    }

    /// Is moved over by hand and goes on to its target from there, as fast as it was.
    pub fn shift(&mut self, by: f32) {
        if by != 0.0 {
            let clock = self.clock.filter(|_| self.is_moving());
            self.at += by;
            self.head(self.to);
            self.clock = clock;
        }
    }

    /// The value for this frame.
    pub fn now(&mut self, window: &Window) -> f32 {
        self.at_time(Instant::now());
        if self.is_moving() {
            window.request_animation_frame();
        }
        self.at
    }

    pub(crate) fn at_time(&mut self, now: Instant) -> f32 {
        if self.is_moving() {
            let begins = if matches!(self.motion, Motion::Quick { .. }) { FIRST } else { 0.0 };
            let dt = self.clock.map_or(begins, |last| now.saturating_duration_since(last).as_secs_f32());
            self.step(dt);
            self.clock = Some(now);
        }
        self.at
    }

    /// Goes on by so many seconds.
    pub fn step(&mut self, dt: f32) -> f32 {
        if !self.is_moving() || dt <= 0.0 {
            return self.at;
        }
        match self.motion {
            Motion::Spring { response, damping } => {
                let mut spring = Spring { at: self.at, speed: self.speed, to: self.to, response, damping };
                spring.settle(dt, self.within);
                (self.at, self.speed) = (spring.at, spring.speed);
            }
            Motion::Ease(_) | Motion::EaseOut(_) | Motion::Quick { .. } => {
                let (from, speed, gone) = self.from;
                let seconds = match self.motion {
                    Motion::Quick { up, .. } if self.to > from => up,
                    Motion::Quick { down: seconds, .. } | Motion::Ease(seconds) | Motion::EaseOut(seconds) => seconds,
                    Motion::Spring { .. } => 0.0,
                };
                let gone = gone + dt;
                self.from.2 = gone;
                if gone >= seconds {
                    (self.at, self.speed) = (self.to, 0.0);
                } else {
                    (self.at, self.speed) = glide(from, speed * seconds, self.to, gone / seconds);
                    self.speed /= seconds;
                }
            }
        }
        self.at
    }

    /// The value of the last frame.
    pub fn at(&self) -> f32 {
        self.at
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn is_moving(&self) -> bool {
        self.at != self.to || self.speed != 0.0
    }
}

/// The curve from one place and speed to another place and standstill, and how fast it is there.
fn glide(from: f32, speed: f32, to: f32, t: f32) -> (f32, f32) {
    let (t2, t3, way) = (t * t, t * t * t, to - from);
    (from + way * (3.0 * t2 - 2.0 * t3) + speed * (t3 - 2.0 * t2 + t), way * 6.0 * (t - t2) + speed * (3.0 * t2 - 4.0 * t + 1.0))
}
