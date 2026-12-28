//! The three window buttons macOS draws over every page.

use gpui::Window;

use crate::lab;

/// Where the first one begins.
pub const PLACE: (f32, f32) = (24.0, 28.0);
/// Where the last one ends.
pub const END: f32 = 84.0;
/// Next to them everything stands on this line, their middle.
pub const LINE: f32 = 35.0;

pub fn is_full_screen(window: &Window) -> bool {
    window.is_fullscreen() || lab::is_full()
}

/// How far they reach. In full screen there are none.
pub fn end(window: &Window) -> f32 {
    if is_full_screen(window) { 0.0 } else { END }
}
