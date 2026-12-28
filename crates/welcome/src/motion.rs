//! Moves that wait for their turn. The page steps all of them itself, once a frame.

use freshcoat_ui::{Follow, Motion};

/// A value that sets out a little later than it is told to.
#[derive(Clone, Copy, Debug)]
pub struct Late {
    follow: Follow,
    next: Option<(f32, f32, Motion)>,
}

impl Late {
    pub fn new(at: f32) -> Self {
        Self { follow: Follow::new(at, freshcoat_ui::FADE), next: None }
    }

    /// What it was told before is off.
    pub fn to(&mut self, to: f32, after: f32, motion: Motion) {
        self.next = Some((to, after, motion));
        self.step(0.0);
    }

    pub fn step(&mut self, dt: f32) {
        let mut dt = dt;
        if let Some((to, after, motion)) = self.next {
            if after > dt {
                self.next = Some((to, after - dt, motion));
            } else {
                self.next = None;
                self.follow.to_with(to, motion);
                dt -= after;
            }
        }
        self.follow.step(dt);
    }

    pub fn at(&self) -> f32 {
        self.follow.at()
    }

    pub fn is_moving(&self) -> bool {
        self.next.is_some() || self.follow.is_moving()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_sets_out_after_its_wait_and_is_where_time_puts_it() {
        let (mut fine, mut coarse) = (Late::new(0.0), Late::new(0.0));
        for late in [&mut fine, &mut coarse] {
            late.to(1.0, 0.2, Motion::Ease(0.2));
        }
        for _ in 0..19 {
            fine.step(0.01);
            assert!(fine.at() == 0.0 && fine.is_moving());
        }
        (0..11).for_each(|_| fine.step(0.01));
        coarse.step(0.3);
        assert!((fine.at() - 0.5).abs() < 0.01 && (coarse.at() - 0.5).abs() < 0.01);
        fine.to(0.0, 0.0, Motion::Ease(0.1));
        fine.step(1.0);
        assert_eq!((fine.at(), fine.is_moving()), (0.0, false));
    }
}
