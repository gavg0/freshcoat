//! What the wall swells around: the pointer, or for whoever doesn't move, a walk over it once.

use freshcoat_ui::{
    Follow, Motion,
    motion::{lerp, smoothstep},
};

use super::wall::{Swell, Wall};

const SWELLS: Motion = Motion::EaseOut(0.2);
const SHRINKS: Motion = Motion::Ease(0.32);
const JOINS: Motion = Motion::EaseOut(0.18);
/// Nobody has moved for so long, and the walk takes so long, in seconds.
const WAITS: f32 = 1.1;
const WALKS: f32 = 3.4;

pub struct Aim {
    much: Follow,
    to: [f32; 2],
    /// Where it was when it set out for another place, and how far it got.
    from: [f32; 2],
    joined: Follow,
    is_on: bool,
    /// Seconds since the wall was there and nobody moved. None: somebody has, or it was shown.
    idle: Option<f32>,
    is_walking: bool,
}

impl Default for Aim {
    fn default() -> Self {
        Self {
            much: Follow::new(0.0, SWELLS),
            to: [0.0; 2],
            from: [0.0; 2],
            joined: Follow::new(1.0, JOINS),
            is_on: false,
            idle: Some(0.0),
            is_walking: false,
        }
    }
}

impl Aim {
    fn now(&self) -> [f32; 2] {
        std::array::from_fn(|axis| lerp(self.from[axis], self.to[axis], self.joined.at()))
    }

    fn head(&mut self, to: Option<[f32; 2]>, is_walking: bool) {
        let Some(to) = to else {
            self.is_on = false;
            return self.much.to_with(0.0, SHRINKS);
        };
        if !self.is_on || self.is_walking != is_walking {
            self.from = self.now();
            self.joined.snap(f32::from(self.much.at() < 0.02));
            self.joined.to(1.0);
        }
        (self.to, self.is_on, self.is_walking) = (to, true, is_walking);
        self.much.to_with(1.0, SWELLS);
    }

    /// `hand` is the place on the wall the pointer is on. Says where on it the wall is looked at.
    pub fn step(&mut self, hand: Option<[f32; 2]>, has_moved: bool, is_open: bool, wall: &Wall, dt: f32) -> Option<[f32; 2]> {
        if has_moved && is_open {
            self.idle = None;
        }
        let walks = self.idle.as_mut().filter(|_| is_open).and_then(|idle| {
            *idle += dt;
            (*idle > WAITS).then(|| (*idle - WAITS) / WALKS)
        });
        if walks.is_some_and(|share| share >= 1.0) {
            self.idle = None;
        }
        let walk = walks.filter(|share| *share < 1.0).and_then(|share| wall.walk(smoothstep(0.0, 1.0, share)));
        let to = hand.or(walk).filter(|_| is_open);
        self.head(to, hand.is_none());
        self.much.step(dt);
        self.joined.step(dt);
        to
    }

    /// Something needs the next frame.
    pub fn is_moving(&self) -> bool {
        self.much.is_moving() || self.joined.is_moving() || self.idle.is_some()
    }

    pub fn swell(&self) -> Swell {
        Swell { at: self.now(), much: self.much.at() }
    }

    pub fn rest(&mut self) {
        self.much.snap(0.0);
        self.joined.snap(1.0);
        self.is_on = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall() -> Wall {
        Wall::new(&[1, 6, 8, 9, 9], [1440.0, 900.0], 1.0, &[], 300.0)
    }

    #[test]
    fn whoever_does_not_move_sees_the_walk_once() {
        let (mut aim, wall, mut seconds) = (Aim::default(), wall(), 0.0);
        let mut seen = Vec::new();
        while seconds < 12.0 {
            if aim.step(None, false, true, &wall, 0.02).is_some() {
                seen.push(seconds);
            }
            seconds += 0.02;
        }
        assert!(seen[0] < 1.5 && *seen.last().expect("it went on") < 5.0, "{seen:?}");
        assert!(!aim.is_moving() && aim.swell().much == 0.0);
    }

    #[test]
    fn the_hand_takes_over_without_a_jump() {
        let (mut aim, wall) = (Aim::default(), wall());
        (0..120).for_each(|_| _ = aim.step(None, false, true, &wall, 0.02));
        let before = aim.swell().at;
        let hand = [1300.0, 700.0];
        assert_eq!(aim.step(Some(hand), true, true, &wall, 0.002), Some(hand));
        assert!((aim.swell().at[0] - before[0]).abs() < 60.0);
        (0..20).for_each(|_| _ = aim.step(Some(hand), true, true, &wall, 0.02));
        assert_eq!((aim.swell().at, aim.swell().much), (hand, 1.0));
        aim.step(Some([1200.0, 640.0]), true, true, &wall, 0.001);
        assert_eq!(aim.swell().at, [1200.0, 640.0], "from here on it is where the pointer is");
        assert_eq!(aim.step(None, true, true, &wall, 0.02), None, "and it never walks again");
    }
}
