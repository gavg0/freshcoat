//! Freshcoat's sign, as it stands in the real menu bar (crates/app/src/menu_bar/glyph.rs): a sun that has gone down halfway, its
//! lower half in bands.

use gpui::{Hsla, IntoElement, PathBuilder, Styled, canvas, point, px};

/// It is drawn in a square of this side.
const SIDE: f32 = 18.0;
const RADIUS: f32 = 7.25;
/// Where each part begins and ends below the middle.
const PARTS: [(f32, f32); 4] = [(-RADIUS, 0.5), (1.5, 3.0), (4.0, 5.0), (6.0, 7.0)];

/// In a square of that side.
pub fn sign(side: f32, ink: Hsla) -> impl IntoElement {
    let paint = move |room: gpui::Bounds<gpui::Pixels>, (), window: &mut gpui::Window, _: &mut gpui::App| {
        let (middle, scale) = (room.center(), side / SIDE);
        let radius = px(RADIUS * scale);
        let mut path = PathBuilder::fill();
        for (from, to) in PARTS {
            let at = |side: f32, below: f32| {
                let across = (RADIUS * RADIUS - below * below).max(0.0).sqrt();
                middle + point(px(side * across * scale), px(below * scale))
            };
            path.move_to(at(1.0, from));
            path.arc_to(point(radius, radius), px(0.0), false, true, at(1.0, to));
            path.line_to(at(-1.0, to));
            path.arc_to(point(radius, radius), px(0.0), false, true, at(-1.0, from));
            path.close();
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, ink);
        }
    };
    canvas(|_, _, _| (), paint).size(px(side))
}
