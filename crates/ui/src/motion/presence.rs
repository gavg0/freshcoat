use gpui::Window;

use super::{Follow, Motion};

/// Something that comes and goes: 0 is gone, 1 is there. Keep drawing it until `is_gone`.
#[derive(Clone, Copy, Debug)]
pub struct Presence(Follow);

impl Presence {
    pub fn new(shown: bool, motion: Motion) -> Self {
        Self(Follow::new(f32::from(shown), motion))
    }

    /// Not there yet, and on its way in.
    pub fn entering(motion: Motion) -> Self {
        let mut own = Self::new(false, motion);
        own.show(true);
        own
    }

    pub fn show(&mut self, shown: bool) {
        self.0.to(f32::from(shown));
    }

    pub fn toggle(&mut self) {
        self.show(!self.is_shown());
    }

    /// Whether it is wanted, however much of it can be seen already.
    pub fn is_shown(&self) -> bool {
        self.0.target() == 1.0
    }

    pub fn is_gone(&self) -> bool {
        !self.is_shown() && !self.0.is_moving()
    }

    pub fn is_moving(&self) -> bool {
        self.0.is_moving()
    }

    /// A spring may swing a little over 1, never under 0.
    pub fn now(&mut self, window: &Window) -> f32 {
        self.0.now(window).max(0.0)
    }

    pub fn step(&mut self, dt: f32) -> f32 {
        self.0.step(dt).max(0.0)
    }
}
