use std::time::Instant;

use freshcoat_ui::{Follow, Motion};
use gpui::Window;

/// Seconds since the first frame it was asked in, for what moves in more than one step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock(Option<Instant>);

impl Clock {
    /// Asks for frames until `length` is over.
    pub fn now(&mut self, length: f32, window: &Window) -> f32 {
        let gone = self.0.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
        if gone < length {
            window.request_animation_frame();
        }
        gone.min(length)
    }
}

/// Eases out over `length` seconds after waiting `delay`: 0 to 1.
pub fn eased(gone: f32, delay: f32, length: f32) -> f32 {
    let left = 1.0 - ((gone - delay) / length).clamp(0.0, 1.0);
    1.0 - left * left
}

/// Comes a little late and goes at once.
#[derive(Clone, Copy, Debug)]
pub struct Late {
    clock: Option<Clock>,
    seen: Follow,
}

impl Late {
    const IN: f32 = 0.16;
    const OUT: Motion = Motion::EaseOut(0.1);

    pub fn new() -> Self {
        Self { clock: None, seen: Follow::new(0.0, Self::OUT) }
    }

    pub fn now(&mut self, shown: bool, window: &Window) -> f32 {
        if !shown {
            self.clock = None;
            self.seen.to_with(0.0, Self::OUT);
        } else if self.clock.get_or_insert_default().now(Self::IN, window) >= Self::IN {
            self.seen.to_with(1.0, Motion::EaseOut(Self::IN));
        }
        self.seen.now(window)
    }
}
