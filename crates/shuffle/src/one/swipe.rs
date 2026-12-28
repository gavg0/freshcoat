//! A hand on the picture: two fingers or the mouse pull it sideways, and how it is let go says what becomes of it.

use std::collections::VecDeque;

/// So many points tell whether a hand goes sideways or up and down.
const DECIDED: f32 = 5.0;
/// Let go past this share of the window's width, it goes.
const ENOUGH: f32 = 0.17;
/// Or with this much speed, in widths a second, and at least this far.
const FLICK: f32 = 0.55;
const FLICKED: f32 = 0.012;
/// The speed is that of the last moments. A hand that was still for `STILL` before it let go has none.
const LATELY: f64 = 0.08;
const STILL: f64 = 0.06;
/// macOS's momentum follows the fingers without a gap like this.
const TRAILS: f64 = 0.25;
/// Fingers that say nothing for so long are gone. macOS doesn't always tell.
pub const PAUSE: f64 = 0.8;
/// How far a wheel turns sideways for one picture, and how long it is quiet after that.
const TURNED: f32 = 30.0;
const QUIET: f64 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fingers {
    Down,
    /// Also what macOS sends after them.
    Move,
    Up,
}

/// What a hand has just done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pull {
    None,
    /// The picture is so many points off its place.
    To([f32; 2]),
    /// It was let go. Which way it goes on, -1, 0 for back or 1, and how fast it was, in points a second.
    Gone(f32, f32),
}

#[derive(Debug, Default)]
enum Hand {
    #[default]
    None,
    /// It is down and hasn't gone anywhere. Fingers, or the mouse and where it was pressed.
    Rests(Option<[f32; 2]>),
    Pulls(Option<[f32; 2]>),
    /// It went up or down, so it has nothing to do with the picture.
    Spent,
    /// The fingers are gone, and since when nothing came after them.
    After(f64),
}

#[derive(Debug, Default)]
pub struct Swipe {
    hand: Hand,
    at: [f32; 2],
    /// What the fingers have gone before it was clear where to.
    gone: [f32; 2],
    since: f64,
    lately: VecDeque<(f64, f32)>,
    /// What a wheel has turned, and when.
    wheel: (f64, f32),
    quiet: f64,
}

impl Swipe {
    pub fn is_held(&self) -> bool {
        matches!(self.hand, Hand::Pulls(_))
    }

    /// What it held is gone or was sent away. It has nothing to do with what is there now, until it takes hold anew. True when
    /// it was pulling.
    pub fn cancel(&mut self) -> bool {
        let was_held = self.is_held();
        match self.hand {
            Hand::Rests(Some(_)) | Hand::Pulls(Some(_)) => self.hand = Hand::None,
            Hand::Rests(None) | Hand::Pulls(None) => self.hand = Hand::Spent,
            Hand::None | Hand::Spent | Hand::After(_) => {}
        }
        was_held
    }

    /// The picture may still be on its way back, `from` where it is now.
    fn begin(&mut self, mouse: Option<[f32; 2]>, from: f32, now: f64) {
        (self.hand, self.at, self.gone, self.since) = (Hand::Rests(mouse), [from, 0.0], [0.0; 2], now);
        self.lately.clear();
    }

    pub fn press(&mut self, at: [f32; 2], from: f32, now: f64) {
        self.begin(Some(at), from, now);
    }

    pub fn drag(&mut self, to: [f32; 2], now: f64) -> Pull {
        let (Hand::Rests(Some(mouse)) | Hand::Pulls(Some(mouse))) = self.hand else { return Pull::None };
        let by = [to[0] - mouse[0], to[1] - mouse[1]];
        if !self.is_held() && by[0].hypot(by[1]) < DECIDED {
            return Pull::None;
        }
        self.hand = Hand::Pulls(Some(to));
        self.pull(by, now)
    }

    pub fn release(&mut self, wide: f32, now: f64) -> Pull {
        if !matches!(self.hand, Hand::Rests(Some(_)) | Hand::Pulls(Some(_))) {
            return Pull::None;
        }
        self.let_go(wide, now, Hand::None)
    }

    /// `by` in points. `wide` is the window's width, `from` where the picture is.
    pub fn scroll(&mut self, fingers: Fingers, by: [f32; 2], wide: f32, from: f32, now: f64) -> Pull {
        match fingers {
            Fingers::Down => {
                self.begin(None, from, now);
                self.scrolled(by, now)
            }
            Fingers::Up => {
                self.scrolled(by, now);
                match self.hand {
                    Hand::Rests(Some(_)) | Hand::Pulls(Some(_)) => Pull::None,
                    _ => self.let_go(wide, now, Hand::After(now)),
                }
            }
            Fingers::Move => match self.hand {
                Hand::After(last) if now - last < TRAILS => {
                    self.hand = Hand::After(now);
                    Pull::None
                }
                Hand::None | Hand::After(_) => {
                    self.hand = Hand::None;
                    self.turn(by[0], now)
                }
                _ => self.scrolled(by, now),
            },
        }
    }

    fn scrolled(&mut self, by: [f32; 2], now: f64) -> Pull {
        match self.hand {
            Hand::Pulls(None) => self.pull([by[0], 0.0], now),
            Hand::Rests(None) => {
                self.gone = [self.gone[0] + by[0], self.gone[1] + by[1]];
                let [across, down] = self.gone;
                if across.abs().max(down.abs()) < DECIDED {
                    return Pull::None;
                }
                if across.abs() <= down.abs() {
                    self.hand = Hand::Spent;
                    return Pull::None;
                }
                self.hand = Hand::Pulls(None);
                self.pull([across, 0.0], now)
            }
            _ => Pull::None,
        }
    }

    fn pull(&mut self, by: [f32; 2], now: f64) -> Pull {
        self.at = [self.at[0] + by[0], self.at[1] + by[1]];
        self.since = now;
        self.lately.push_back((now, self.at[0]));
        while self.lately.len() > 2 && now - self.lately[1].0 > LATELY {
            self.lately.pop_front();
        }
        Pull::To(self.at)
    }

    /// Of the last moments, in points a second.
    pub fn speed(&self, now: f64) -> f32 {
        match (self.lately.front(), self.lately.back()) {
            (Some(first), Some(last)) if now - last.0 < STILL && last.0 > first.0 => (last.1 - first.1) / (last.0 - first.0) as f32,
            _ => 0.0,
        }
    }

    fn let_go(&mut self, wide: f32, now: f64, next: Hand) -> Pull {
        if !matches!(std::mem::replace(&mut self.hand, next), Hand::Pulls(_)) {
            return Pull::None;
        }
        let speed = self.speed(now);
        let (far, fast) = (self.at[0] / wide, speed / wide);
        // Thrown back the way it came, it stays.
        let is_flicked = fast.abs() > FLICK && far * fast > 0.0 && far.abs() > FLICKED;
        let is_far = far.abs() > ENOUGH && far * fast > -FLICK * far.abs();
        Pull::Gone(if is_flicked || is_far { far.signum() } else { 0.0 }, speed)
    }

    /// To be asked `PAUSE` after every scroll: the fingers may be gone without having said so.
    pub fn pause(&mut self, wide: f32, now: f64) -> Pull {
        // A clock of the window's is never quite on time.
        let is_quiet = matches!(self.hand, Hand::Pulls(None)) && now - self.since >= PAUSE - 0.01;
        if is_quiet { self.let_go(wide, now, Hand::Spent) } else { Pull::None }
    }

    /// Without fingers it is a wheel, and one push of it is one picture.
    pub fn turn(&mut self, by: f32, now: f64) -> Pull {
        let (last, turned) = self.wheel;
        let turned = if now - last < QUIET { turned + by } else { by };
        self.wheel = (now, turned);
        if now < self.quiet {
            self.quiet = now + QUIET;
            return Pull::None;
        }
        if turned.abs() < TURNED {
            return Pull::None;
        }
        (self.wheel.1, self.quiet) = (0.0, now + QUIET);
        Pull::Gone(turned.signum(), 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: f32 = 1440.0;

    /// Fingers that go `by` points in `steps` events, 8 ms apart, and let go.
    fn swiped(swipe: &mut Swipe, by: [f32; 2], steps: usize, from: f32) -> (Pull, Pull) {
        let mut now = 10.0;
        swipe.scroll(Fingers::Down, [0.0; 2], WIDE, from, now);
        let mut last = Pull::None;
        for _ in 0..steps {
            now += 0.008;
            last = swipe.scroll(Fingers::Move, by.map(|by| by / steps as f32), WIDE, from, now);
        }
        (last, swipe.scroll(Fingers::Up, [0.0; 2], WIDE, from, now))
    }

    fn gone(pull: Pull) -> f32 {
        if let Pull::Gone(way, _) = pull { way } else { panic!("{pull:?}") }
    }

    #[test]
    fn it_follows_and_goes_when_it_was_far_enough() {
        for (by, steps, way) in [(400.0, 200, 1.0), (-400.0, 200, -1.0), (120.0, 200, 0.0), (90.0, 8, 1.0), (-90.0, 8, -1.0)] {
            let (last, end) = swiped(&mut Swipe::default(), [by, 3.0], steps, 0.0);
            let Pull::To(at) = last else { panic!("{last:?}") };
            assert!((at[0] - by).abs() < 1.0 && at[1] == 0.0, "{at:?}");
            assert_eq!(gone(end), way, "{by} in {steps}");
        }
    }

    #[test]
    fn up_and_down_is_none_of_its_business() {
        let mut swipe = Swipe::default();
        assert_eq!(swiped(&mut swipe, [60.0, 400.0], 40, 0.0), (Pull::None, Pull::None));
        assert_eq!(gone(swiped(&mut swipe, [400.0, 60.0], 40, 0.0).1), 1.0);
    }

    #[test]
    fn momentum_and_a_picture_that_was_caught_do_not_count_twice() {
        let mut swipe = Swipe::default();
        swiped(&mut swipe, [300.0, 0.0], 20, 0.0);
        for step in 1..80 {
            assert_eq!(swipe.scroll(Fingers::Move, [40.0, 0.0], WIDE, 0.0, 10.16 + f64::from(step) * 0.008), Pull::None);
        }
        let (last, end) = swiped(&mut swipe, [-20.0, 0.0], 100, 320.0);
        assert!(matches!(last, Pull::To([at, _]) if (at - 300.0).abs() < 1.0) && gone(end) == 1.0);
    }

    #[test]
    fn thrown_back_it_stays() {
        let mut swipe = Swipe::default();
        swipe.press([100.0, 100.0], 0.0, 0.0);
        assert_eq!(swipe.drag([103.0, 100.0], 0.01), Pull::None);
        assert_eq!(swipe.drag([500.0, 140.0], 0.3), Pull::To([400.0, 40.0]));
        swipe.drag([480.0, 140.0], 0.31);
        swipe.drag([420.0, 140.0], 0.33);
        assert_eq!(gone(swipe.release(WIDE, 0.335)), 0.0);
        assert_eq!(swipe.release(WIDE, 0.4), Pull::None);
    }

    #[test]
    fn a_click_is_no_pull_and_fingers_that_vanish_let_go() {
        let mut swipe = Swipe::default();
        swipe.press([100.0, 100.0], 0.0, 0.0);
        assert!(swipe.release(WIDE, 0.1) == Pull::None && !swipe.is_held());
        swipe.scroll(Fingers::Down, [0.0; 2], WIDE, 0.0, 1.0);
        swipe.scroll(Fingers::Move, [300.0, 0.0], WIDE, 0.0, 1.1);
        assert_eq!(swipe.pause(WIDE, 1.5), Pull::None);
        assert_eq!(gone(swipe.pause(WIDE, 1.1 + PAUSE)), 1.0);
        assert_eq!(swipe.scroll(Fingers::Up, [0.0; 2], WIDE, 0.0, 2.0), Pull::None);
    }

    #[test]
    fn a_hand_whose_picture_was_sent_away_moves_nothing_more() {
        let mut swipe = Swipe::default();
        swipe.press([100.0, 100.0], 0.0, 0.0);
        swipe.drag([400.0, 100.0], 0.1);
        assert!(swipe.cancel() && !swipe.is_held() && !swipe.cancel());
        assert_eq!((swipe.drag([700.0, 100.0], 0.2), swipe.release(WIDE, 0.3)), (Pull::None, Pull::None));
        let scroll = |swipe: &mut Swipe, fingers, by, now| swipe.scroll(fingers, [by, 0.0], WIDE, 0.0, now);
        scroll(&mut swipe, Fingers::Down, 0.0, 1.0);
        scroll(&mut swipe, Fingers::Move, 300.0, 1.1);
        assert!(swipe.cancel());
        // Neither what the fingers still do nor what macOS sends after them.
        for (fingers, now) in [(Fingers::Move, 1.2), (Fingers::Up, 1.3), (Fingers::Move, 1.35)] {
            assert_eq!(scroll(&mut swipe, fingers, 300.0, now), Pull::None);
        }
        assert_eq!(gone(swiped(&mut swipe, [400.0, 0.0], 40, 0.0).1), 1.0);
    }

    #[test]
    fn one_push_of_a_wheel_is_one_picture() {
        let mut swipe = Swipe::default();
        let mut turned = 0;
        for step in 0..60 {
            turned += i32::from(swipe.scroll(Fingers::Move, [-9.0, 0.0], WIDE, 0.0, 3.0 + f64::from(step) * 0.01) != Pull::None);
        }
        assert_eq!(turned, 1);
        assert_eq!(swipe.turn(-40.0, 9.0), Pull::Gone(-1.0, 0.0));
    }
}
