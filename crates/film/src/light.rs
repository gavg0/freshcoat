//! How light a frame is and in which colours, place by place.

use gpui::Bounds;

const COLUMNS: usize = 48;
const ROWS: usize = 30;
/// Every so many pixels one is looked at.
const STRIDE: usize = 7;

/// Grain makes pixels so much lighter and darker than their neighbours without being a pattern of its own.
const GRAIN: f32 = 0.09;

/// A grid over the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    /// How light the dark parts and the light parts of each cell are, 0 black to 1 white as the eye has it, not as light adds up.
    /// Fine stripes would be a grey that nobody sees.
    lights: Vec<[f32; 2]>,
    /// And its colour.
    colors: Vec<[f32; 3]>,
}

impl Light {
    pub fn flat(light: f32) -> Self {
        Self { lights: vec![[light; 2]; COLUMNS * ROWS], colors: vec![[light; 3]; COLUMNS * ROWS] }
    }

    /// `bgra` without padding. A hole counts as dark.
    pub fn of(bgra: &[u8], width: usize, height: usize) -> Self {
        let mut cells = vec![([0_u32; 3], 0.0_f32, 0_u32); COLUMNS * ROWS];
        for y in (STRIDE / 2..height).step_by(STRIDE) {
            let row = &bgra[y * width * 4..(y + 1) * width * 4];
            let cells = &mut cells[y * ROWS / height * COLUMNS..][..COLUMNS];
            for x in (STRIDE / 2..width).step_by(STRIDE) {
                let [blue, green, red, alpha] = [0, 1, 2, 3].map(|part| u32::from(row[x * 4 + part]));
                let color = [red, green, blue].map(|part| part * alpha / 255);
                let (sums, squares, count) = &mut cells[x * COLUMNS / width];
                *sums = std::array::from_fn(|part| sums[part] + color[part]);
                *squares += luminance(color.map(|part| part as f32 / 255.0)).powi(2);
                *count += 1;
            }
        }
        let looks = cells.into_iter().map(|(sums, squares, count)| {
            let count = count.max(1) as f32;
            let color = sums.map(|sum| sum as f32 / (count * 255.0));
            let mean = luminance(color);
            let apart = ((squares / count - mean * mean).max(0.0).sqrt() - GRAIN).max(0.0);
            ([(mean - apart).max(0.0), (mean + apart).min(1.0)], color)
        });
        let (lights, colors) = looks.unzip();
        Self { lights, colors }
    }

    /// The darkest and the lightest cell a room touches.
    pub fn within(&self, room: Bounds<f32>) -> [f32; 2] {
        cells(room).map(|cell| self.lights[cell]).fold([1.0, 0.0], |found, [dark, light]| [found[0].min(dark), found[1].max(light)])
    }

    /// The colour that is seen in a room: the more there is of it in a cell, the more that cell counts.
    pub fn color(&self, room: Bounds<f32>) -> [f32; 3] {
        let (mut sum, mut all) = ([0.0; 3], 0.0);
        for color in cells(room).map(|cell| self.colors[cell]) {
            let much = chroma(color).powi(2) + 1e-4;
            (sum, all) = (std::array::from_fn(|part| sum[part] + color[part] * much), all + much);
        }
        sum.map(|sum| sum / all)
    }
}

pub fn luminance([red, green, blue]: [f32; 3]) -> f32 {
    red * 0.2126 + green * 0.7152 + blue * 0.0722
}

/// How far a colour is from a grey.
pub fn chroma([red, green, blue]: [f32; 3]) -> f32 {
    red.max(green).max(blue) - red.min(green).min(blue)
}

/// The cells a room touches, one at least.
fn cells(room: Bounds<f32>) -> impl Iterator<Item = usize> {
    let along = |from: f32, long: f32, count: usize| {
        let first = ((from * count as f32) as usize).min(count - 1);
        first..(((from + long) * count as f32).ceil() as usize).clamp(first + 1, count)
    };
    let columns = along(room.origin.x, room.size.width, COLUMNS);
    along(room.origin.y, room.size.height, ROWS).flat_map(move |row| columns.clone().map(move |column| row * COLUMNS + column))
}

#[cfg(test)]
mod tests {
    use gpui::{point, size};

    use super::*;

    #[test]
    fn it_knows_the_dark_side_from_the_light_one() {
        let (width, height) = (333, 211);
        let pixel = |x: usize| if x < width / 2 { [0, 0, 0, 255] } else { [255, 255, 255, 255] };
        let bgra: Vec<u8> = (0..width * height).flat_map(|at| pixel(at % width)).collect();
        let light = Light::of(&bgra, width, height);
        let within = |x: f32, wide: f32| light.within(Bounds::new(point(x, 0.1), size(wide, 0.5)));
        assert_eq!(within(0.0, 0.4), [0.0, 0.0]);
        assert!(within(0.6, 0.6)[0] > 0.99);
        assert!(within(0.2, 0.7)[0] < 0.01 && within(0.2, 0.7)[1] > 0.99);
        assert_eq!(within(-0.5, 0.1), [0.0, 0.0]);
        assert!(light.within(Bounds::new(point(1.5, 1.5), size(1.0, 1.0)))[0] > 0.99);
    }

    #[test]
    fn a_little_colour_counts_more_than_much_grey() {
        let bgra: Vec<u8> = (0..200 * 200).flat_map(|at| if at % 200 < 40 { [40, 60, 220, 255] } else { [180, 180, 180, 255] }).collect();
        let [red, green, blue] = Light::of(&bgra, 200, 200).color(Bounds::new(point(0.0, 0.0), size(1.0, 1.0)));
        assert!(red > 0.8 && green < 0.3 && blue < 0.25, "{red} {green} {blue}");
        assert_eq!(Light::flat(0.5).color(Bounds::new(point(0.0, 0.0), size(1.0, 1.0))).map(|part| (part * 100.0).round()), [50.0; 3]);
    }

    #[test]
    fn stripes_are_as_light_as_their_light_parts_and_grain_is_a_colour() {
        let whole = Bounds::new(point(0.0, 0.0), size(1.0, 1.0));
        let picture = |light: fn(usize) -> u8| -> [f32; 2] {
            let bgra: Vec<u8> = (0..960 * 600).flat_map(|at| [light(at), light(at), light(at), 255]).collect();
            Light::of(&bgra, 960, 600).within(whole)
        };
        let [dark, light] = picture(|at| if at % 960 / 6 % 2 == 0 { 250 } else { 10 });
        assert!(dark < 0.2 && light > 0.8, "{dark} {light}");
        let [dark, light] = picture(|at| 110 + (at * 7919 % 41) as u8);
        assert!(dark > 0.45 && light < 0.56, "{dark} {light}");
    }

    #[test]
    fn a_hole_is_dark() {
        assert_eq!(Light::of(&[255, 255, 255, 0].repeat(400), 20, 20).within(Bounds::new(point(0.0, 0.0), size(1.0, 1.0)))[1], 0.0);
    }
}
