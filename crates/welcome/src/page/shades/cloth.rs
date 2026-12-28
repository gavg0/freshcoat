//! The shade over one picture: what the picture is like behind the words, and how much has to lie over it at each place.

use freshcoat_ui::motion::{lerp, smoothstep};
use gpui::{Bounds, Pixels, RenderImage, point, px, size};
use image::{Frame, Rgba, RgbaImage};

use crate::{
    read::{self, Ink, Mix},
    words::Scale,
};

/// The picture is looked at in so many places, about as many as the film measures.
const COLUMNS: usize = 48;
const ROWS: usize = 30;
/// So many places around one have a say in the colour of its shade.
const REACH: isize = 3;
/// And so many rows above and below have one where a place is pale.
const AROUND: f32 = 7.0;
/// A shade is drawn in so many pixels over the width of the window. It has no edges, and the screen makes it smooth.
const TEXELS: f32 = 144.0;
/// A place gets darker as fast as the pictures change and lighter slower, so nothing flickers with what moves behind it.
const DENSER: f32 = 0.055;
const THINNER: f32 = 0.24;
const TURNS: f32 = 0.16;
/// Unless another picture lies there all of a sudden: a shade in the colour of the one before would be a stain on it.
const SUDDEN: f32 = 0.035;

/// Words over it, in points.
#[derive(Clone, Copy, Debug)]
pub struct Patch {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    /// How far from them it ends.
    pub soft: f32,
    pub need: f32,
    /// How much of it is there, 0 to 1.
    pub much: f32,
}

impl Patch {
    fn at(&self, x: f32, y: f32) -> f32 {
        let beside = (self.left - x).max(x - self.right).max(0.0);
        let below = (self.top - y).max(y - self.bottom).max(0.0);
        // As a shadow in the open: no place where it can be seen to begin.
        let far = beside.hypot(below) / self.soft;
        self.much * ((-5.0 * far * far).exp() - (-5.0_f32).exp()).max(0.0) / (1.0 - (-5.0_f32).exp())
    }
}

/// How much something has to do with the words that stands so far from the left.
fn nearness(patches: &[Patch], x: f32) -> f32 {
    let far = |own: &Patch| (own.left - x).max(x - own.right).max(0.0) / own.soft;
    patches.iter().map(|own| (-(2.2 * far(own)).powi(2)).exp()).fold(1e-3, f32::max)
}

/// The picture, place by place: how light its dark and its light parts are, and its colour.
pub struct Seen {
    pub places: Vec<([f32; 2], [f32; 3])>,
    /// It is two pictures next to each other, and neither gets a shade in a colour of the other.
    pub is_split: bool,
}

impl Seen {
    /// `look` says what a room of the window is like, in shares.
    pub fn new(look: impl Fn(Bounds<f32>) -> ([f32; 2], [f32; 3])) -> Self {
        let middle = |at: usize, count: usize| (at as f32 + 0.5) / count as f32;
        let place = |at: usize| Bounds::new(point(middle(at % COLUMNS, COLUMNS), middle(at / COLUMNS, ROWS)), size(0.0, 0.0));
        Self { places: (0..COLUMNS * ROWS).map(|at| look(place(at))).collect(), is_split: false }
    }

    /// How light it is at each place of a room, in shares.
    pub fn lights(&self, room: Bounds<f32>) -> impl Iterator<Item = f32> {
        let part = |from: f32, to: f32, count: usize| {
            let first = ((from * count as f32) as usize).min(count - 1);
            first..((to * count as f32).ceil() as usize).clamp(first + 1, count)
        };
        let (columns, rows) = (part(room.left(), room.right(), COLUMNS), part(room.top(), room.bottom(), ROWS));
        rows.flat_map(move |row| columns.clone().map(move |column| read::luminance(self.places[row * COLUMNS + column].1)))
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Place {
    /// The darkest and the lightest around it.
    lights: [f32; 2],
    /// Of the shade.
    color: [f32; 3],
}

#[derive(Default)]
pub struct Cloth {
    ink: Ink,
    places: Vec<Place>,
    /// Which columns lie in its part of the window.
    columns: (usize, usize),
}

impl Cloth {
    /// `left` and `right` are the edges of its part of the window, in shares. What is beyond them is another picture.
    /// `patches` are the words over it: a strong colour on the other side of the window is none of theirs.
    pub fn step(&mut self, seen: &Seen, ink: Ink, patches: &[Patch], scale: Scale, (left, right): (f32, f32), dt: f32) {
        let first = ((left * COLUMNS as f32 - 0.05).ceil().max(0.0) as usize).min(COLUMNS - 1);
        let last = (((right * COLUMNS as f32 + 0.05) as usize).max(1) - 1).clamp(first, COLUMNS - 1);
        let is_new = self.places.is_empty() || self.ink != ink;
        self.ink = ink;
        self.places.resize(COLUMNS * ROWS, Place::default());
        // Where its edges have moved on, it begins with what is there.
        let before = std::mem::replace(&mut self.columns, (first, last));
        let much = |seconds: f32| 1.0 - (-dt / seconds).exp();
        let (denser, thinner) = (much(DENSER), much(THINNER));
        let near = |at: usize, by: isize, (from, to): (usize, usize)| (at as isize + by).clamp(from as isize, to as isize) as usize;

        let edge = |lightest: bool| {
            let mut edges = vec![0.0; COLUMNS * ROWS];
            for row in 0..ROWS {
                for column in first..=last {
                    let all = (-1..=1).flat_map(|y| (-1..=1).map(move |x| (x, y)));
                    let all = all.map(|(x, y)| {
                        seen.places[near(row, y, (0, ROWS - 1)) * COLUMNS + near(column, x, (first, last))].0[usize::from(lightest)]
                    });
                    edges[row * COLUMNS + column] = if lightest { all.fold(0.0, f32::max) } else { all.fold(1.0, f32::min) };
                }
            }
            edges
        };
        let (darkest, lightest) = (edge(false), edge(true));
        // What is strong around each row, the nearer the more.
        let nears: Vec<f32> = (0..COLUMNS).map(|column| nearness(patches, (column as f32 + 0.5) / COLUMNS as f32 * scale.width)).collect();
        let own = |row: usize| (first..=last).map(|column| (seen.places[row * COLUMNS + column].1, nears[column])).collect();
        let rows: Vec<Mix> = (0..ROWS).map(own).collect();
        let strong = |row: usize| {
            let far = |other: usize| (other.abs_diff(row) as f32 / AROUND).powi(2);
            rows.iter().enumerate().fold(Mix::default(), |mix, (other, own)| mix.and(own, (-far(other)).exp())).color()
        };
        for row in 0..ROWS {
            let strong = strong(row);
            for column in first..=last {
                let mut sums = [0.0; 2];
                let (mut mix, mut own) = (Mix::default(), [0.0; 3]);
                for y in -REACH..=REACH {
                    for x in -REACH..=REACH {
                        let at = near(row, y, (0, ROWS - 1)) * COLUMNS + near(column, x, (first, last));
                        if x.abs() < 2 && y.abs() < 2 {
                            sums = [sums[0] + darkest[at] / 9.0, sums[1] + lightest[at] / 9.0];
                            own = std::array::from_fn(|part| own[part] + seen.places[at].1[part] / 9.0);
                        }
                        let much = ((REACH + 1 - x.abs()) * (REACH + 1 - y.abs())) as f32;
                        mix.add(seen.places[at].1, much);
                    }
                }
                let color = ink.under(if seen.is_split { own } else { read::among(own, mix.color(), strong) });
                let place = &mut self.places[row * COLUMNS + column];
                if is_new || !(before.0..=before.1).contains(&column) {
                    *place = Place { lights: sums, color };
                    continue;
                }
                let [dark, light] = place.lights;
                let far = (0..3).map(|part| (color[part] - place.color[part]).abs()).fold(0.0, f32::max);
                let turns = much(lerp(TURNS, SUDDEN, smoothstep(0.12, 0.4, far)));
                let dark = lerp(dark, sums[0], if sums[0] < dark { denser } else { thinner });
                let light = lerp(light, sums[1], if sums[1] > light { denser } else { thinner });
                *place = Place { lights: [dark, light], color: std::array::from_fn(|part| lerp(place.color[part], color[part], turns)) };
            }
        }
    }

    /// Between the places around it. `x` and `y` in shares of the window.
    fn at(&self, x: f32, y: f32) -> Place {
        let (first, last) = self.columns;
        let x = (x * COLUMNS as f32 - 0.5).clamp(first as f32, last as f32);
        let y = (y * ROWS as f32 - 0.5).clamp(0.0, (ROWS - 1) as f32);
        let (column, row) = (x as usize, y as usize);
        let place = |column: usize, row: usize| self.places[row.min(ROWS - 1) * COLUMNS + column.min(last)];
        let mix = |a: Place, b: Place, much: f32| Place {
            lights: std::array::from_fn(|part| lerp(a.lights[part], b.lights[part], much)),
            color: std::array::from_fn(|part| lerp(a.color[part], b.color[part], much)),
        };
        let above = mix(place(column, row), place(column + 1, row), x.fract());
        mix(above, mix(place(column, row + 1), place(column + 1, row + 1), x.fract()), y.fract())
    }

    /// The colour of the shade at a place in points, and how dense it is there.
    fn shade(&self, patches: &[Patch], x: f32, y: f32, scale: Scale) -> ([f32; 3], f32) {
        let mut found = ([0.0; 3], 0.0);
        let mut place = None;
        for patch in patches {
            let much = patch.at(x, y);
            if much <= 0.0 {
                continue;
            }
            let place: &Place = place.get_or_insert_with(|| self.at(x / scale.width, y / scale.height));
            let behind = place.lights[if self.ink == Ink::Dark { 0 } else { 1 }];
            let dense = much * self.ink.needs(behind, patch.need);
            if dense > found.1 {
                found = (place.color, dense);
            }
        }
        found
    }

    /// Where it is seen, where the picture of it lies, and the picture. None: the words need nothing.
    pub fn print(
        &self,
        patches: &[Patch],
        (left, right): (f32, f32),
        scale: Scale,
    ) -> Option<(Bounds<Pixels>, Bounds<Pixels>, RenderImage)> {
        let (left, right) = (left * scale.width, right * scale.width);
        let texel = scale.width / TEXELS;
        let edge = |of: fn(&Patch) -> f32, most: fn(f32, f32) -> f32| patches.iter().map(of).reduce(most);
        let from = [edge(|own| own.left - own.soft, f32::min)?.max(left), edge(|own| own.top - own.soft, f32::min)?.max(0.0)];
        let to = [edge(|own| own.right + own.soft, f32::max)?.min(right), edge(|own| own.bottom + own.soft, f32::max)?.min(scale.height)];
        let from = from.map(|at| (at / texel).floor());
        let count = [0, 1].map(|side| ((to[side] / texel).ceil() - from[side]).max(1.0) as u32);
        let mut is_needed = false;
        let image = RgbaImage::from_fn(count[0], count[1], |x, y| {
            let at = [(from[0] + x as f32 + 0.5) * texel, (from[1] + y as f32 + 0.5) * texel];
            let (color, dense) = self.shade(patches, at[0], at[1], scale);
            is_needed |= dense > 0.004;
            // As the window wants it: blue first.
            let [red, green, blue] = color.map(|part| (part * 255.0).round() as u8);
            Rgba([blue, green, red, (dense * 255.0).round() as u8])
        });
        let at =
            Bounds::new(point(px(from[0] * texel), px(from[1] * texel)), size(px(count[0] as f32 * texel), px(count[1] as f32 * texel)));
        let part = Bounds::from_corners(point(px(left), px(0.0)), point(px(right), px(scale.height)));
        is_needed.then(|| (part.intersect(&at), at, RenderImage::new([Frame::new(image)])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALE: Scale = Scale { width: 1440.0, height: 900.0, unit: 1.0 };

    const ALL: [Patch; 1] = [Patch { left: 0.0, right: 1440.0, top: 500.0, bottom: 850.0, soft: 300.0, need: read::TITLE, much: 1.0 }];

    fn patch(left: f32, right: f32, soft: f32) -> Patch {
        Patch { left, right, top: 500.0, bottom: 850.0, soft, need: read::TITLE, much: 1.0 }
    }

    /// What a place looks like with the shade over it, and the shade alone.
    fn under(cloth: &Cloth, patches: &[Patch], behind: [f32; 3], x: f32, y: f32) -> ([f32; 3], f32) {
        let (ink, dense) = cloth.shade(patches, x, y, SCALE);
        (std::array::from_fn(|part| lerp(behind[part], ink[part], dense)), dense)
    }

    #[test]
    fn a_name_is_readable_and_its_strip_keeps_its_colour_beside_it() {
        let yellow = [0.95, 0.77, 0.35];
        let mut cloth = Cloth::default();
        cloth.step(&Seen::new(|_| ([read::luminance(yellow); 2], yellow)), Ink::Cream, &ALL, SCALE, (0.6, 0.8), 0.01);
        let name = [patch(988.0, 1028.0, 96.0)];
        let (seen, _) = under(&cloth, &name, yellow, 1008.0, 700.0);
        assert!(Ink::Cream.needs(read::luminance(seen), read::TITLE) < 0.03, "{seen:?}");
        for x in [870.0, 1146.0] {
            assert_eq!(under(&cloth, &name, yellow, x, 700.0).1, 0.0, "narrower than the strip");
        }
    }

    #[test]
    fn it_has_the_colour_of_each_place_and_nothing_of_the_strip_beside_it() {
        let (green, blue) = ([0.62, 0.95, 0.75], [0.6, 0.72, 0.98]);
        let seen = Seen::new(|room| {
            let color = if room.origin.x < 0.4 { green } else { blue };
            ([read::luminance(color); 2], color)
        });
        let title = [patch(64.0, 1100.0, 380.0)];
        let mut cloth = Cloth::default();
        cloth.step(&seen, Ink::Cream, &ALL, SCALE, (0.0, 0.4), 0.01);
        for x in [100.0, 570.0] {
            let ([red, green, blue], _) = under(&cloth, &title, green, x, 600.0);
            assert!(green > blue + 0.05 && green > red + 0.05, "{x}: {red} {green} {blue}");
        }
        cloth.step(&seen, Ink::Cream, &ALL, SCALE, (0.0, 1.0), 0.01);
        let ([_, green, blue], _) = under(&cloth, &title, blue, 900.0, 600.0);
        assert!(blue > green + 0.05, "{green} {blue}");
    }

    #[test]
    fn a_dark_picture_and_a_pale_one_under_dark_words_stay_as_they_are() {
        for (ink, light) in [(Ink::Cream, 0.3), (Ink::Dark, 0.8)] {
            let mut cloth = Cloth::default();
            cloth.step(&Seen::new(|_| ([light; 2], [light; 3])), ink, &ALL, SCALE, (0.0, 1.0), 0.01);
            assert!(cloth.print(&[patch(64.0, 900.0, 380.0)], (0.0, 1.0), SCALE).is_none(), "{ink:?}");
        }
    }

    #[test]
    fn it_gets_dense_sooner_than_thin() {
        let seen = |light: f32| Seen::new(move |_| ([light; 2], [light; 3]));
        let words = [patch(64.0, 900.0, 380.0)];
        let mut cloth = Cloth::default();
        cloth.step(&seen(0.3), Ink::Cream, &ALL, SCALE, (0.0, 1.0), 0.01);
        (0..12).for_each(|_| cloth.step(&seen(0.9), Ink::Cream, &ALL, SCALE, (0.0, 1.0), 1.0 / 60.0));
        let dense = cloth.shade(&words, 300.0, 600.0, SCALE).1;
        assert!(dense > 0.55, "{dense}");
        (0..6).for_each(|_| cloth.step(&seen(0.3), Ink::Cream, &ALL, SCALE, (0.0, 1.0), 1.0 / 60.0));
        assert!(cloth.shade(&words, 300.0, 600.0, SCALE).1 > dense * 0.5);
    }
}
