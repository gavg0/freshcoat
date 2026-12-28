//! How finely the pictures of a frame are drawn, so that enough frames reach the window. What lies over them, the edges of glass
//! and the grain, always has every pixel of the window.

use std::collections::HashMap;

use freshcoat_kit::PixelSize;

/// Milliseconds of the graphics chip for one picture that fills the window, and for all of them on the way to the next.
const ALONE: f32 = 7.5;
const PASSING: f32 = 5.0;
const LEAST: f32 = 0.375;
const STEP: f32 = 1.0 / 16.0;
/// So many frames in a row have to have room for a finer one while nothing else changes.
const PATIENCE: u32 = 24;

/// What a picture is made of, and the share of the window that is drawn of it.
pub type Work = [(u64, f32)];

pub struct Detail {
    /// Milliseconds for a million pixels of each kind of picture.
    costs: HashMap<u64, f32>,
    kinds: Vec<u64>,
    now: f32,
    roomy: u32,
}

impl Default for Detail {
    fn default() -> Self {
        Self { costs: HashMap::new(), kinds: Vec::new(), now: LEAST, roomy: 0 }
    }
}

impl Detail {
    /// A new kind of picture is taken for a dear one until it was drawn once.
    const UNKNOWN: f32 = 1.6;

    fn cost(&self, work: &Work, size: PixelSize) -> f32 {
        let pixels = size.width as f32 * size.height as f32 / 1e6;
        work.iter().map(|(kind, part)| self.costs.get(kind).copied().unwrap_or(Self::UNKNOWN) * part * pixels).sum()
    }

    /// Pixels of the pictures to one of the window, along a side.
    pub fn pick(&mut self, work: &Work, passes: bool, size: PixelSize) -> f32 {
        let room = if passes { PASSING } else { ALONE };
        let fits = (room / self.cost(work, size).max(0.001)).sqrt().clamp(LEAST, 1.0);
        let fits = (fits / STEP + 0.001).floor() * STEP;
        let is_other = !work.iter().map(|(kind, _)| kind).eq(&self.kinds);
        self.kinds = work.iter().map(|(kind, _)| *kind).collect();
        // A little too dear is no reason to change what somebody looks at.
        let is_late = fits < self.now - STEP * 1.5;
        self.roomy = if fits > self.now { self.roomy + 1 } else { 0 };
        if is_other || is_late || self.roomy > PATIENCE {
            (self.now, self.roomy) = (fits, 0);
        }
        self.now
    }

    pub fn learn(&mut self, work: &Work, size: PixelSize, detail: f32, took: f32) {
        let ratio = took / (self.cost(work, size) * detail * detail).max(0.001);
        for (kind, _) in work {
            let known = self.costs.get(kind).copied();
            let step = if known.is_some() { ratio.clamp(0.25, 4.0).powf(0.15) } else { ratio };
            self.costs.insert(*kind, (known.unwrap_or(Self::UNKNOWN) * step).clamp(0.02, 50.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: PixelSize = PixelSize { width: 2000, height: 1250 };

    /// Draws a second of frames that take what `cost` says for a million pixels.
    fn run(detail: &mut Detail, work: &Work, cost: f32) -> f32 {
        let mut now = 0.0;
        for _ in 0..120 {
            now = detail.pick(work, false, SIZE);
            let pixels: f32 = work.iter().map(|(_, part)| part * 2.5 * now * now).sum();
            detail.learn(work, SIZE, now, pixels * cost);
        }
        now
    }

    #[test]
    fn it_finds_what_fits() {
        let mut detail = Detail::default();
        assert_eq!(run(&mut detail, &[(1, 1.0)], 1.0), 1.0);
        let dear = run(&mut detail, &[(2, 1.0)], 8.0);
        assert!((0.55..=0.62).contains(&dear), "{dear}");
        assert_eq!(run(&mut detail, &[(3, 1.0)], 200.0), LEAST);
    }

    #[test]
    fn a_picture_that_stays_keeps_its_detail_when_costs_waver() {
        let mut detail = Detail::default();
        let before = run(&mut detail, &[(1, 1.0)], 6.0);
        for index in 0..200 {
            assert_eq!(detail.pick(&[(1, 1.0)], false, SIZE), before);
            detail.learn(&[(1, 1.0)], SIZE, before, 2.5 * before * before * if index % 2 == 0 { 5.4 } else { 6.6 });
        }
    }

    #[test]
    fn a_known_picture_that_joins_is_counted_at_once() {
        let mut detail = Detail::default();
        run(&mut detail, &[(1, 1.0)], 2.0);
        run(&mut detail, &[(2, 1.0)], 2.0);
        let both = detail.pick(&[(1, 1.0), (2, 1.0)], true, SIZE);
        assert!(both * both * 2.5 * 4.0 <= PASSING * 1.1 && both > 0.6, "{both}");
    }
}
