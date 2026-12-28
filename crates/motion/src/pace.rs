//! How a loop is drawn when its picture takes long: fewer drawings with blends between them, or simpler ones. Only where nobody
//! can tell.

use std::time::{Duration, Instant};

use freshcoat_render::{Bitmap, Quality, RenderError};

use crate::loops::FRAMES;

/// With this for each frame, and what filming it takes on top, a whole loop takes a minute and a half.
const ENOUGH: Duration = Duration::from_millis(130);
/// Moments of the loop where a pace is tried out.
const PLACES: [u32; 3] = [100, 260, 420];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// Every how many frames one is drawn. Divides the loop.
    every: u32,
    quality: Quality,
}

impl Pace {
    const BEST: Self = Self { every: 1, quality: Quality::Full };

    /// Draws the picture a few times to find out. `draw` takes a share of the loop.
    pub fn find(draw: &impl Fn(f32, Quality) -> Result<Bitmap, RenderError>) -> Result<Self, RenderError> {
        // The first drawing can have to wait for its shaders.
        for at in 1..=2 {
            let began = Instant::now();
            draw(share(at), Quality::Full)?;
            if began.elapsed() <= ENOUGH {
                return Ok(Self::BEST);
            }
        }
        if is_as_good_simpler(draw)? {
            return Ok(Self { quality: Quality::Draft, ..Self::BEST });
        }
        // The least work first, not just enough of it: how long a drawing takes depends on what else the Mac does.
        for every in [6, 4, 3, 2] {
            if blends(draw, every)? {
                return Ok(Self { every, ..Self::BEST });
            }
        }
        Ok(Self::BEST)
    }
}

/// The share of colour values that may be far off. An edge that moves by a pixel gets a little softer here and there. From twice as
/// many on it looks doubled.
const FEW: f64 = 0.0003;
/// How far off they may be on average, of 255. The film itself is further off.
const CLOSE: f64 = 0.5;

fn share(index: u32) -> f32 {
    (index % FRAMES) as f32 / FRAMES as f32
}

/// Whether blending gives what would be drawn. It does while things move less than their edges are wide.
fn blends(draw: &impl Fn(f32, Quality) -> Result<Bitmap, RenderError>, every: u32) -> Result<bool, RenderError> {
    for place in PLACES {
        let middle = every / 2;
        let (before, after) = (draw(share(place), Quality::Full)?, draw(share(place + every), Quality::Full)?);
        let mixed = blend(&before, &after, middle, every);
        let (far, mean) = apart(&mixed, &draw(share(place + middle), Quality::Full)?);
        if far > FEW || mean > CLOSE {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether one pass per pixel gives the same edges, lights and darks, and hardly more grain. The film takes some of that away.
fn is_as_good_simpler(draw: &impl Fn(f32, Quality) -> Result<Bitmap, RenderError>) -> Result<bool, RenderError> {
    let (full, draft) = (draw(0.0, Quality::Full)?, draw(0.0, Quality::Draft)?);
    let (far, mean) = apart(&full, &draft);
    Ok(far <= FEW && mean <= CLOSE && lights_apart(&full, &draft) <= 0.15)
}

/// The share of colour values that are far apart, which is what a doubled edge leaves, and how far they are apart on average.
fn apart(one: &Bitmap, two: &Bitmap) -> (f64, f64) {
    const FAR: u8 = 16;
    let (mut far, mut sum) = (0_u32, 0_u64);
    for (one, two) in one.bgra.iter().zip(two.bgra.iter()) {
        let apart = one.abs_diff(*two);
        far += u32::from(apart > FAR);
        sum += u64::from(apart);
    }
    // The fourth byte is the same everywhere.
    let values = (one.bgra.len() / 4 * 3) as f64;
    (f64::from(far) / values, sum as f64 / values)
}

/// How far averages of 16 x 16 pixels are apart, on average.
fn lights_apart(one: &Bitmap, two: &Bitmap) -> f64 {
    const TILE: usize = 16;
    let columns = one.width.div_ceil(TILE);
    let mut tiles = vec![[0_i32; 3]; columns * one.height.div_ceil(TILE)];
    for (index, (one_pixel, two_pixel)) in one.bgra.as_chunks::<4>().0.iter().zip(two.bgra.as_chunks::<4>().0).enumerate() {
        let tile = &mut tiles[index / one.width / TILE * columns + index % one.width / TILE];
        for channel in 0..3 {
            tile[channel] += i32::from(one_pixel[channel]) - i32::from(two_pixel[channel]);
        }
    }
    let sum: u64 = tiles.iter().flatten().map(|apart| u64::from(apart.unsigned_abs())).sum();
    sum as f64 / (one.bgra.len() / 4 * 3) as f64
}

/// `step` of `steps` on the way from one picture to the other. Eight bytes at a time: this runs for most frames.
fn blend(from: &Bitmap, to: &Bitmap, step: u32, steps: u32) -> Bitmap {
    const EVEN: u64 = 0x00ff_00ff_00ff_00ff;
    const HALF: u64 = 0x0080_0080_0080_0080;
    let share = u64::from(step * 256 / steps);
    let mix = |from: u64, to: u64| (((from & EVEN) * (256 - share) + (to & EVEN) * share + HALF) >> 8) & EVEN;
    let mut bytes = from.bgra.to_vec();
    let (pairs, rest) = bytes.as_chunks_mut::<8>();
    let (others, last) = to.bgra.as_chunks::<8>();
    for (pair, other) in pairs.iter_mut().zip(others) {
        let (is, goal) = (u64::from_le_bytes(*pair), u64::from_le_bytes(*other));
        *pair = (mix(is, goal) | (mix(is >> 8, goal >> 8) << 8)).to_le_bytes();
    }
    for (byte, other) in rest.iter_mut().zip(last) {
        *byte = mix(u64::from(*byte), u64::from(*other)) as u8;
    }
    let mut mixed = from.clone();
    mixed.bgra = bytes.into();
    mixed
}

/// The frames of a loop, drawn at a pace.
pub struct Frames<D> {
    pace: Pace,
    draw: D,
    /// The two drawings around the frame that was asked for last.
    held: Vec<(u32, Bitmap)>,
}

impl<D: Fn(f32, Quality) -> Result<Bitmap, RenderError>> Frames<D> {
    pub fn new(pace: Pace, draw: D) -> Self {
        Self { pace, draw, held: Vec::new() }
    }

    pub fn get(&mut self, index: u32) -> Result<Bitmap, RenderError> {
        let Pace { every, quality } = self.pace;
        if every == 1 {
            return (self.draw)(share(index), quality);
        }
        let step = index % every;
        let before = self.drawn(index - step)?;
        if step == 0 {
            return Ok(before);
        }
        let after = self.drawn(index - step + every)?;
        Ok(blend(&before, &after, step, every))
    }

    fn drawn(&mut self, index: u32) -> Result<Bitmap, RenderError> {
        if let Some((_, there)) = self.held.iter().find(|(known, _)| *known == index) {
            return Ok(there.clone());
        }
        if self.held.len() > 1 {
            self.held.remove(0);
        }
        let made = (self.draw)(share(index), self.pace.quality)?;
        self.held.push((index, made.clone()));
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::av::srgb;

    const WIDTH: usize = 200;

    /// Bars that move by up to `speed` pixels a frame, with edges `edge` pixels wide.
    fn bars(at: f32, quality: Quality, speed: f32, edge: f32, differs: bool) -> Bitmap {
        let middle = (at * std::f32::consts::TAU).sin() * speed * FRAMES as f32 / std::f32::consts::TAU;
        let rough = if differs && quality == Quality::Draft { 20 } else { 0 };
        let pixel = |index: usize| {
            let place = ((index % WIDTH) as f32 - middle).rem_euclid(100.0);
            let light = (place.min(100.0 - place) / edge).min(1.0) * 200.0;
            [light as u8 + rough, light as u8, 30, 255]
        };
        srgb(WIDTH, 40, (0..WIDTH * 40).flat_map(pixel).collect()).expect("a picture")
    }

    fn slowly(picture: Bitmap) -> Result<Bitmap, RenderError> {
        std::thread::sleep(ENOUGH * 5 / 2);
        Ok(picture)
    }

    #[test]
    fn what_is_quick_is_drawn_in_full() {
        assert_eq!(Pace::find(&|at, quality| Ok(bars(at, quality, 0.1, 50.0, false))), Ok(Pace::BEST));
    }

    #[test]
    fn only_what_nobody_can_tell_is_drawn_less() {
        let found = |speed, edge, differs| Pace::find(&|at, quality| slowly(bars(at, quality, speed, edge, differs))).expect("a pace");
        assert_eq!(found(0.1, 50.0, true), Pace { every: 6, quality: Quality::Full });
        assert_eq!(found(3.0, 1.0, false), Pace { every: 1, quality: Quality::Draft });
        assert_eq!(found(3.0, 1.0, true), Pace::BEST);
    }

    #[test]
    fn blends_are_rounded() {
        let picture = |shift: usize| srgb(5, 3, (0..60).map(|index| (index * 37 + shift) as u8).collect()).expect("a picture");
        let (from, to) = (picture(0), picture(91));
        for (step, steps) in [(1, 2), (1, 3), (3, 4), (2, 4)] {
            let mixed = blend(&from, &to, step, steps);
            let goal = |(from, to): (&u8, &u8)| f64::from(*from) + (f64::from(*to) - f64::from(*from)) * f64::from(step) / f64::from(steps);
            let wanted: Vec<f64> = from.bgra.iter().zip(to.bgra.iter()).map(goal).collect();
            assert!(mixed.bgra.iter().zip(wanted).all(|(is, wanted)| (f64::from(*is) - wanted).abs() < 1.5), "{step} of {steps}");
        }
    }

    #[test]
    fn a_failure_is_passed_on() {
        assert_eq!(Pace::find(&|_, _| Err(RenderError::Cancelled)), Err(RenderError::Cancelled));
    }

    #[test]
    fn blends_lie_between_drawings() {
        let asked = RefCell::new(Vec::new());
        let grey = |at: f32, _| {
            asked.borrow_mut().push((at * FRAMES as f32).round() as u32);
            let value = (at * FRAMES as f32).round() as u32 % 50 * 4;
            Ok(srgb(2, 1, vec![value as u8; 8]).expect("a picture"))
        };
        let mut frames = Frames::new(Pace { every: 4, quality: Quality::Full }, grey);
        for index in (0..7).chain(0..13) {
            assert_eq!(frames.get(index).expect("a frame").bgra[0], (index * 4) as u8, "{index}");
        }
        assert_eq!(*asked.borrow(), [0, 4, 8, 0, 4, 8, 12]);
        // The loop's last drawing is its first.
        frames.get(FRAMES - 1).expect("a frame");
        assert_eq!(asked.borrow().last(), Some(&0));
    }
}
