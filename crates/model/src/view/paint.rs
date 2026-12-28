//! The colours of a picture for what lies on it.

use freshcoat_kit::{Palette, RGB, Recipe};
use freshcoat_render::Drawn;
use freshcoat_ui::Paint;
use gpui::Rgba;

/// What the sliders of a picture fill with. `photo`: a photo's own colours, once they are known.
pub fn paint_of(recipe: &Recipe, photo: Option<[RGB; 5]>) -> Paint {
    match photo {
        _ if !recipe.shows_photo_colors() => paint(recipe.lit_colors()),
        Some(colors) => paint(colors),
        None => Paint::quiet(),
    }
}

/// The first of the five is all but black everywhere, and the last is paper.
pub fn paint(colors: [RGB; 5]) -> Paint {
    Paint::new([colors[1], colors[2], colors[3]].map(|color| Rgba { r: color.r, g: color.g, b: color.b, a: 1.0 }))
}

/// The picture at 40 × 28, every colour the average of what it stands for.
fn points(picture: &Drawn) -> Vec<[f32; 3]> {
    const SIZE: (usize, usize) = (40, 28);
    let part = |i: usize, of: usize, length: usize| {
        let from = i * length / of;
        from..((i + 1) * length / of).max(from + 1).min(length)
    };
    let mut points = Vec::with_capacity(SIZE.0 * SIZE.1);
    for (row, column) in (0..SIZE.1).flat_map(|row| (0..SIZE.0).map(move |column| (row, column))) {
        let (mut sum, mut count) = ([0u32; 3], 0u32);
        for y in part(row, SIZE.1, picture.height) {
            for x in part(column, SIZE.0, picture.width) {
                let [b, g, r, _] = picture.pixel(x, y);
                sum = [sum[0] + u32::from(r), sum[1] + u32::from(g), sum[2] + u32::from(b)];
                count += 1;
            }
        }
        points.push(sum.map(|sum| sum as f32 / count.max(1) as f32 / 255.0));
    }
    points
}

/// The five colours that stand for a picture, dark to light.
pub fn photo_colors(picture: &Drawn) -> [RGB; 5] {
    if picture.width == 0 || picture.height == 0 {
        return Palette::BONE.colors;
    }
    let lightness = |point: &[f32; 3]| RGB::new(point[0], point[1], point[2]).lightness();
    let mut points = points(picture);
    points.sort_by(|a, b| lightness(a).total_cmp(&lightness(b)));
    let mut centres: [[f32; 3]; 5] = std::array::from_fn(|i| points[(points.len() - 1) * i / 4]);
    for _ in 0..12 {
        let mut sums = [([0.0f32; 3], 0.0f32); 5];
        for point in &points {
            let far = |centre: &[f32; 3]| (0..3).map(|i| (centre[i] - point[i]).powi(2)).sum::<f32>();
            let nearest = (0..5).min_by(|a, b| far(&centres[*a]).total_cmp(&far(&centres[*b]))).unwrap_or(0);
            let (sum, count) = &mut sums[nearest];
            (0..3).for_each(|i| sum[i] += point[i]);
            *count += 1.0;
        }
        for (centre, (sum, count)) in centres.iter_mut().zip(sums).filter(|(_, (_, count))| *count > 0.0) {
            *centre = sum.map(|sum| sum / count);
        }
    }
    let mut colors = centres.map(|centre| RGB::new(centre[0], centre[1], centre[2]).as_saved());
    colors.sort_by(|a, b| a.lightness().total_cmp(&b.lightness()));
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_colours_run_from_dark_to_light() {
        let grays = [0.9, 0.1, 0.5, 0.3, 0.7f32].map(|gray| (gray * 255.0).round() as u8);
        let pixels: Vec<u8> = (0..50 * 10).flat_map(|i| [grays[i % 50 / 10], grays[i % 50 / 10], grays[i % 50 / 10], 255]).collect();
        let colors = photo_colors(&Drawn::new(50, 10, pixels.into()));
        for (color, gray) in colors.iter().zip([0.1, 0.3, 0.5, 0.7, 0.9]) {
            assert!((color.r - gray).abs() < 0.08, "{colors:?}");
        }
    }

    #[test]
    fn a_tiny_picture_has_colours_too() {
        assert_eq!(photo_colors(&Drawn::new(1, 1, vec![0, 0, 255, 255].into())), [RGB::new(1.0, 0.0, 0.0); 5]);
        assert_eq!(photo_colors(&Drawn::new(0, 0, Vec::new().into())), Palette::BONE.colors);
    }
}
