//! A drop on its way: taken from its place, held over the picture, let go, and what its colour does there.

use freshcoat_ui::{Follow, Motion, motion::lerp};

const GRIP: Motion = Motion::Spring { response: 0.2, damping: 0.7 };
const HOME: Motion = Motion::Spring { response: 0.38, damping: 0.82 };
const FLIES: Motion = Motion::Ease(0.38);
const SINKS: Motion = Motion::Ease(0.2);
/// How far a colour has gone that is only held over the picture, how fast it does that, and how long it takes for the rest.
const POOL: f32 = 0.2;
const POOLS: Motion = Motion::Spring { response: 0.42, damping: 0.86 };
const SPREADS: f32 = 1.5;
/// So much faster if the next drop waits.
const HURRY: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Held,
    /// To the middle, because it was only clicked.
    Flies,
    /// It is in the picture now.
    Sinks,
    Returns,
}

/// Its middle in points of the window.
#[derive(Clone, Debug)]
pub struct Fall {
    pub index: usize,
    at: [Follow; 2],
    large: Follow,
    shown: Follow,
    step: Step,
    /// Where on it the hand is.
    grip: [f32; 2],
    has_landed: bool,
}

impl Fall {
    pub fn take(index: usize, from: [f32; 2], hand: [f32; 2]) -> Self {
        let mut large = Follow::new(1.0, GRIP);
        large.to(1.14);
        let grip = [from[0] - hand[0], from[1] - hand[1]];
        Self {
            index,
            at: from.map(|at| Follow::new(at, HOME)),
            large,
            shown: Follow::new(1.0, SINKS),
            step: Step::Held,
            grip,
            has_landed: false,
        }
    }

    pub fn is_held(&self) -> bool {
        self.step == Step::Held
    }

    pub fn is_returning(&self) -> bool {
        self.step == Step::Returns
    }

    pub fn has_sunk(&self) -> bool {
        self.step == Step::Sinks
    }

    /// Once, when it falls in.
    pub fn lands(&mut self) -> bool {
        self.has_sunk() && !std::mem::replace(&mut self.has_landed, true)
    }

    pub fn pull(&mut self, hand: [f32; 2]) {
        if self.is_held() {
            self.at.iter_mut().zip(hand).zip(self.grip).for_each(|((at, hand), grip)| at.snap(hand + grip));
        }
    }

    pub fn fly(&mut self, to: [f32; 2]) {
        self.step = Step::Flies;
        self.at.iter_mut().zip(to).for_each(|(at, to)| at.to_with(to, FLIES));
    }

    pub fn sink(&mut self) {
        self.step = Step::Sinks;
        self.large.to_with(0.25, SINKS);
        self.shown.to(0.0);
    }

    pub fn give_back(&mut self, home: [f32; 2]) {
        self.step = Step::Returns;
        self.at.iter_mut().zip(home).for_each(|(at, to)| at.to_with(to, HOME));
        self.large.to_with(1.0, HOME);
    }

    pub fn step(&mut self, dt: f32) {
        for follow in self.at.iter_mut().chain([&mut self.large, &mut self.shown]) {
            follow.step(dt);
        }
        if self.step == Step::Flies && !self.at.iter().any(Follow::is_moving) {
            self.sink();
        }
    }

    /// Nothing of it is on its way any more.
    pub fn is_over(&self) -> bool {
        match self.step {
            Step::Held | Step::Flies => false,
            Step::Sinks => !self.shown.is_moving(),
            Step::Returns => !self.at.iter().any(Follow::is_moving),
        }
    }

    pub fn at(&self) -> [f32; 2] {
        self.at.each_ref().map(Follow::at)
    }

    pub fn large(&self) -> f32 {
        self.large.at()
    }

    pub fn shown(&self) -> f32 {
        self.shown.at()
    }
}

/// A colour in the picture: a small pool under the drop, or all over it.
#[derive(Clone, Debug)]
pub struct Soak {
    pub index: usize,
    pub at: [f32; 2],
    pool: Follow,
    /// How far it has gone since it fell in, 0 to 1.
    falls: Option<f32>,
    pace: f32,
}

impl Soak {
    pub fn new(index: usize, at: [f32; 2]) -> Self {
        Self { index, at, pool: Follow::new(0.0, POOLS), falls: None, pace: 1.0 }
    }

    /// While the drop is held over it.
    pub fn pool(&mut self, is_over: bool) {
        self.pool.to(f32::from(is_over));
    }

    pub fn fall(&mut self) {
        self.falls.get_or_insert(0.0);
    }

    pub fn has_fallen(&self) -> bool {
        self.falls.is_some()
    }

    pub fn hurry(&mut self) {
        self.pace = HURRY;
    }

    pub fn step(&mut self, dt: f32) {
        self.pool.step(dt);
        if let Some(gone) = &mut self.falls {
            *gone = (*gone + dt * self.pace / SPREADS).min(1.0);
        }
    }

    pub fn is_through(&self) -> bool {
        self.falls == Some(1.0)
    }

    /// It never fell, and nothing is left of it.
    pub fn is_dry(&self) -> bool {
        self.falls.is_none() && self.pool.target() == 0.0 && !self.pool.is_moving()
    }

    pub fn done(&self) -> f32 {
        let from = POOL * self.pool.at().clamp(0.0, 1.2);
        // Fast where it falls in and slower the farther it gets.
        self.falls.map_or(from, |gone| lerp(from, 1.0, 1.0 - (1.0 - gone).powf(1.7)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_goes_on_from_its_pool_without_a_step_back() {
        let mut soak = Soak::new(1, [0.5; 2]);
        soak.pool(true);
        let mut before = 0.0;
        for frame in 0..200 {
            if frame == 20 {
                soak.fall();
            }
            soak.step(1.0 / 60.0);
            assert!(soak.done() >= before - 0.004, "{frame}: {} after {before}", soak.done());
            before = soak.done();
        }
        assert!(soak.is_through() && soak.done() == 1.0);
        let mut dry = Soak::new(1, [0.5; 2]);
        dry.pool(true);
        dry.step(0.2);
        dry.pool(false);
        (0..60).for_each(|_| dry.step(1.0 / 30.0));
        assert!(dry.is_dry());
    }

    #[test]
    fn one_that_is_only_clicked_flies_and_sinks_by_itself() {
        let mut fall = Fall::take(3, [1300.0, 300.0], [1310.0, 300.0]);
        fall.pull([1312.0, 300.0]);
        assert_eq!(fall.at(), [1302.0, 300.0]);
        fall.fly([700.0, 500.0]);
        (0..30).for_each(|_| fall.step(1.0 / 60.0));
        assert!(fall.has_sunk() && fall.at() == [700.0, 500.0]);
        (0..30).for_each(|_| fall.step(1.0 / 60.0));
        assert!(fall.is_over());
    }
}
