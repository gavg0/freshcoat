//! Whether a pointer means a strip or only passes over it.

use crate::Tool;

/// So long, in seconds, it has to rest over a strip.
const REST: f64 = 0.09;
/// Closer together than this it rests: a hand is never quite still.
const STILL: f32 = 1.5;
/// So far to the side it has to go, and so much more than up or down.
const ACROSS: f32 = 12.0;
const SIDEWAYS: f32 = 1.5;
/// After an arrow key the pointer has to move this far before it counts again.
const AWAKE: f32 = 4.0;
/// Whoever scrolls doesn't point, also shortly after.
const AFTER_SCROLL: f64 = 0.16;

type At = (f32, f32);

#[derive(Clone, Copy, Debug, Default)]
pub struct Aim {
    over: Option<Tool>,
    at: Option<At>,
    /// Where it began to rest, and when.
    still: Option<(At, f64)>,
    /// Where this stretch to the side began.
    from: At,
    asleep: bool,
    blocked: f64,
}

impl Aim {
    /// The pointer moved. `over` is the tool there once everything is at rest, `is_free` false while something else has the
    /// pointer: a button, a menu, something carried. Returns the tool that is meant.
    pub fn moved(&mut self, at: At, over: Option<Tool>, open: Tool, is_free: bool, now: f64) -> Option<Tool> {
        if self.asleep {
            let (dx, dy) = self.at.map_or((0.0, 0.0), |last| (at.0 - last.0, at.1 - last.1));
            if self.at.is_some() && dx.hypot(dy) < AWAKE {
                return None;
            }
            self.asleep = false;
            self.begin(at, over, now);
            return None;
        }
        if !is_free || now < self.blocked {
            self.rest();
            self.at = Some(at);
            return None;
        }
        let (last, was_over) = (self.at.replace(at), std::mem::replace(&mut self.over, over));
        let Some(tool) = over.filter(|tool| *tool != open) else {
            (self.still, self.from) = (None, at);
            return None;
        };
        let (dx, dy) = last.map_or((0.0, 0.0), |last| (at.0 - last.0, at.1 - last.1));
        let is_sideways = |x: f32, y: f32| x.abs() > SIDEWAYS * y.abs();
        if was_over != over {
            self.still = Some((at, now));
            self.from = at;
            // Out of the tool beside it. From below or from the bar it comes in at an edge that says nothing.
            return (was_over.is_some() && is_sideways(dx, dy)).then_some(tool);
        }
        if !is_sideways(dx, dy) && dx.hypot(dy) > 0.5 {
            self.from = at;
        } else if (at.0 - self.from.0).abs() >= ACROSS && is_sideways(at.0 - self.from.0, at.1 - self.from.1) {
            return Some(tool);
        }
        match self.still {
            Some((there, since)) if (at.0 - there.0).hypot(at.1 - there.1) <= STILL => (now - since >= REST).then_some(tool),
            _ => {
                self.still = Some((at, now));
                None
            }
        }
    }

    /// Nobody moved it. Returns the tool it has rested on long enough.
    pub fn waited(&mut self, open: Tool, is_free: bool, now: f64) -> Option<Tool> {
        if self.asleep || !is_free || now < self.blocked {
            return None;
        }
        let (_, since) = self.still?;
        self.over.filter(|tool| *tool != open && now - since >= REST - 1e-3)
    }

    /// How long until `waited` may say something.
    pub fn wait(&self, open: Tool, now: f64) -> Option<f64> {
        let (_, since) = self.still.filter(|_| !self.asleep && self.over.is_some_and(|over| over != open))?;
        Some((since + REST - now).max(0.0))
    }

    /// The strip under the pointer, before it is meant: it answers a little.
    pub fn over(&self, open: Tool) -> Option<Tool> {
        self.over.filter(|over| *over != open && !self.asleep)
    }

    fn begin(&mut self, at: At, over: Option<Tool>, now: f64) {
        (self.at, self.over, self.from, self.still) = (Some(at), over, at, Some((at, now)));
    }

    fn rest(&mut self) {
        (self.over, self.still) = (None, None);
        if let Some(at) = self.at {
            self.from = at;
        }
    }

    /// The keys chose. What lies under a pointer that rests means nothing.
    pub fn sleep(&mut self) {
        self.asleep = true;
        self.still = None;
    }

    pub fn scrolled(&mut self, now: f64) {
        self.rest();
        self.blocked = now + AFTER_SCROLL;
    }

    /// The pointer is out of the window.
    pub fn left(&mut self) {
        (self.over, self.at, self.still) = (None, None, None);
    }
}
