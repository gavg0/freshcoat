//! What tiles are painted with.

use freshcoat_kit::{RGB, Recipe};
use freshcoat_ui::ground;
use gpui::{
    AnyElement, Bounds, Corners, Div, Hsla, IntoElement, ParentElement, Pixels, Rgba, Styled, Window, canvas, div, fill, linear_color_stop,
    linear_gradient, point, px, size,
};

use crate::wall_painter::Picture;

pub fn rgb(color: RGB) -> Hsla {
    Rgba { r: color.r, g: color.g, b: color.b, a: 1.0 }.into()
}

/// The recipe's colours as a soft gradient: what a tile looks like before it is drawn.
pub fn colors(recipe: &Recipe, radius: f32) -> [Div; 2] {
    let lit = recipe.lit_colors();
    let [dark, middle, light] = [lit[0], lit[1], lit[2]].map(rgb);
    let sheet = || div().absolute().inset_0().rounded(px(radius));
    [
        sheet().bg(linear_gradient(45.0, linear_color_stop(dark, 0.0), linear_color_stop(middle, 0.5))),
        sheet().bg(linear_gradient(45.0, linear_color_stop(light.opacity(0.0), 0.5), linear_color_stop(light, 1.0))),
    ]
}

/// The whole image so that it covers `room`, cut to it.
fn cover(image: &Picture, room: Bounds<Pixels>, radius: f32, window: &mut Window) {
    let drawn = image.size(0);
    let aspect = drawn.width.0 as f32 / drawn.height.0.max(1) as f32;
    let height = room.size.height.max(room.size.width / aspect);
    let full = size(height * aspect, height);
    let at = room.center() - point(full.width / 2.0, full.height / 2.0);
    let corners = Corners::all(px(radius)).clamp_radii_for_quad_size(room.size);
    window.paint_image(room, Bounds::new(at, full), corners, image.clone(), 0, false).ok();
}

pub fn sheet(image: Picture, seen: f32, radius: f32) -> AnyElement {
    let paint = canvas(|_, _, _| (), move |room, (), window, _| cover(&image, room, radius, window)).size_full();
    div().absolute().inset_0().opacity(seen).child(paint).into_any_element()
}

/// Darkens a picture towards the top or the bottom of its room, without a visible beginning. gpui's gradients have two stops,
/// so there are five of them, on whole pixels.
pub fn shade(from_top: bool, strength: f32, radius: f32) -> impl IntoElement {
    const STOPS: [f32; 6] = [1.0, 0.86, 0.58, 0.29, 0.08, 0.0];
    canvas(
        |_, _, _| (),
        move |room, (), window, _| {
            let scale = window.scale_factor();
            let edge = |i: usize| {
                let way = room.size.height * (i as f32 / 5.0);
                let at = if from_top { room.top() + way } else { room.bottom() - way };
                px((f32::from(at) * scale).round() / scale)
            };
            for i in 0..5 {
                let (a, b) = (edge(i), edge(i + 1));
                let place = Bounds::new(point(room.left(), a.min(b)), size(room.size.width, (a - b).abs()));
                let stop = |i: usize, at: f32| linear_color_stop(ground().opacity(STOPS[i] * strength), at);
                let angle = if from_top { 180.0 } else { 0.0 };
                let mut quad = fill(place, linear_gradient(angle, stop(i, 0.0), stop(i + 1, 1.0)));
                if i == 0 && radius > 0.0 {
                    let round = px(radius).min(place.size.height);
                    quad = quad.corner_radii(if from_top {
                        Corners { top_left: round, top_right: round, ..Default::default() }
                    } else {
                        Corners { bottom_left: round, bottom_right: round, ..Default::default() }
                    });
                }
                window.paint_quad(quad);
            }
        },
    )
    .size_full()
}

/// Rows of five colours side by side. `round`: the corners at the left and at the right.
pub fn bands(rows: Vec<[RGB; 5]>, round: (f32, f32)) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |room, (), window, _| {
            let scale = window.scale_factor();
            let whole = |at: Pixels| px((f32::from(at) * scale).round() / scale);
            let x = |i: usize| whole(room.left() + room.size.width * (i as f32 / 5.0));
            let y = |i: usize| whole(room.top() + room.size.height * (i as f32 / rows.len() as f32));
            for (row, colors) in rows.iter().enumerate() {
                for (i, color) in colors.iter().enumerate() {
                    let place = Bounds::new(point(x(i), y(row)), size(x(i + 1) - x(i), y(row + 1) - y(row)));
                    let corner = |is_here: bool| {
                        let radius = if i == 0 { round.0 } else { round.1 };
                        if is_here && (i == 0 || i == 4) { px(radius) } else { px(0.0) }
                    };
                    let (top, bottom) = (row == 0, row + 1 == rows.len());
                    let corners = Corners {
                        top_left: corner(top && i == 0),
                        bottom_left: corner(bottom && i == 0),
                        top_right: corner(top && i == 4),
                        bottom_right: corner(bottom && i == 4),
                    };
                    window.paint_quad(fill(place, rgb(*color)).corner_radii(corners));
                }
            }
        },
    )
    .size_full()
}

/// Darkens the left side of its room, thinner and thinner towards the right.
pub fn side_shade(strength: f32) -> impl IntoElement {
    const STOPS: [(f32, f32); 6] = [(0.0, 0.92), (0.45, 0.86), (0.68, 0.7), (0.82, 0.4), (0.92, 0.13), (1.0, 0.0)];
    canvas(
        |_, _, _| (),
        move |room, (), window, _| {
            let scale = window.scale_factor();
            let edge = |at: f32| px((f32::from(room.left() + room.size.width * at) * scale).round() / scale);
            for pair in STOPS.windows(2) {
                let [(from, dark), (to, light)] = [pair[0], pair[1]];
                let place = Bounds::new(point(edge(from), room.top()), size(edge(to) - edge(from), room.size.height));
                let stop = |dark: f32, at: f32| linear_color_stop(ground().opacity(dark * strength), at);
                window.paint_quad(fill(place, linear_gradient(90.0, stop(dark, 0.0), stop(light, 1.0))));
            }
        },
    )
    .size_full()
}
