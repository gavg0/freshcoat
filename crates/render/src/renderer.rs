use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use freshcoat_kit::{
    Base, CharacterRamp, EffectKind, Fill, InkItem, Inks, Layer, Own, OwnFile, Param, PhotoBase, PixelSize, RGB, Recipe, Rect, Size,
    TextBlock, Values, oklab,
};
use objc2::rc::autoreleasepool;
use objc2_core_graphics::{CGContext, CGImage, CGImageAlphaInfo};
use objc2_metal::MTLPixelFormat;
use unicode_segmentation::UnicodeSegmentation;

use crate::cg::{self, Canvas, Space};
use crate::easel::{Easel, Sitting, Tiles, reach};
use crate::gpu::{Gpu, Movement, Parameters, Texture};
use crate::photo_file::PhotoFile;
use crate::photo_hold::PhotoHold;
use crate::{Bitmap, Cancel, PhotoSource, RenderError, fonts, text_drawing};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Quality {
    /// One pass per pixel: for thumbnails and while a slider moves.
    Draft,
    /// Twice the size, scaled down: for the desktop and a picture at rest.
    Full,
}

/// How much of a layer is there, 0..1, for whoever lets one come or go in the film. Stills don't know it.
const COMES: &str = "comes";

/// Draws recipes. Safe to call from any thread; it blocks until the picture is there or `Cancel` stops it.
pub struct WallpaperRenderer {
    /// Empty until it worked once: a failure is only the answer to that one drawing.
    gpu: OnceLock<Gpu>,
    compiling: Mutex<()>,
    glyphs: Mutex<HashMap<String, Texture>>,
    photos: Arc<PhotoHold>,
    /// The words of the picture that moves: they are the same in every frame, and a display's worth takes long to write.
    words: Arc<PhotoHold>,
}

impl Default for WallpaperRenderer {
    fn default() -> Self {
        Self::new(Duration::from_secs(30))
    }
}

impl WallpaperRenderer {
    /// Bump when the same recipe should draw differently, so cached pictures are redrawn.
    pub const VERSION: i64 = 1;

    /// `photo_rest`: how long photos stay in graphics memory after the last drawing with one.
    pub fn new(photo_rest: Duration) -> Self {
        text_drawing::set_up();
        // The film can have the words of several pictures at once, and five small photos next to two large ones.
        let [photos, words] = [8, 12].map(|most| Arc::new(PhotoHold::new(photo_rest, most)));
        Self { gpu: OnceLock::new(), compiling: Mutex::default(), glyphs: Mutex::default(), photos, words }
    }

    pub fn shared() -> Arc<Self> {
        static SHARED: LazyLock<Arc<WallpaperRenderer>> = LazyLock::new(Arc::default);
        SHARED.clone()
    }

    /// Compiles the shaders ahead of the first picture. Half a second when macOS hasn't kept them.
    pub fn warm_up(&self) {
        let _ = self.gpu();
    }

    /// Compiles what the film needs, two kernels at a time: when macOS hasn't kept them they take a second one after the other.
    /// The one that bends is only on its way afterwards. Until it is there nothing bends.
    pub fn prepare_film(self: &Arc<Self>) -> Result<(), RenderError> {
        let gpu = self.gpu()?;
        std::thread::scope(|scope| {
            let film = scope.spawn(|| gpu.film().map(|_| ()));
            gpu.moving()?;
            gpu.coming()?;
            film.join().unwrap_or_else(|_| Err(RenderError::failed("The film's shaders couldn't be compiled.")))
        })?;
        let own = self.clone();
        let _ = std::thread::Builder::new().name("shaders".into()).spawn(move || own.gpu().is_ok_and(|gpu| gpu.bending().is_ok()));
        Ok(())
    }

    /// Compiles everything a file needs, so that no window waits for it.
    pub fn prepare_file(&self, file: &OwnFile) -> Result<(), RenderError> {
        let gpu = self.gpu()?;
        [Movement::Still, Movement::Moving, Movement::Bending]
            .into_iter()
            .try_for_each(|movement| gpu.own.of(gpu, file, movement).map(|_| ()))
    }

    pub fn prepare_own(&self, recipe: &Recipe) -> Result<(), RenderError> {
        recipe.own().filter_map(Own::file).try_for_each(|file| self.prepare_file(&file))
    }

    pub(crate) fn gpu(&self) -> Result<&Gpu, RenderError> {
        made_once(&self.gpu, &self.compiling, || autoreleasepool(|_| Gpu::new()))
    }

    /// The picture at exactly `size`. sRGB, but a photo with nothing on top keeps its own colours.
    pub fn image(
        &self,
        recipe: &Recipe,
        size: PixelSize,
        quality: Quality,
        photos: &dyn PhotoSource,
        cancel: &Cancel,
    ) -> Result<Bitmap, RenderError> {
        self.image_at(0.0, recipe, size, quality, photos, cancel)
    }

    /// The same at a share of its movement, 0..1. 0 is the still. Photos don't move.
    pub fn image_at(
        &self,
        share: f32,
        recipe: &Recipe,
        size: PixelSize,
        quality: Quality,
        photos: &dyn PhotoSource,
        cancel: &Cancel,
    ) -> Result<Bitmap, RenderError> {
        cancel.check()?;
        autoreleasepool(|_| match &recipe.base {
            Base::Photo(photo) if recipe.is_plain_photo() => plain_photo(photo, size, photos),
            _ => self.draw(share, recipe, size, quality, photos, cancel),
        })
    }

    fn draw(
        &self,
        share: f32,
        recipe: &Recipe,
        size: PixelSize,
        quality: Quality,
        photos: &dyn PhotoSource,
        cancel: &Cancel,
    ) -> Result<Bitmap, RenderError> {
        let gpu = self.gpu()?;
        let scale = if quality == Quality::Full { 2 } else { 1 };
        let (out_width, out_height) = (size.width as usize, size.height as usize);
        let (width, height) = (out_width.saturating_mul(scale), out_height.saturating_mul(scale));
        if width.max(height) > 16384 {
            return Err(RenderError::TooLarge);
        }

        let movement = if share > 0.0 { Movement::Moving } else { Movement::Still };
        let (hand, comes, saves) = ([0.0; 4], false, false);
        let sitting = Sitting { gpu, movement, comes, share, hand, width, height, size, photos, saves, cancel };
        let words = if share > 0.0 { self.words(&sitting, recipe, false)? } else { Vec::new() };
        let front = self.layered(&sitting, &mut Tiles(&sitting), recipe, &recipe.layers, words)?;
        let last = gpu.texture(out_width, out_height, MTLPixelFormat::BGRA8Unorm, true)?;
        let mut p = Parameters { size: [out_width as f32, out_height as f32], ..Default::default() };
        p.a = [recipe.grain, recipe.vignette, 0.0, 0.0];
        gpu.run_whole(&gpu.finish, &[&front, &last], p, out_width, out_height, cancel)?;
        Bitmap::filled(out_width, out_height, Space::srgb()?, |pixels, _| {
            last.read(pixels.as_chunks_mut::<4>().0);
            Ok(())
        })
    }

    /// What the text layers write, bottom to top. They choose their ink by what is behind them in the still and keep it.
    /// Those of other pictures go unless `keeps_others`.
    pub(crate) fn words(&self, sitting: &Sitting, recipe: &Recipe, keeps_others: bool) -> Result<Vec<Texture>, RenderError> {
        let Sitting { gpu, width, height, size, cancel, .. } = *sitting;
        let texts = recipe.layers.iter().enumerate().filter(|(_, layer)| layer.is_on);
        let texts: Vec<_> = texts.filter_map(|(index, layer)| Some((index, written(layer)?))).collect();
        // The last picture of a shape that went away has them already.
        if texts.is_empty() || (recipe.missing().is_some() && sitting.photos.last(recipe).is_some()) {
            return Ok(Vec::new());
        }
        let mut hasher = DefaultHasher::new();
        (recipe, width, height).hash(&mut hasher);
        recipe.own().for_each(|own| own.stamp().hash(&mut hasher));
        let key = format!("{:x}#", hasher.finish());
        self.words.retain(|held| keeps_others || held.starts_with(&key));
        // For a still of the film, which writes them once. A loop needs all of its own in every frame.
        let is_large = keeps_others && width > size.width as usize;
        let made = texts.into_iter().map(|(index, block)| {
            self.words.get(format!("{key}{index}"), is_large, || {
                let auto = if picks_ink(block) {
                    let still = Sitting { movement: Movement::Still, comes: false, share: 0.0, hand: [0.0; 4], ..*sitting };
                    let still = self.layered(&still, &mut Tiles(&still), recipe, &recipe.layers[..index], Vec::new())?;
                    quiet_ink(gpu, &still, text_drawing::block_frame(block, size.size()), cancel)?
                } else {
                    RGB::LIGHT
                };
                ink_texture(gpu, &block.items(auto, recipe.accent_ink()), width, height)
            })
        });
        let made = made.collect();
        PhotoHold::release_later(&self.words);
        made
    }

    /// The base and `layers` on top of it. `words` are the text layers' when they are written already.
    pub(crate) fn layered(
        &self,
        sitting: &Sitting,
        easel: &mut impl Easel,
        recipe: &Recipe,
        layers: &[Layer],
        words: Vec<Texture>,
    ) -> Result<Texture, RenderError> {
        if recipe.missing().is_none() {
            match self.laid(sitting, easel, recipe, layers, words.clone()) {
                // One of them was put aside just now, or its file went away.
                Err(RenderError::ShapeRests(_) | RenderError::ShapeMissing(_)) if recipe.missing().is_some() => {}
                laid => return laid,
            }
        }
        self.without_file(sitting, easel, recipe, layers, words)
    }

    fn laid(
        &self,
        sitting: &Sitting,
        easel: &mut impl Easel,
        recipe: &Recipe,
        layers: &[Layer],
        words: Vec<Texture>,
    ) -> Result<Texture, RenderError> {
        let Sitting { gpu, width, height, size, photos, cancel, .. } = *sitting;
        let mut words = words.into_iter();
        let mut p = Parameters { seed: recipe.seed, size: [width as f32, height as f32], ..Default::default() };
        for (slot, ink) in p.pal.iter_mut().zip(Inks::new(recipe).linear) {
            *slot = ink;
        }

        let mut front = easel.canvas()?;
        // A display's worth takes 250 MB, so only a picture with layers gets a second one.
        let mut back: Option<Texture> = None;

        // How far the layers still to come look around a place.
        let mut left: f32 = layers.iter().filter(|layer| layer.is_on).map(reach).sum();
        match &recipe.base {
            Base::Shape(kind, values) => {
                p.kind = kind.kernel();
                (p.a, p.b) = slots(kind.params(), values);
                p.phase = sitting.share * std::f32::consts::TAU;
                p.pal[9] = sitting.hand;
                easel.run(&gpu.shape(*kind, sitting.movement)?, &[&front], p, left)?;
            }
            Base::Photo(photo) => {
                let picture = self.photo_texture(gpu, photo, photos, if sitting.saves { 0 } else { width.max(height) })?;
                p.kind = 99;
                let crop = photo.crop(picture.width() as f32 / picture.height() as f32, size.aspect() as f32);
                p.a = [photo.zoom.max(1.0), crop.mid_x() as f32 - 0.5, crop.mid_y() as f32 - 0.5, 0.0];
                p.phase = if recipe.light.is_none() { 0.0 } else { 1.12 };
                easel.run(&gpu.base().clone().into(), &[&front, &picture], p, left)?;
            }
        }
        p.phase = 0.0;

        for layer in layers.iter().filter(|layer| layer.is_on) {
            p.kind = layer.kind.kernel();
            (p.a, p.b) = slots(layer.kind.params(), &layer.values);
            p.b[3] = layer.values.get(COMES).copied().unwrap_or(1.0);
            let mut extra = None;
            match layer.kind {
                EffectKind::Ascii => {
                    let characters = ramp(layer.characters.as_deref());
                    p.a[3] = characters.graphemes(true).count() as f32;
                    extra = Some(self.glyph_texture(gpu, &characters)?);
                }
                EffectKind::Text => {
                    let Some(block) = written(layer) else { continue };
                    p.a = [1.0, 0.0, 0.0, if block.fill == Fill::Invert { 3.0 } else { 0.0 }];
                    extra = Some(match words.next() {
                        Some(held) => held,
                        None => {
                            let auto = if picks_ink(block) {
                                quiet_ink(gpu, &front, text_drawing::block_frame(block, size.size()), cancel)?
                            } else {
                                RGB::LIGHT
                            };
                            ink_texture(gpu, &block.items(auto, recipe.accent_ink()), width, height)?
                        }
                    });
                }
                _ => {}
            }
            let target = match back.take() {
                Some(texture) => texture,
                None => easel.canvas()?,
            };
            let mut textures = vec![&front, &target];
            textures.extend(&extra);
            left -= reach(layer);
            easel.run(&gpu.layer(layer.kind, sitting.comes)?, &textures, p, left)?;
            back = Some(std::mem::replace(&mut front, target));
        }
        if let Some(back) = back {
            easel.done(back);
        }
        Ok(front)
    }

    fn glyph_texture(&self, gpu: &Gpu, characters: &str) -> Result<Texture, RenderError> {
        const WIDTH: usize = 63;
        const HEIGHT: usize = 112;
        const EDGES: &str = "-/|\\";
        if let Some(known) = lock(&self.glyphs).get(characters) {
            return Ok(known.clone());
        }
        let all = format!("{characters}{EDGES}");
        let cells: Vec<&str> = all.graphemes(true).collect();
        let width = WIDTH * cells.len();
        let texture = painted(gpu, width, HEIGHT, |canvas| {
            let context = Some(canvas.get());
            CGContext::set_rgb_fill_color(context, 1.0, 1.0, 1.0, 1.0);
            for (index, character) in cells.iter().enumerate() {
                let wide = character.chars().next().is_some_and(|c| c as u32 > 0x2fff);
                let font = if wide { fonts::named("HiraginoSans-W6", 62.0) } else { fonts::named("Menlo-Bold", 98.0) };
                let line = text_drawing::line(character, &font, None);
                let (mut ascent, mut descent) = (0.0, 0.0);
                // SAFETY: both are written before they are read; null isn't asked for.
                let advance = unsafe { line.typographic_bounds(&mut ascent, &mut descent, std::ptr::null_mut()) };
                let left = (index * WIDTH) as f64;
                CGContext::save_g_state(context);
                CGContext::clip_to_rect(context, cg::rect(left, 0.0, WIDTH as f64, HEIGHT as f64));
                let y = (HEIGHT as f64 - ascent - descent) / 2.0 + descent;
                CGContext::set_text_position(context, left + (WIDTH as f64 - advance) / 2.0, y);
                // SAFETY: both live.
                unsafe { line.draw(canvas.get()) };
                CGContext::restore_g_state(context);
            }
        })?;
        let mut glyphs = lock(&self.glyphs);
        if glyphs.len() > 24 {
            glyphs.clear();
        }
        glyphs.insert(characters.to_owned(), texture.clone());
        Ok(texture)
    }

    pub(crate) fn photo_texture(
        &self,
        gpu: &Gpu,
        photo: &PhotoBase,
        source: &dyn PhotoSource,
        longest: usize,
    ) -> Result<Texture, RenderError> {
        let file = source.file(&photo.source).ok_or(RenderError::PhotoMissing)?;
        // Two sizes: thumbnails share the small one.
        let limit = if longest <= 1400 { SMALL } else { LARGE };
        let key = format!("{}#{}#{limit}", file.display(), photo.frame);
        let texture = self.photos.get(key, limit == LARGE, || load_photo(gpu, &file, photo.frame, limit))?;
        PhotoHold::release_later(&self.photos);
        Ok(texture)
    }

    /// Lets go of the photos kept for drawing them again.
    pub fn release_photos(&self) {
        self.photos.retain(|_| false);
    }

    pub fn photos_held(&self) -> usize {
        self.photos.len()
    }
}

const SMALL: usize = 1600;
const LARGE: usize = 6016;

/// Keeps only a success. Others wait for the one who is at it instead of doing the same.
fn made_once<'a, T, E>(cell: &'a OnceLock<T>, busy: &Mutex<()>, make: impl FnOnce() -> Result<T, E>) -> Result<&'a T, E> {
    if let Some(there) = cell.get() {
        return Ok(there);
    }
    let _busy = lock(busy);
    match cell.get() {
        Some(there) => Ok(there),
        None => make().map(|made| cell.get_or_init(|| made)),
    }
}

pub fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn slots(params: &[Param], values: &Values) -> ([f32; 4], [f32; 4]) {
    let (mut a, mut b) = ([0.0; 4], [0.0; 4]);
    for param in params {
        let value = values.get(param.id).copied().unwrap_or(param.standard).max(*param.range.start()).min(*param.range.end());
        if param.slot < 4 { a[param.slot] = value } else { b[param.slot - 4] = value }
    }
    (a, b)
}

fn ramp(characters: Option<&str>) -> String {
    let is_break = |c: char| matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}');
    let own: String = characters.unwrap_or_default().chars().filter(|c| !is_break(*c)).collect();
    let cells: Vec<&str> = own.graphemes(true).collect();
    match cells.as_slice() {
        [] | [_] => CharacterRamp::PLAIN.characters.to_owned(),
        [" ", ..] => cells.iter().take(64).copied().collect(),
        _ => std::iter::once(" ").chain(cells.iter().take(63).copied()).collect(),
    }
}

/// A texture painted by CoreGraphics on nothing.
fn painted(gpu: &Gpu, width: usize, height: usize, paint: impl FnOnce(&Canvas)) -> Result<Texture, RenderError> {
    let mut pixels = vec![0_u8; width * height * 4];
    paint(&cg::context(&mut pixels, width, height, 4, Space::srgb()?.get(), CGImageAlphaInfo::PremultipliedLast.0)?);
    gpu.upload(&pixels, width, height)
}

/// The text of a layer that has something to show.
fn written(layer: &Layer) -> Option<&TextBlock> {
    let block = layer.text.as_ref().filter(|_| layer.kind == EffectKind::Text)?;
    (!block.words.is_empty() || block.fill == Fill::Window || block.paper.is_some()).then_some(block)
}

/// Whether its colour goes by what is behind it.
fn picks_ink(block: &TextBlock) -> bool {
    match block.fill {
        Fill::Window => block.paper.is_none(),
        Fill::Color => block.color.is_none(),
        Fill::Invert => false,
    }
}

fn ink_texture(gpu: &Gpu, items: &[InkItem], width: usize, height: usize) -> Result<Texture, RenderError> {
    painted(gpu, width, height, |canvas| text_drawing::draw(items, canvas.get(), Size::new(width as f64, height as f64)))
}

fn load_photo(gpu: &Gpu, file: &Path, frame: i64, longest: usize) -> Result<Texture, RenderError> {
    autoreleasepool(|_| {
        let image = PhotoFile::image(file, frame, longest)?;
        let (width, height) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
        painted(gpu, width, height, |canvas| canvas.draw(&image, cg::rect(0.0, 0.0, width as f64, height as f64)))
    })
}

/// Light or dark, whichever reads better on what is behind the words. `behind` is in shares of the display.
fn quiet_ink(gpu: &Gpu, picture: &Texture, behind: Rect, cancel: &Cancel) -> Result<RGB, RenderError> {
    const COLUMNS: usize = 48;
    const ROWS: usize = 30;
    let grid = gpu.texture(COLUMNS, ROWS, MTLPixelFormat::RGBA32Float, true)?;
    gpu.run_whole(&gpu.probe, &[picture, &grid], Parameters::default(), COLUMNS, ROWS, cancel)?;
    let mut cells = vec![[0_f32; 4]; COLUMNS * ROWS];
    grid.read(&mut cells);
    let cut = |start: f64, length: f64, count: usize| {
        let (low, high) = (start.max(0.0), (start + length).min(1.0));
        (high >= low).then(|| ((low * count as f64) as usize, ((high * count as f64) as usize).min(count - 1), high - low))
    };
    let across = cut(behind.x, behind.width, COLUMNS).filter(|(.., width)| *width > 0.0);
    let (Some((x0, x1, _)), Some((y0, y1, _))) = (across, cut(behind.y, behind.height, ROWS)) else { return Ok(RGB::LIGHT) };
    let (mut to_light, mut to_dark) = (0_f32, 0_f32);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let c = cells[y * COLUMNS + x];
            let lightness = oklab([c[0], c[1], c[2]])[0];
            to_light += (RGB::LIGHT.lightness() - lightness).abs();
            to_dark += (RGB::DARK.lightness() - lightness).abs();
        }
    }
    // Off-white is the house look, so dark has to be clearly better.
    Ok(if to_dark > to_light * 2.4 { RGB::DARK } else { RGB::LIGHT })
}

/// A photo with nothing on top keeps its own colours and only gets cropped and scaled.
fn plain_photo(photo: &PhotoBase, size: PixelSize, source: &dyn PhotoSource) -> Result<Bitmap, RenderError> {
    let file = source.file(&photo.source).ok_or(RenderError::PhotoMissing)?;
    let (width, height) = (size.width as usize, size.height as usize);
    let zoomed = (width.max(height) as f32 * photo.zoom.max(1.0) * 1.6) as usize;
    let image = PhotoFile::image(&file, photo.frame, zoomed.clamp(640, 8192))?;
    let (across, down) = (CGImage::width(Some(&image)) as f32, CGImage::height(Some(&image)) as f32);
    let crop = photo.crop(across / down, size.aspect() as f32);
    let full = Size::new(width as f64 / crop.width, height as f64 / crop.height);
    let rect = cg::rect(-crop.x * full.width, -(1.0 - crop.max_y()) * full.height, full.width, full.height);
    Bitmap::drawing(&image, width, height, rect)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use freshcoat_kit::{PhotoBaseSource, PosterLayout, Samples};

    use super::*;
    use crate::{Composer, Face, Shot};

    #[test]
    fn a_failure_is_not_kept() {
        let (cell, busy) = (OnceLock::new(), Mutex::default());
        assert_eq!(made_once(&cell, &busy, || Err::<i32, _>("no")), Err("no"));
        assert_eq!(made_once(&cell, &busy, || Ok::<_, &str>(1)), Ok(&1));
        assert_eq!(made_once(&cell, &busy, || Err("never asked")), Ok(&1));
    }

    #[test]
    fn the_words_of_large_stills_do_not_pile_up() {
        struct NoPhotos;
        impl PhotoSource for NoPhotos {
            fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
                None
            }
        }
        let renderer = Arc::new(WallpaperRenderer::default());
        let mut composer = Composer::new(renderer.clone(), Arc::new(NoPhotos));
        let words = |word| Layer::text(PosterLayout::Centre.block(Some(word), None));
        let mut held = |detail: f32| {
            for word in ["one", "two", "three", "four"] {
                let mut recipe = Samples::pictures()[0].recipe.clone();
                recipe.layers.push(words(word));
                let shot = Shot::of(Face::Picture(Arc::new(recipe)));
                composer.compose(&shot, 0.2, PixelSize::new(320, 200), detail, &Cancel::new()).expect("a frame");
            }
            renderer.words.len()
        };
        assert_eq!((held(1.0), held(2.0)), (4, 4 + 2));
    }
}
