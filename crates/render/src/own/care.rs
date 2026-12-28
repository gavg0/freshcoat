//! A file can be quick whenever it is tried and slow at a certain seed or moment. It always comes to an end, but the chip can't be
//! called back before, and nothing else is drawn meanwhile. So its pictures are drawn in pieces that are over soon, and one that
//! takes far longer than it did when it was tried is put aside.

use std::collections::HashMap;
use std::sync::Mutex;

use freshcoat_kit::{Own, OwnFile, Palette, Recipe, ShapeKind};
use objc2_metal::MTLPixelFormat;

use crate::RenderError;
use crate::batch::Batch;
use crate::gpu::{Gpu, Parameters, Pipeline, Texture};
use crate::renderer::{lock, slots};

/// A kernel, and whether somebody has to keep an eye on it.
#[derive(Clone)]
pub struct Kernel {
    pub pipeline: Pipeline,
    pub care: Option<Care>,
}

impl From<Pipeline> for Kernel {
    fn from(pipeline: Pipeline) -> Self {
        Self { pipeline, care: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Care {
    own: Own,
    stamp: u64,
    limit: u32,
    weight: f32,
}

/// Pixels times what each may cost, for a piece. The dearest words there are keep an M3 Pro busy for a quarter of a second with
/// it, the slowest Mac for about one.
const PIECE: f32 = 1.3e11;
/// A picture may be this much slower than the trial. Sliders and seeds make some difference.
const SLOWER: f32 = 5.0;
/// Milliseconds over what it may take, added up over all its pictures. Time it doesn't need is taken off again.
const OVER: f32 = 1000.0;
/// What counts as light. Below it the measuring says little.
pub const LIGHT: f32 = 10.0;

/// How long the chip takes for included shapes, and who took too long.
#[derive(Default)]
pub struct Watch {
    usual: Mutex<Option<f32>>,
    over: Mutex<HashMap<(Own, u64), f32>>,
}

impl Care {
    pub fn of(file: &OwnFile) -> Self {
        Self { own: file.own, stamp: file.stamp, limit: file.limit, weight: file.weight.max(LIGHT) }
    }

    /// How many pixels may be on their way together.
    pub fn piece(self) -> usize {
        (PIECE / self.limit.max(1) as f32) as usize
    }

    /// `pixels` took so many milliseconds. An error when that was too long, once more and once too often.
    pub fn saw(self, gpu: &Gpu, pixels: usize, took: f32) -> Result<(), RenderError> {
        let (size, key) = (pixels as f32 / 1e6, (self.own, self.stamp));
        let may = |usual: f32| usual * self.weight * SLOWER * size;
        let usual = gpu.watch.usual(gpu)?;
        {
            let mut all = lock(&gpu.watch.over);
            let over = all.entry(key).or_default();
            *over = (*over + took - may(usual)).max(0.0);
            if *over < OVER {
                return Ok(());
            }
            *over = 0.0;
        }
        // Somebody else may keep the chip busy. Then everything takes longer.
        if took < may(measured(gpu)?) {
            return Ok(());
        }
        self.own.rest(self.stamp);
        Err(RenderError::ShapeRests(self.own))
    }
}

impl Watch {
    /// Milliseconds for a million pixels of an included shape, at best.
    fn usual(&self, gpu: &Gpu) -> Result<f32, RenderError> {
        if let Some(known) = *lock(&self.usual) {
            return Ok(known);
        }
        measured(gpu)
    }
}

/// The same right now. Takes some twenty milliseconds.
pub fn measured(gpu: &Gpu) -> Result<f32, RenderError> {
    const SIZE: (usize, usize) = (640, 400);
    let recipe = Recipe::shaped(ShapeKind::Pour, [], Palette::PLUM.colors);
    let mut p = Parameters { size: [SIZE.0 as f32, SIZE.1 as f32], kind: ShapeKind::Pour.kernel(), seed: 7.0, ..Default::default() };
    (p.a, p.b) = slots(ShapeKind::Pour.params(), &Default::default());
    p.pal.iter_mut().zip(freshcoat_kit::Inks::new(&recipe).linear).for_each(|(slot, ink)| *slot = ink);
    let to = gpu.texture(SIZE.0, SIZE.1, MTLPixelFormat::RGBA16Float, false)?;
    let now = gpu.speed(gpu.base(), &[&to], p, SIZE, 5)?;
    let mut usual = lock(&gpu.watch.usual);
    *usual = Some(usual.map_or(now, |known| known.min(now)));
    Ok(now)
}

impl Gpu {
    /// One piece of a picture without tiles.
    pub fn piece(&self, pipeline: &Pipeline, textures: &[&Texture], p: Parameters, size: (usize, usize)) -> Result<(), RenderError> {
        let batch = Batch::new(self)?;
        batch.run(pipeline, textures, &p, size);
        batch.go().wait().map(|_| ())
    }

    /// Milliseconds for a million pixels. A chip that had nothing to do is four times slower at first, so it is asked several
    /// times, for a few milliseconds each.
    pub fn speed(
        &self,
        pipeline: &Pipeline,
        textures: &[&Texture],
        p: Parameters,
        size: (usize, usize),
        times: usize,
    ) -> Result<f32, RenderError> {
        let piece = |passes: usize| {
            let batch = Batch::new(self)?;
            (0..passes).for_each(|_| batch.run(pipeline, textures, &p, size));
            Ok::<_, RenderError>(batch.go().wait()? / passes as f32)
        };
        let once = piece(1)?;
        let passes = (3.0 / once.max(0.01)).ceil().clamp(1.0, 20.0) as usize;
        let fastest = (1..times).try_fold(once, |fastest, _| Ok::<_, RenderError>(piece(passes)?.min(fastest)))?;
        Ok(fastest / (size.0 * size.1) as f32 * 1e6)
    }
}
