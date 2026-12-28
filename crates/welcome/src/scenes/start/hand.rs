//! Whether a click is meant for what lies under the pointer now. Continue goes and a picture lies in its place, that goes and
//! "Open Freshcoat" does: whoever clicks once more there means what was there before.

use gpui::{Pixels, Point, px};

/// So far it moves on purpose, in points, or it has seen for so long what lies under it, in seconds.
const MOVED: Pixels = px(6.0);
const SEEN: f32 = 0.6;

#[derive(Clone, Copy, Debug, Default)]
pub struct Hand {
    at: Point<Pixels>,
    from: Point<Pixels>,
    rested: f32,
    is_free: bool,
    has_moved: bool,
}

impl Hand {
    /// Something else lies under it from here on.
    pub fn lands(&mut self) {
        *self = Self { at: self.at, from: self.at, rested: 0.0, is_free: false, has_moved: false };
    }

    pub fn step(&mut self, at: Point<Pixels>, dt: f32) {
        self.at = at;
        self.rested += dt;
        self.has_moved |= (at - self.from).magnitude() >= f64::from(MOVED);
        self.is_free |= self.rested >= SEEN || self.has_moved;
    }

    /// Whether this one counts. One that doesn't begins the wait anew, so clicking on and on never gets through.
    pub fn press(&mut self, at: Point<Pixels>) -> bool {
        self.step(at, 0.0);
        if !self.is_free {
            self.lands();
        }
        self.is_free
    }

    pub fn is_free(&self) -> bool {
        self.is_free
    }

    /// It points at something, and doesn't only lie where it was.
    pub fn has_moved(&self) -> bool {
        self.has_moved
    }
}

#[cfg(test)]
mod tests {
    use gpui::point;

    use super::*;

    const HERE: Point<Pixels> = point(px(1300.0), px(820.0));

    fn landed() -> Hand {
        let mut hand = Hand::default();
        hand.step(HERE, 0.1);
        hand.lands();
        hand
    }

    #[test]
    fn a_click_right_after_it_landed_does_nothing_and_neither_does_the_next_one() {
        let mut hand = landed();
        for _ in 0..12 {
            assert!(!hand.press(HERE + point(px(1.0), px(-2.0))));
            (0..30).for_each(|_| hand.step(HERE, 1.0 / 60.0));
        }
        (0..8).for_each(|_| hand.step(HERE, 1.0 / 60.0));
        assert!(hand.press(HERE), "it has seen what is there");
    }

    #[test]
    fn whoever_moves_can_click_at_once() {
        let mut hand = landed();
        assert!(hand.press(HERE + point(px(-5.0), px(5.0))));
        let mut hand = landed();
        hand.step(HERE + point(px(0.0), px(9.0)), 0.01);
        hand.step(HERE, 0.01);
        assert!(hand.is_free() && hand.press(HERE), "and may come back");
    }
}
