//! Draws a `Shot`: the pictures of up to two faces with the real recipes, and over them one pass that makes the way from one to
//! the other and the last touch every picture gets.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use freshcoat_kit::{EffectKind, Layer, PixelSize, Recipe, ShapeKind};
use objc2::rc::autoreleasepool;
use objc2_metal::MTLPixelFormat;

use crate::batch::{Batch, Paper};
use crate::cards::{self, Plates, Print};
use crate::easel::{Easel, Sitting, Tiles, reach};
use crate::gpu::{Gpu, Movement, Parameters, Texture};
use crate::own::Kernel;
use crate::renderer::slots;
use crate::{Bend, Cancel, Face, Passage, PhotoSource, RenderError, Shot, Strip, WallpaperRenderer, Way, moves};

/// Rows of a face without its grain. Few enough that nothing is left of it, and finer than what a sprayed picture still shows.
const SMOOTH: usize = 24;

/// Freshcoat's black, `ground` in freshcoat-ui.
const GROUND: [u8; 3] = [0x12, 0x10, 0x11];

/// A frame of the film. Unlike a `Drawn` it can have holes: BGRA in sRGB, not multiplied by its alpha.
pub struct Composed {
    pub width: usize,
    pub height: usize,
    pub bgra: Vec<u8>,
    /// The same without its cards, for a change that may have to be held. A held frame with them would show them twice.
    pub bare: Option<Vec<u8>>,
    /// Milliseconds the graphics chip took for the pictures, and for putting them together.
    pub pictures: f32,
    pub join: f32,
}

/// A frame to hold on to, as `Composed` has it.
#[derive(Clone, Copy)]
pub struct Still<'a> {
    pub width: usize,
    pub height: usize,
    pub bgra: &'a [u8],
}

/// Keeps what it draws on between two frames. For one thread.
pub struct Composer {
    renderer: Arc<WallpaperRenderer>,
    photos: Arc<dyn PhotoSource>,
    canvases: Canvases,
    held: Option<Texture>,
    plates: Plates,
    /// The next frame follows soon. Only two large photos stay in memory, so with more of them it takes small ones.
    pub hurries: bool,
}

/// Textures of one size.
#[derive(Default)]
struct Canvases {
    size: (usize, usize),
    free: Vec<Texture>,
    /// Each half as large as the one before, for the two faces.
    halves: [Vec<Texture>; 2],
}

impl Canvases {
    fn fit(&mut self, size: (usize, usize)) {
        if self.size != size {
            *self = Self { size, ..Self::default() };
        }
    }

    fn take(&mut self, gpu: &Gpu) -> Result<Texture, RenderError> {
        self.free.pop().map_or_else(|| gpu.texture(self.size.0, self.size.1, MTLPixelFormat::RGBA16Float, false), Ok)
    }
}

/// Draws a part of a picture in the frame's batch.
struct Quick<'a> {
    gpu: &'a Gpu,
    batch: &'a Batch,
    canvases: &'a mut Canvases,
    /// Left, top, right and bottom of what is wanted, in shares.
    part: [f32; 4],
}

impl Easel for Quick<'_> {
    fn canvas(&mut self) -> Result<Texture, RenderError> {
        self.canvases.take(self.gpu)
    }

    fn run(&mut self, kernel: &Kernel, textures: &[&Texture], mut p: Parameters, reach: f32) -> Result<(), RenderError> {
        let (width, height) = self.canvases.size;
        let around = reach * height as f32 + 1.0;
        let cut = |from: f32, to: f32, side: usize| {
            let from = (from * side as f32 - around).floor().clamp(0.0, side as f32) as usize;
            (from, ((to * side as f32 + around).ceil().clamp(0.0, side as f32) as usize).saturating_sub(from))
        };
        let ((x, wide), (y, tall)) = (cut(self.part[0], self.part[2], width), cut(self.part[1], self.part[3], height));
        if wide == 0 || tall == 0 {
            return Ok(());
        }
        p.offset = [x as f32, y as f32];
        let Some(care) = kernel.care else {
            self.batch.run(&kernel.pipeline, textures, &p, (wide, tall));
            return Ok(());
        };
        // The next one is ready while one is drawn, as in `Gpu::run`.
        let rows = (care.piece() / wide).clamp(1, tall);
        let mut before = (self.batch.send()?, 0);
        for row in (0..tall).step_by(rows) {
            p.offset[1] = (y + row) as f32;
            let size = (wide, rows.min(tall - row));
            self.batch.run(&kernel.pipeline, textures, &p, size);
            let (sent, pixels) = std::mem::replace(&mut before, (self.batch.send()?, size.0 * size.1));
            let took = self.batch.waited(sent)?;
            if pixels > 0 {
                care.saw(self.gpu, pixels, took)?;
            }
        }
        care.saw(self.gpu, before.1, self.batch.waited(before.0)?)
    }

    fn done(&mut self, canvas: Texture) {
        self.canvases.free.push(canvas);
    }
}

/// `Side` in film.metal.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Side {
    kind: i32,
    under: i32,
    grain: f32,
    vignette: f32,
}

const BLACK: i32 = 0;
const CLEAR: i32 = 1;
const PICTURE: i32 = 2;
const STRIPS: i32 = 3;
const HELD: i32 = 4;
const GREY: i32 = 5;

/// `J` in film.metal.
#[repr(C)]
#[derive(Clone, Copy)]
struct Join {
    size: [f32; 2],
    at: [f32; 2],
    done: f32,
    way: i32,
    /// How much grain is in each face, for a lens that has to be clear all the same.
    rough: [f32; 2],
    ground: [f32; 4],
    side: [Side; 2],
}

/// `R` in film.metal.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Stamp {
    size: [f32; 2],
    offset: [f32; 2],
    edge: [f32; 4],
    shift: f32,
    grain: f32,
    vignette: f32,
    pad: f32,
}

impl Composer {
    pub fn new(renderer: Arc<WallpaperRenderer>, photos: Arc<dyn PhotoSource>) -> Self {
        Self { renderer, photos, canvases: Canvases::default(), held: None, plates: Plates::default(), hurries: false }
    }

    /// What `Face::Held` shows from now on.
    pub fn hold(&mut self, still: Option<Still>) -> Result<(), RenderError> {
        self.held = match still {
            Some(Still { width, height, bgra }) => Some(self.renderer.gpu()?.uploaded(bgra, width, height, MTLPixelFormat::BGRA8Unorm)?),
            None => None,
        };
        Ok(())
    }

    /// Lets go of everything it would draw on again.
    pub fn rest(&mut self) {
        self.canvases = Canvases::default();
        self.plates = Plates::default();
    }

    /// The shot in `size`, at a share of the movement. The pictures under it are drawn at `detail` times that size, 2 for the
    /// quality of a still, which `cancel` can stop.
    pub fn compose(&mut self, shot: &Shot, share: f32, size: PixelSize, detail: f32, cancel: &Cancel) -> Result<Composed, RenderError> {
        cancel.check()?;
        autoreleasepool(|_| {
            let renderer = self.renderer.clone();
            let gpu = renderer.gpu()?;
            let kernels = gpu.film()?;
            let side = |side: u32| ((side as f32 * detail).round() as usize).clamp(1, 16384);
            self.canvases.fit((side(size.width), side(size.height)));
            let (faces, passage) = faces(shot);
            let mut join = Join {
                size: [size.width as f32, size.height as f32],
                at: shares(passage.map_or([0.5; 2], |passage| passage.at), size),
                done: passage.map_or(0.0, |passage| passage.done),
                way: passage.map_or(0, |passage| passage.way as i32),
                rough: [0.0; 2],
                ground: ground(),
                side: [Side::default(); 2],
            };
            let batch = Batch::new(gpu)?;
            let saves = self.hurries && photos_in(&faces) > 2;
            let hand = Hand { renderer: &renderer, photos: &*self.photos, batch: &batch, share, size, detail, saves, cancel };
            let mut drawn = [None, None];
            for ((face, side), drawn) in faces.iter().zip(&mut join.side).zip(&mut drawn) {
                *drawn = hand.face(face, shot.bend, side, &mut self.canvases)?;
            }
            let blank = gpu.texture(1, 1, MTLPixelFormat::RGBA16Float, false)?;
            let held = self.held.as_ref().unwrap_or(&blank);
            let mut smooth = [None, None];
            if passage.is_some_and(|passage| passage.way == Way::Ring) {
                for (index, face) in faces.iter().enumerate() {
                    let (picture, grain) = match face {
                        Face::Picture(recipe) => (drawn[index].as_ref(), grain(recipe)),
                        // Whatever is in it: the grain of a frame is drawn into it.
                        Face::Held => (Some(held), 1.0),
                        _ => (None, 0.0),
                    };
                    if let Some(picture) = picture.filter(|_| grain > 0.0) {
                        join.rough[index] = grain;
                        smooth[index] = Some(smoothed(gpu, &batch, picture, &mut self.canvases.halves[index])?);
                    }
                }
            }
            let mut prints = Vec::with_capacity(shot.cards.len());
            self.plates.turn();
            for card in shot.cards.iter().filter(|card| card.is_seen()) {
                match &card.print {
                    Print::Plate(plate) => prints.push((card, self.plates.texture(gpu, plate)?, None)),
                    Print::Picture(recipe) => {
                        let whole = [0.0, 0.0, 1.0, 1.0];
                        let picture = hand.picture(recipe, Bend::default(), whole, &mut self.canvases)?;
                        prints.extend(picture.map(|picture| (card, picture, Some([recipe.grain, recipe.vignette]))));
                    }
                }
            }
            let pictures = batch.go();
            let or_blank = |texture: &Option<Texture>| texture.clone().unwrap_or_else(|| blank.clone());
            let [a, b, smooth_a, smooth_b] = [&drawn[0], &drawn[1], &smooth[0], &smooth[1]].map(or_blank);
            let textures = [&a, &b, held, &smooth_a, &smooth_b];
            let (width, height) = (size.width as usize, size.height as usize);
            let paper = Paper::new(gpu, width * height * 4)?;
            let mut laying = Batch::new(gpu)?;
            laying.write_to(&paper);
            laying.run(&kernels.join, &textures, &join, (width, height));
            let mut bare = None;
            if passage.is_some() && !prints.is_empty() {
                laying.go().wait()?;
                bare = Some(paper.copied());
                laying = Batch::new(gpu)?;
                laying.write_to(&paper);
            }
            for (card, print, raw) in &prints {
                cards::lay(&laying, &kernels.card, print, *raw, card, size);
            }
            let (bgra, joined) = paper.filled(laying.go())?;
            let pictures = pictures.wait()?;
            // `Tiles` makes its own, and those of a still are too large to lie around.
            if detail <= 1.0 {
                self.canvases.free.extend(drawn.into_iter().flatten());
                self.canvases.free.extend(prints.into_iter().filter(|(.., raw)| raw.is_some()).map(|(_, print, _)| print));
            }
            Ok(Composed { width, height, bgra, bare, pictures, join: joined })
        })
    }

    /// The pictures a shot needs, each by what makes it cheap or dear, and how much of the window is drawn of it.
    pub fn work(shot: &Shot, aspect: f32) -> Vec<(u64, f32)> {
        let mut work = Vec::new();
        let cards = shot.cards.iter().filter(|card| card.is_seen()).filter_map(|card| match &card.print {
            Print::Picture(recipe) => Some(Face::Picture(recipe.clone())),
            Print::Plate(_) => None,
        });
        for face in faces(shot).0.into_iter().chain(cards) {
            let mut add = |recipe: &Recipe, part: [f32; 4]| {
                let around: f32 = recipe.layers.iter().filter(|layer| layer.is_on).map(reach).sum();
                let across = (part[2] + around / aspect).min(1.0) - (part[0] - around / aspect).max(0.0);
                let down = (part[3] + around).min(1.0) - (part[1] - around).max(0.0);
                let mut hasher = DefaultHasher::new();
                recipe.shape().hash(&mut hasher);
                recipe.layers.iter().filter(|layer| layer.is_on).for_each(|layer| layer.kind.hash(&mut hasher));
                work.push((hasher.finish(), across.max(0.0) * down.max(0.0)));
            };
            let (under, strips) = laid(&face);
            if let Face::Picture(recipe) = under {
                add(recipe, [0.0, 0.0, 1.0, 1.0]);
            }
            for strip in strips {
                add(&strip.recipe, seen(strip));
            }
        }
        work
    }
}

/// How many different photos they show.
fn photos_in(faces: &[Face]) -> usize {
    let recipes = faces.iter().flat_map(|face| {
        let (under, strips) = laid(face);
        let under = if let Face::Picture(recipe) = under { Some(recipe) } else { None };
        under.into_iter().chain(strips.iter().map(|strip| &strip.recipe))
    });
    let photos: HashSet<_> = recipes.filter_map(|recipe| recipe.photo()).map(|photo| (&photo.source, photo.frame)).collect();
    photos.len()
}

/// What all pictures of a frame are drawn with.
struct Hand<'a> {
    renderer: &'a WallpaperRenderer,
    photos: &'a dyn PhotoSource,
    batch: &'a Batch,
    share: f32,
    size: PixelSize,
    detail: f32,
    saves: bool,
    cancel: &'a Cancel,
}

impl Hand<'_> {
    fn face(&self, face: &Face, bend: Bend, side: &mut Side, canvases: &mut Canvases) -> Result<Option<Texture>, RenderError> {
        let (under, strips) = laid(face);
        let whole = [0.0, 0.0, 1.0, 1.0];
        if strips.is_empty() {
            side.kind = kind(under);
            let Face::Picture(recipe) = under else { return Ok(None) };
            (side.grain, side.vignette) = (recipe.grain, recipe.vignette);
            let picture = self.picture(recipe, bend, whole, canvases)?;
            if picture.is_none() {
                side.kind = BLACK;
            }
            return Ok(picture);
        }
        (side.kind, side.under) = (STRIPS, kind(under));
        let gpu = self.renderer.gpu()?;
        let kernels = gpu.film()?;
        let laid = canvases.take(gpu)?;
        let size = [laid.width() as f32, laid.height() as f32];
        self.batch.run(&kernels.wipe, &[&laid], &Stamp::default(), (laid.width(), laid.height()));
        let mut stamp = |recipe: &Recipe, bend: Bend, edge: [f32; 4], part: [f32; 4], shift: f32| {
            let Some(picture) = self.picture(recipe, bend, part, canvases)? else { return Ok(false) };
            let (left, top) = ((edge[0].floor()).clamp(0.0, size[0]), edge[2].floor().clamp(0.0, size[1]));
            let (right, bottom) = ((edge[1] + 1.0).ceil().clamp(0.0, size[0]), edge[3].ceil().clamp(0.0, size[1]));
            let (grain, vignette) = (recipe.grain, recipe.vignette);
            let stamp = Stamp { size, offset: [left, top], edge, shift, grain, vignette, pad: 0.0 };
            let room = ((right - left).max(0.0) as usize, (bottom - top).max(0.0) as usize);
            if room.0 > 0 && room.1 > 0 {
                self.batch.run(&kernels.stamp, &[&picture, &laid], &stamp, room);
            }
            canvases.free.push(picture);
            Ok::<_, RenderError>(true)
        };
        if let Face::Picture(recipe) = under
            && !stamp(recipe, bend, [0.0, size[0], 0.0, size[1]], whole, 0.0)?
        {
            side.under = BLACK;
        }
        for strip in strips {
            let (top, bottom) = heights(strip);
            let edge = [strip.left * size[0], strip.right * size[0], top * size[1], bottom * size[1]];
            stamp(&strip.recipe, Bend::default(), edge, seen(strip), strip.shift)?;
        }
        Ok(Some(laid))
    }

    /// None when its photo is gone or broken: it stays away, and the others are still there.
    fn picture(&self, recipe: &Recipe, bend: Bend, part: [f32; 4], canvases: &mut Canvases) -> Result<Option<Texture>, RenderError> {
        self.cancel.check()?;
        without_photo(self.painted(recipe, bend, part, canvases))
    }

    fn painted(&self, recipe: &Recipe, bend: Bend, part: [f32; 4], canvases: &mut Canvases) -> Result<Texture, RenderError> {
        let gpu = self.renderer.gpu()?;
        let can_bend = match recipe.shape().and_then(ShapeKind::own) {
            Some(own) => gpu.own.has(own, Movement::Bending),
            None => gpu.can_bend(),
        };
        let bends = bend.strength > 0.0 && can_bend;
        let [x, y] = shares(bend.at, self.size);
        let sitting = Sitting {
            gpu,
            movement: if bends { Movement::Bending } else { Movement::Moving },
            comes: true,
            share: if moves(recipe) { self.share.rem_euclid(1.0) } else { 0.0 },
            hand: if bends { [x, y, bend.strength, 0.0] } else { [0.0; 4] },
            width: canvases.size.0,
            height: canvases.size.1,
            size: self.size,
            photos: self.photos,
            saves: self.saves,
            cancel: self.cancel,
        };
        let words = self.renderer.words(&sitting, recipe, true)?;
        if self.detail > 1.0 {
            return self.renderer.layered(&sitting, &mut Tiles(&sitting), recipe, &recipe.layers, words);
        }
        self.renderer.layered(&sitting, &mut Quick { gpu, batch: self.batch, canvases, part }, recipe, &recipe.layers, words)
    }
}

fn without_photo<T>(made: Result<T, RenderError>) -> Result<Option<T>, RenderError> {
    match made {
        Err(RenderError::PhotoMissing | RenderError::PhotoUnreadable | RenderError::ShapeMissing(_) | RenderError::ShapeRests(_)) => {
            Ok(None)
        }
        made => made.map(Some),
    }
}

/// The picture a few rows high, halved and halved again so every pixel counts.
fn smoothed(gpu: &Gpu, batch: &Batch, picture: &Texture, halves: &mut Vec<Texture>) -> Result<Texture, RenderError> {
    let kernels = gpu.film()?;
    let (mut from, mut step) = (picture.clone(), 0);
    while from.height() > SMOOTH {
        let height = if from.height() > SMOOTH * 2 { from.height().div_ceil(2) } else { SMOOTH };
        let size = ((from.width() * height).div_ceil(from.height()), height);
        if halves.get(step).is_none_or(|half| (half.width(), half.height()) != size) {
            halves.truncate(step);
            halves.push(gpu.texture(size.0, size.1, MTLPixelFormat::RGBA16Float, false)?);
        }
        let to = halves[step].clone();
        let edge = [0.0, size.0 as f32, 0.0, size.1 as f32];
        batch.run(&kernels.wipe, &[&to], &Stamp::default(), size);
        batch.run(&kernels.stamp, &[&from, &to], &Stamp { size: [edge[1], edge[3]], edge, ..Stamp::default() }, size);
        (from, step) = (to, step + 1);
    }
    Ok(from)
}

/// How much of a picture is specks, 0..1.
fn grain(recipe: &Recipe) -> f32 {
    let of = |layer: &Layer| {
        let ([amount, ..], _) = slots(layer.kind.params(), &layer.values);
        let whole = match layer.kind {
            EffectKind::Spray => 0.12,
            EffectKind::Frost => 0.4,
            _ => return 0.0,
        };
        (amount * layer.values.get("comes").unwrap_or(&1.0) / whole).min(1.0)
    };
    recipe.layers.iter().filter(|layer| layer.is_on).map(of).fold(0.0, f32::max)
}

/// The faces that are really seen, and the way between them if there are two.
fn faces(shot: &Shot) -> (Vec<Face>, Option<&Passage>) {
    match &shot.passage {
        Some(passage) if passage.done >= 1.0 => (vec![seen_of(&passage.to)], None),
        Some(passage) if passage.done > 0.0 => (vec![seen_of(&shot.face), seen_of(&passage.to)], Some(passage)),
        _ => (vec![seen_of(&shot.face)], None),
    }
}

/// The face without what nobody sees. A strip that covers everything is a picture.
fn seen_of(face: &Face) -> Face {
    let Face::Strips(under, strips) = face else { return face.clone() };
    let (mut under, mut laid) = match seen_of(under) {
        Face::Strips(under, strips) => (under, strips),
        under => (Box::new(under), Vec::new()),
    };
    for strip in strips.iter().filter(|strip| strip.comes > 0.0 && strip.right > strip.left && strip.right > 0.0 && strip.left < 1.0) {
        if strip.comes >= 1.0 && strip.left <= 0.0 && strip.right >= 1.0 && strip.shift == 0.0 {
            (*under, laid) = (Face::Picture(strip.recipe.clone()), Vec::new());
        } else {
            laid.push(strip.clone());
        }
    }
    if laid.is_empty() { *under } else { Face::Strips(under, laid) }
}

/// What lies under the strips of a face, and the strips.
fn laid(face: &Face) -> (&Face, &[Strip]) {
    match face {
        Face::Strips(under, strips) => (under, strips),
        face => (face, &[]),
    }
}

fn kind(face: &Face) -> i32 {
    match face {
        Face::Black => BLACK,
        Face::Clear => CLEAR,
        Face::Picture(_) => PICTURE,
        Face::Strips(..) => STRIPS,
        Face::Held => HELD,
        Face::Grey => GREY,
    }
}

/// From where to where it is there, from the top, in shares.
fn heights(strip: &Strip) -> (f32, f32) {
    let comes = strip.comes.clamp(0.0, 1.0);
    if strip.from_above { (0.0, comes) } else { (1.0 - comes, 1.0) }
}

/// The part of its picture that shows in a strip: left, top, right and bottom in shares. Past an edge the picture is mirrored.
fn seen(strip: &Strip) -> [f32; 4] {
    let (top, bottom) = heights(strip);
    let (from, to) = (strip.left.max(0.0) - strip.shift, strip.right.min(1.0) - strip.shift);
    let mut part = (from.clamp(0.0, 1.0), to.clamp(0.0, 1.0));
    if from < 0.0 {
        part = (0.0, part.1.max((-from).min(1.0)));
    }
    if to > 1.0 {
        part = (part.0.min((2.0 - to).max(0.0)), 1.0);
    }
    [part.0, top, part.1, bottom]
}

/// Shares of the window in the shader's units: the middle is 0, half its height is 1, and y goes up.
fn shares(at: [f32; 2], size: PixelSize) -> [f32; 2] {
    [(at[0] * 2.0 - 1.0) * size.aspect() as f32, 1.0 - at[1] * 2.0]
}

fn ground() -> [f32; 4] {
    let [r, g, b] = GROUND.map(|part| (f32::from(part) / 255.0).powf(2.2));
    [r, g, b, 1.0]
}

#[cfg(test)]
mod tests;
