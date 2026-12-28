//! macOS draws the three window buttons itself, so they aren't in the window's own frames. A photo gets stand-ins where they are.

use gpui::Window;
use image::{Rgba, RgbaImage};
use objc2_app_kit::NSWindowButton;

use super::unseen;

const COLORS: [[f32; 3]; 3] = [[255.0, 95.0, 87.0], [254.0, 188.0, 46.0], [40.0, 200.0, 64.0]];
/// What is seen of a button is round, its frame can be higher.
const SIZE: f64 = 14.0;

/// Their middles in points from the top left corner. None in full screen.
pub(super) fn places(window: &Window) -> Vec<(f64, f64)> {
    let Some(shell) = unseen::view(window).and_then(|view| view.window()).filter(|_| !crate::is_full_screen(window)) else {
        return Vec::new();
    };
    let height = shell.frame().size.height;
    let all = [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton];
    let button = |which| {
        let button = shell.standardWindowButton(which)?;
        let at = button.convertRect_toView(button.bounds(), None);
        Some((at.origin.x + at.size.width / 2.0, height - at.origin.y - at.size.height / 2.0))
    };
    all.into_iter().filter_map(button).collect()
}

pub(super) fn draw(frame: &mut RgbaImage, places: &[(f64, f64)], scale: f64) {
    let radius = SIZE / 2.0 * scale;
    for ((x, y), color) in places.iter().map(|(x, y)| (x * scale, y * scale)).zip(COLORS) {
        let reach = |middle: f64, end: u32| {
            let from = (middle - radius - 1.0).max(0.0) as u32;
            from..((middle + radius + 2.0) as u32).min(end)
        };
        for row in reach(y, frame.height()) {
            for column in reach(x, frame.width()) {
                let away = (f64::from(column) + 0.5 - x).hypot(f64::from(row) + 0.5 - y);
                let much = (radius + 0.5 - away).clamp(0.0, 1.0) as f32;
                let Rgba([r, g, b, a]) = *frame.get_pixel(column, row);
                let mix = |under: u8, over: f32| (f32::from(under) * (1.0 - much) + over * much).round() as u8;
                frame.put_pixel(column, row, Rgba([mix(r, color[0]), mix(g, color[1]), mix(b, color[2]), a]));
            }
        }
    }
}
