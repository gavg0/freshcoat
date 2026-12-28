//! Where a picture is drawn: a still tile by tile, a frame of the film in one go and only where it shows.

use freshcoat_kit::{EffectKind, Layer, PixelSize};
use objc2_metal::MTLPixelFormat;

use crate::gpu::{Gpu, Movement, Parameters, Texture};
use crate::own::Kernel;
use crate::renderer::slots;
use crate::{Cancel, PhotoSource, RenderError};

/// What the passes of one picture have in common.
#[derive(Clone, Copy)]
pub struct Sitting<'a> {
    pub gpu: &'a Gpu,
    pub movement: Movement,
    /// Layers may be on their way, `COMES`.
    pub comes: bool,
    /// How far through its movement it is, 0..1.
    pub share: f32,
    /// The hand under it, for the kernel that bends: where in the shader's own units, how much, nothing.
    pub hand: [f32; 4],
    /// The pixels that are drawn.
    pub width: usize,
    pub height: usize,
    /// The picture's own size.
    pub size: PixelSize,
    pub photos: &'a dyn PhotoSource,
    /// The small size of a photo is enough.
    pub saves: bool,
    pub cancel: &'a Cancel,
}

pub trait Easel {
    /// Something to draw on, as large as the picture.
    fn canvas(&mut self) -> Result<Texture, RenderError>;

    /// `reach` is how far around what is wanted the later passes look, in heights of the picture.
    fn run(&mut self, kernel: &Kernel, textures: &[&Texture], p: Parameters, reach: f32) -> Result<(), RenderError>;

    /// Nobody needs this one any more.
    fn done(&mut self, _canvas: Texture) {}
}

/// All of it, waiting for every pass.
pub struct Tiles<'a>(pub &'a Sitting<'a>);

impl Easel for Tiles<'_> {
    fn canvas(&mut self) -> Result<Texture, RenderError> {
        self.0.gpu.texture(self.0.width, self.0.height, MTLPixelFormat::RGBA16Float, false)
    }

    fn run(&mut self, kernel: &Kernel, textures: &[&Texture], p: Parameters, _reach: f32) -> Result<(), RenderError> {
        self.0.gpu.run(kernel, textures, p, self.0.width, self.0.height, self.0.cancel)
    }
}

/// More than any window is wide.
const EVERYWHERE: f32 = 100.0;

/// How far from a place a layer looks for what it shows there, in heights of the picture. From `fx` in shader.metal.
pub fn reach(layer: &Layer) -> f32 {
    let ([amount, size, _, extra], _) = slots(layer.kind.params(), &layer.values);
    let cell = 1.0 / size.max(1.0);
    match layer.kind {
        EffectKind::Reeded => (2.93 * amount + 0.6) * cell,
        EffectKind::GlassBlocks => (1.5 + 2.9 * amount) * cell,
        EffectKind::Frost => 0.12 * amount,
        EffectKind::Dots | EffectKind::Dither => 1.5 * cell,
        EffectKind::Engraving => 1.5 * cell + 0.02,
        EffectKind::Stipple => 3.0 * cell,
        EffectKind::Riso => 0.02 * amount,
        EffectKind::Spray => 0.51 * amount,
        EffectKind::Streaks => 0.61 * amount,
        EffectKind::Shards => 0.33 * amount,
        EffectKind::Slices => 0.51 * amount,
        EffectKind::Split => 0.05 * amount * (1.0 + 1.6 * extra),
        EffectKind::Bloom => size,
        EffectKind::Lines | EffectKind::Paper | EffectKind::Recolour | EffectKind::Text => 0.0,
        EffectKind::FallOut | EffectKind::Ascii | EffectKind::Swirl | EffectKind::Stretch | EffectKind::Mirror | EffectKind::Own(_) => {
            EVERYWHERE
        }
    }
}
