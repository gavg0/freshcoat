//! What makes the name readable on any picture: dark at the top left behind it, and gone before you see where it ends.

use std::sync::{Arc, OnceLock};

use freshcoat_ui::{ground, motion::smoothstep};
use gpui::{Corners, Div, ParentElement, RenderImage, Rgba, Styled, canvas, div, px};
use image::{Frame, RgbaImage};

const PIXELS: u32 = 128;
/// It is full up to here, in shares of its width and height, and then it falls off.
const FULL: [f32; 2] = [0.54, 0.44];
/// How far it goes down behind the name, and behind the controls beside it.
const HIGH: f32 = 460.0;
const BAR: f32 = 250.0;
/// Past the end of the name.
const PAST: f32 = 40.0;
const LEAST: f32 = 440.0;

fn alpha(x: f32, y: f32) -> f32 {
    let falls = |at: f32, full: f32| 1.0 - smoothstep(full, 1.0, at);
    falls(x, FULL[0]) * falls(y, FULL[1])
}

/// gpui's gradients have two colours and one direction, so this one is an image, drawn as large as it is needed.
fn sheet() -> Arc<RenderImage> {
    static SHEET: OnceLock<Arc<RenderImage>> = OnceLock::new();
    let make = || {
        let dark = Rgba::from(ground());
        let [r, g, b] = [dark.r, dark.g, dark.b].map(|value| (value * 255.0).round() as u8);
        let share = |at: u32| (at as f32 + 0.5) / PIXELS as f32;
        let pixels = RgbaImage::from_fn(PIXELS, PIXELS, |x, y| image::Rgba([b, g, r, (alpha(share(x), share(y)) * 255.0).round() as u8]));
        Arc::new(RenderImage::new([Frame::new(pixels)]))
    };
    SHEET.get_or_init(make).clone()
}

/// In a window that wide. `end` is where the name ends, `bright` how bright the picture is, from 0 to 1.
pub(crate) fn scrim(window: f32, end: f32, bright: f32) -> [Div; 2] {
    let one = |wide: f32, high: f32, much: f32| {
        let paint = move |place, (), window: &mut gpui::Window, _: &mut gpui::App| {
            window.paint_image(place, place, Corners::default(), sheet(), 0, false).ok();
        };
        div().absolute().top_0().left_0().w(px(wide)).h(px(high)).opacity(much).child(canvas(|_, _, _| (), paint).size_full())
    };
    let name = (end + PAST).max(LEAST) / FULL[0];
    [one(window / FULL[0], BAR, 0.14 + 0.1 * bright), one(name, HIGH, 0.4 + 0.2 * bright)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_ends_without_an_edge() {
        assert_eq!(alpha(0.1, 0.1), 1.0);
        let steps: Vec<f32> = (0..=100).map(|at| alpha(0.0, at as f32 / 100.0)).collect();
        assert!(steps.windows(2).all(|pair| pair[0] >= pair[1] && pair[0] - pair[1] < 0.03));
        assert!(steps[98] < 0.005 && alpha(1.0, 0.0) < 0.005);
    }
}
