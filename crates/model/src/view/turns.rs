//! What a view that follows a hand is at: which drawings it asked for, and which of them it still wants to see.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// The drawing thread counts its wishes. A drag is faster than the drawing, so a draft of a few steps ago still shows where
/// the hand was; the sharp one only counts for the last step.
#[derive(Debug, Default)]
pub(super) struct Turns {
    asked: u64,
    shown: u64,
    follows: bool,
}

impl Turns {
    /// False: that one was asked for before, and nothing new is drawn for it.
    pub fn ask(&mut self, wish: u64) -> bool {
        let is_new = wish > self.asked;
        let was_following = std::mem::replace(&mut self.follows, true);
        self.asked = self.asked.max(wish);
        is_new || was_following
    }

    /// Something else is shown from now on: what is still on its way is about the picture before.
    pub fn leave(&mut self) {
        (self.shown, self.follows) = (self.asked, false);
    }

    pub fn asked(&self) -> u64 {
        self.asked
    }

    pub fn wants(&self, wish: u64, is_sharp: bool) -> bool {
        self.follows && if is_sharp { wish == self.asked } else { wish > self.shown }
    }

    /// Whether it is the newest one.
    pub fn show(&mut self, wish: u64) -> bool {
        self.shown = wish;
        wish == self.asked
    }
}

/// From a wish to the frame that shows its draft.
#[derive(Default)]
pub(super) struct Delays {
    asked: VecDeque<(u64, Instant)>,
    /// On its way to the screen.
    put: Option<u64>,
    took: VecDeque<Duration>,
}

impl Delays {
    const MOST: usize = 600;

    pub fn ask(&mut self, wish: u64) {
        if self.asked.back().is_none_or(|(last, _)| *last < wish) {
            self.asked.push_back((wish, Instant::now()));
        }
        let extra = self.asked.len().saturating_sub(Self::MOST);
        self.asked.drain(..extra);
    }

    pub fn put(&mut self, wish: u64, is_sharp: bool) {
        self.put = (!is_sharp).then_some(wish);
    }

    pub fn painted(&mut self) {
        let Some(wish) = self.put.take() else { return };
        if let Some((_, at)) = self.asked.iter().find(|(asked, _)| *asked == wish) {
            self.took.push_back(at.elapsed());
        }
        self.asked.retain(|(asked, _)| *asked > wish);
        let extra = self.took.len().saturating_sub(Self::MOST);
        self.took.drain(..extra);
    }

    pub fn take(&mut self) -> Vec<Duration> {
        self.took.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_faster_than_the_drawing_shows_every_draft() {
        let mut turns = Turns::default();
        for wish in 1..=9 {
            assert!(turns.ask(wish));
        }
        // The hand is at 9 when the draft of step 3 comes.
        assert!(turns.wants(3, false) && !turns.show(3));
        assert!(!turns.wants(2, false) && !turns.wants(3, false) && turns.wants(7, false));
        assert!(!turns.wants(3, true), "a late sharp one is of another picture");
        assert!(turns.wants(9, false) && turns.show(9) && turns.wants(9, true));
    }

    #[test]
    fn a_jump_forgets_what_is_on_its_way() {
        let mut turns = Turns::default();
        turns.ask(4);
        turns.leave();
        assert!(!turns.wants(4, false) && !turns.wants(4, true));
        // Back at the same picture the thread has nothing new to draw.
        assert!(!turns.ask(4));
        assert!(turns.ask(5) && turns.wants(5, false) && !turns.wants(4, false));
    }

    #[test]
    fn delays_count_to_the_paint_of_a_draft() {
        let mut delays = Delays::default();
        (1..=5).for_each(|wish| delays.ask(wish));
        delays.put(3, false);
        delays.painted();
        delays.painted();
        delays.put(5, true);
        delays.painted();
        assert_eq!(delays.take().len(), 1);
        assert!(delays.take().is_empty());
    }
}
