//! Springs and fades that values follow. All of them step by real time, so a frame that comes late lands where it would
//! have been anyway.

mod flow;
mod follow;
mod many;
mod presence;
mod spring;

pub use flow::{Glide, Grow, glide, grow};
pub use follow::Follow;
pub use many::Many;
pub use presence::Presence;
pub use spring::Spring;

/// How a value gets to where it is going.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// SwiftUI's `spring(response:dampingFraction:)`.
    Spring { response: f32, damping: f32 },
    /// Eases in and out in so many seconds. On its way already, it goes on from the speed it has.
    Ease(f32),
    /// Starts at once and eases out.
    EaseOut(f32),
    /// The same with a time for going up and one for coming down, and already on its way in the first frame.
    Quick { up: f32, down: f32 },
}

pub const SPRING: Motion = Motion::Spring { response: 0.55, damping: 0.6 };
pub const SNAPPY: Motion = Motion::Spring { response: 0.45, damping: 0.7 };
pub const SOFT: Motion = Motion::Spring { response: 0.6, damping: 0.55 };
/// Colours, whatever comes and goes in place.
pub const FADE: Motion = Motion::Ease(0.2);
/// What the pointer is on lights up. It answers a hand, so nothing about it may be slow to begin.
pub const HOVER: Motion = Motion::Quick { up: 0.08, down: 0.16 };
/// A finger going down on a button.
pub const PRESS: Motion = Motion::EaseOut(0.12);

pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

pub fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    if from == to {
        return if x < from { 0.0 } else { 1.0 };
    }
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
