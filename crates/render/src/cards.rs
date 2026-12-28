//! Prints that lie over a frame of the film: turned, bent round a middle, with a rim and a shadow. Each is laid over what is there.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use freshcoat_kit::{PixelSize, Recipe};
use objc2_metal::MTLPixelFormat;

use crate::RenderError;
use crate::batch::Batch;
use crate::bitmap::Drawn;
use crate::gpu::{Gpu, Pipeline, Texture};

/// A picture or a word that was drawn before: BGRA in sRGB, multiplied by its alpha.
pub struct Plate {
    id: u64,
    width: usize,
    height: usize,
    bgra: Arc<[u8]>,
}

impl Plate {
    pub fn new(width: usize, height: usize, bgra: impl Into<Arc<[u8]>>) -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let bgra = bgra.into();
        let is_whole = width > 0 && height > 0 && bgra.len() >= width * height * 4;
        is_whole.then(|| Self { id: NEXT.fetch_add(1, Ordering::Relaxed), width, height, bgra })
    }

    pub fn of(drawn: &Drawn) -> Option<Self> {
        Self::new(drawn.width, drawn.height, drawn.bgra.clone())
    }

    /// Three of its colours, from one corner to the other: what a picture looks like before it is drawn.
    pub fn colors(recipe: &Recipe) -> Self {
        const SIDE: usize = 4;
        let lit = recipe.lit_colors().map(|color| color.bytes());
        let at = |index: usize| lit[(index % SIDE + SIDE - 1 - index / SIDE) * 3 / (2 * SIDE - 1)];
        let bgra: Vec<u8> = (0..SIDE * SIDE).flat_map(|index| [at(index)[2], at(index)[1], at(index)[0], 255]).collect();
        Self::new(SIDE, SIDE, bgra).expect("four by four")
    }

    #[cfg(test)]
    pub fn bgra(&self) -> &[u8] {
        &self.bgra
    }

    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height as f32
    }
}

impl PartialEq for Plate {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::fmt::Debug for Plate {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Plate {} ({} x {})", self.id, self.width, self.height)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Print {
    /// Drawn for every frame, as fine as the window. For large ones, and few of them.
    Picture(Arc<Recipe>),
    Plate(Arc<Plate>),
}

/// Lengths are shares of the window's height.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub print: Print,
    /// Its middle, in shares of the window with y going down.
    pub at: [f32; 2],
    pub size: [f32; 2],
    /// Clockwise, in radians.
    pub turn: f32,
    /// 1 to the radius of the ring it is a piece of, 0 is flat. Its top is the outer edge.
    pub curve: f32,
    pub radius: f32,
    /// A cream edge, inside.
    pub rim: f32,
    pub shadow: f32,
    /// 1 as it is, 0 black.
    pub light: f32,
    pub shown: f32,
}

impl Card {
    pub fn new(print: Print, at: [f32; 2], size: [f32; 2]) -> Self {
        Self { print, at, size, turn: 0.0, curve: 0.0, radius: 0.0, rim: 0.0, shadow: 0.0, light: 1.0, shown: 1.0 }
    }

    pub fn is_seen(&self) -> bool {
        self.shown > 0.0 && self.size.iter().all(|side| *side > 0.0)
    }
}

/// `C` in film.metal.
#[repr(C)]
#[derive(Clone, Copy)]
struct Laid {
    /// The window in pixels, and where the kernel begins.
    size: [f32; 2],
    offset: [f32; 2],
    at: [f32; 2],
    half: [f32; 2],
    /// Cosine and sine.
    turn: [f32; 2],
    curve: f32,
    radius: f32,
    rim: f32,
    shadow: f32,
    light: f32,
    shown: f32,
    grain: f32,
    vignette: f32,
    is_raw: f32,
    pad: f32,
}

/// How far a shadow reaches around a card, in shares of the window's height.
const SHADE: f32 = 0.045;

/// The plates of the last frames, so none is loaded twice.
#[derive(Default)]
pub struct Plates {
    kept: HashMap<u64, (Texture, u32, u32)>,
    frame: u32,
}

/// So many frames a plate stays that isn't seen. One as large as a window takes too much memory for that.
const STAYS: u32 = 240;
const LARGE_STAYS: u32 = 12;
const LARGE: usize = 1_000_000;

impl Plates {
    pub fn turn(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        let now = self.frame;
        self.kept.retain(|_, (_, seen, stays)| now.wrapping_sub(*seen) < *stays);
    }

    pub fn texture(&mut self, gpu: &Gpu, plate: &Plate) -> Result<Texture, RenderError> {
        if let Some((texture, seen, _)) = self.kept.get_mut(&plate.id) {
            *seen = self.frame;
            return Ok(texture.clone());
        }
        let texture = gpu.uploaded(&plate.bgra, plate.width, plate.height, MTLPixelFormat::BGRA8Unorm)?;
        let stays = if plate.width * plate.height > LARGE { LARGE_STAYS } else { STAYS };
        self.kept.insert(plate.id, (texture.clone(), self.frame, stays));
        Ok(texture)
    }
}

/// `print` is a picture that still needs its last touch if `raw` says how much grain and vignette that is.
pub fn lay(batch: &Batch, pipeline: &Pipeline, print: &Texture, raw: Option<[f32; 2]>, card: &Card, window: PixelSize) {
    let (wide, high) = (window.width as f32, window.height as f32);
    let half = card.size.map(|side| side * high / 2.0);
    let at = [card.at[0] * wide, card.at[1] * high];
    let around = if card.shadow > 0.0 { SHADE * high } else { 0.0 } + 2.0;
    // Bent, it stays within the circle round its middle that holds it flat.
    let reach = half[0].hypot(half[1]);
    let (cos, sin) = (card.turn.cos(), card.turn.sin());
    let room =
        if card.curve > 0.0 { [reach; 2] } else { [half[0] * cos.abs() + half[1] * sin.abs(), half[0] * sin.abs() + half[1] * cos.abs()] };
    let edge = |side: usize, most: f32| {
        let from = (at[side] - room[side] - around).floor().clamp(0.0, most);
        (from, (at[side] + room[side] + around).ceil().clamp(0.0, most) - from)
    };
    let ((left, across), (top, down)) = (edge(0, wide), edge(1, high));
    if across < 1.0 || down < 1.0 {
        return;
    }
    let [grain, vignette] = raw.unwrap_or_default();
    let laid = Laid {
        size: [wide, high],
        offset: [left, top],
        at,
        half,
        turn: [cos, sin],
        curve: card.curve / high,
        radius: (card.radius * high).min(half[0]).min(half[1]),
        rim: card.rim * high,
        shadow: card.shadow,
        light: card.light,
        shown: card.shown.min(1.0),
        grain,
        vignette,
        is_raw: f32::from(raw.is_some()),
        pad: 0.0,
    };
    batch.run(pipeline, &[print], &laid, (across as usize, down as usize));
}
