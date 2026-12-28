use std::time::{Duration, Instant};

/// Which tip is up, and which of how many it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Up {
    /// Its number in the page's order.
    pub tip: usize,
    pub at: usize,
    pub of: usize,
}

/// One visit to a page: the tips nobody knows yet, one after the other. It knows neither the window nor the time of day, so
/// it is told what is on screen and when.
#[derive(Debug)]
pub struct Walk {
    up: Option<usize>,
    at: usize,
    /// What this visit shows, with what was read already.
    counted: Vec<usize>,
    not_before: Instant,
    is_held: bool,
    wakes: Option<Instant>,
}

impl Walk {
    /// From when a page opens until its first tip.
    pub const SETTLES: Duration = Duration::from_millis(1000);
    /// Between two tips, and after whatever held them back.
    pub const BREATH: Duration = Duration::from_millis(600);

    /// The page opens, or you come back to it.
    pub fn new(now: Instant) -> Self {
        Self { up: None, at: 0, counted: Vec::new(), not_before: now + Self::SETTLES, is_held: false, wakes: None }
    }

    /// Looks around. `on_screen` are the tips whose control is there, `knows` the ones that were read, whenever that was.
    /// `is_held` while something is open that wants all the attention.
    pub fn step(&mut self, now: Instant, on_screen: &[usize], knows: impl Fn(usize) -> bool, is_held: bool) -> Option<Up> {
        let is_there = |tip: &usize| on_screen.contains(tip) && !knows(*tip);
        self.wakes = None;
        if self.up.is_some_and(|up| is_held || !is_there(&up)) {
            self.up = None;
            self.not_before = now + Self::BREATH;
        }
        if is_held {
            self.is_held = true;
            return None;
        }
        if std::mem::take(&mut self.is_held) {
            self.not_before = self.not_before.max(now + Self::BREATH);
        }
        if self.up.is_none() {
            let next = on_screen.iter().copied().filter(is_there).min()?;
            if now < self.not_before {
                self.wakes = Some(self.not_before);
                return None;
            }
            self.up = Some(next);
            self.at = self.counted.iter().filter(|tip| knows(**tip)).count() + 1;
        }
        for tip in on_screen.iter().copied().filter(is_there) {
            if !self.counted.contains(&tip) {
                self.counted.push(tip);
            }
        }
        // One whose control went away doesn't count, unless it was read before.
        self.counted.retain(|tip| knows(*tip) || on_screen.contains(tip));
        self.up.map(|tip| Up { tip, at: self.at, of: self.counted.len() })
    }

    /// When to look again, if nothing else happens.
    pub fn wakes(&self) -> Option<Instant> {
        self.wakes
    }
}
