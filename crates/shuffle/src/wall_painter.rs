use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    future::Future,
    pin::Pin,
    rc::Rc,
    sync::Arc,
};

use freshcoat_kit::{PixelSize, RGB, Recipe};
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Drawn, PicturePool, Priority, RenderError};
use freshcoat_ui::{FADE, Follow};
use gpui::{App, Context, EventEmitter, RenderImage, SharedString, Task, WeakEntity, Window};
use image::{Frame, RgbaImage};

use crate::{TileID, WallTile};

pub type Picture = Arc<RenderImage>;
pub type Drawing = Pin<Box<dyn Future<Output = Result<Picture, RenderError>>>>;
pub type Draw = Rc<dyn Fn(Recipe, PixelSize, Priority, &App) -> Drawing>;

struct Sheet {
    height: u32,
    image: Picture,
    shown: Follow,
}

/// What is drawn of one tile so far, coarse to fine. The finer drawing fades in over the coarser one.
#[derive(Default)]
pub struct TilePicture {
    drawings: Vec<Sheet>,
    /// Of another crop. The new one fades in over it, then it goes.
    old: Vec<Picture>,
    problem: Option<SharedString>,
    recipe: Option<Recipe>,
    /// `Recipe::stamp` of it then.
    stamp: u64,
    light: Option<f32>,
}

impl TilePicture {
    pub fn add(&mut self, image: Picture, recipe: &Recipe, height: u32) {
        if self.recipe.as_ref() == Some(recipe) && self.stamp == recipe.stamp() {
            self.drawings.retain(|there| there.height != height);
        } else {
            self.old = self.drawings.drain(..).next_back().map(|top| top.image).into_iter().collect();
            (self.recipe, self.stamp) = (Some(recipe.clone()), recipe.stamp());
        }
        self.problem = None;
        self.light = light_below(&image);
        let mut shown = Follow::new(0.0, FADE);
        shown.to(1.0);
        let at = self.drawings.partition_point(|there| there.height < height);
        self.drawings.insert(at, Sheet { height, image, shown });
    }

    pub fn fail(&mut self, text: impl Into<SharedString>) {
        if self.drawings.is_empty() {
            self.problem = Some(text.into());
        }
    }

    pub fn has(&self, recipe: &Recipe, height: u32) -> bool {
        self.recipe.as_ref() == Some(recipe) && self.stamp == recipe.stamp() && self.drawings.iter().any(|there| there.height >= height)
    }

    pub fn heights(&self) -> Vec<u32> {
        self.drawings.iter().map(|there| there.height).collect()
    }

    /// How light its lower part is, 0 to 1, once anything of it is drawn.
    pub fn light(&self) -> Option<f32> {
        self.light
    }

    pub fn problem(&self) -> Option<&SharedString> {
        self.problem.as_ref()
    }

    /// The images and how much of each is seen, the lowest first, for a place that needs `height` pixels. A drawing much larger
    /// than that would flicker, so it fades away again and is let go.
    pub fn shown(&mut self, height: u32, window: &Window) -> Vec<(Picture, f32)> {
        let fine = self.drawings.iter().find(|there| there.height >= height).map_or(u32::MAX, |there| there.height);
        for there in &mut self.drawings {
            there.shown.to(f32::from(there.height <= fine));
        }
        let seen: Vec<_> = self.drawings.iter_mut().map(|there| (there.image.clone(), there.shown.now(window))).collect();
        self.drawings.retain(|there| there.height <= fine || there.shown.is_moving());
        let covered = seen.iter().rposition(|(_, shown)| *shown >= 1.0);
        if covered.is_some() {
            self.old.clear();
        }
        let old = self.old.iter().map(|image| (image.clone(), 1.0));
        old.chain(seen.into_iter().skip(covered.unwrap_or(0)).filter(|(_, shown)| *shown > 0.0)).collect()
    }
}

/// The light of the lower third, where a name is written over a picture. The lighter half of it counts: letters have to stand
/// out from that.
fn light_below(image: &Picture) -> Option<f32> {
    const POINTS: (usize, usize) = (48, 16);
    let (width, height) = (image.size(0).width.0 as usize, image.size(0).height.0 as usize);
    let pixels = image.as_bytes(0)?;
    let light = |row: usize, column: usize| {
        let (x, y) = ((2 * column + 1) * width / (2 * POINTS.0), height - 1 - row * height / (3 * POINTS.1));
        let at = 4 * (y * width + x);
        let [b, g, r] = [0, 1, 2].map(|part| pixels.get(at + part).map_or(0.0, |part| f32::from(*part) / 255.0));
        RGB::new(r, g, b).lightness()
    };
    let mut all: Vec<f32> = (0..POINTS.1).flat_map(|row| (0..POINTS.0).map(move |column| light(row, column))).collect();
    all.sort_by(|a, b| b.total_cmp(a));
    all.truncate(all.len() / 2);
    Some(all.iter().sum::<f32>() / all.len() as f32)
}

pub type Tile = Rc<RefCell<TilePicture>>;

/// Draws a wall: all twelve small, then all twelve sharp. A cancelled wall never gets another picture.
pub struct WallPainter {
    draw: Draw,
    pictures: HashMap<TileID, Tile>,
}

/// A photo's file isn't on this Mac.
pub struct PhotoMissing;

impl EventEmitter<PhotoMissing> for WallPainter {}

/// Copies the pixels: not on the main thread.
fn make(drawn: &Drawn) -> Option<Picture> {
    let pixels = RgbaImage::from_raw(drawn.width as u32, drawn.height as u32, drawn.bgra.to_vec())?;
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

impl WallPainter {
    /// Drawings that may run at once: as many as the pool lets through.
    const HANDS: usize = 3;
    pub const ROUGH: u32 = 320;

    pub fn new(draw: Draw) -> Self {
        Self { draw, pictures: HashMap::new() }
    }

    pub fn of(model: &WallpaperModel) -> Self {
        let pool: Arc<PicturePool> = model.pool.clone();
        Self::new(Rc::new(move |recipe, size, priority, cx| {
            let pending = pool.thumbnail(&recipe, size, false, priority);
            Box::pin(cx.background_executor().spawn(async move { make(&pending.get().await?).ok_or(RenderError::TooLarge) }))
        }))
    }

    pub fn picture(&mut self, tile: &WallTile) -> Tile {
        self.pictures.entry(tile.id).or_default().clone()
    }

    /// Lets go of every image nobody shows. The next `paint` brings them back.
    pub fn tidy(&mut self) {
        self.pictures.retain(|_, picture| Rc::strong_count(picture) > 1);
    }

    /// Goes on until the task is dropped.
    pub fn paint(&mut self, tiles: &[WallTile], aspect: f64, sharp: u32, cx: &mut Context<Self>) -> Task<()> {
        self.pictures.retain(|id, _| tiles.iter().any(|tile| tile.id == *id));
        let tiles = tiles.to_vec();
        cx.spawn(async move |this, cx| {
            for height in [Self::ROUGH, sharp] {
                let rest = Rc::new(RefCell::new(VecDeque::from(tiles.clone())));
                let hands: Vec<_> = (0..Self::HANDS)
                    .map(|_| {
                        let (rest, this) = (rest.clone(), this.clone());
                        cx.spawn(async move |cx| {
                            loop {
                                let Some(tile) = rest.borrow_mut().pop_front() else { return };
                                Self::draw(&this, &tile, aspect, height, Priority::Visible, cx).await;
                            }
                        })
                    })
                    .collect();
                for hand in hands {
                    hand.await;
                }
            }
        })
    }

    /// One tile that needs a finer drawing than the wall, before everything else.
    pub fn paint_one(&mut self, tile: &WallTile, aspect: f64, height: u32, cx: &mut Context<Self>) -> Task<()> {
        let tile = tile.clone();
        cx.spawn(async move |this, cx| Self::draw(&this, &tile, aspect, height, Priority::Now, cx).await)
    }

    async fn draw(this: &WeakEntity<Self>, tile: &WallTile, aspect: f64, height: u32, priority: Priority, cx: &mut gpui::AsyncApp) {
        let begun = this.update(cx, |this, cx| {
            let picture = this.picture(tile);
            if picture.borrow().has(&tile.recipe, height) {
                return None;
            }
            let size = PixelSize::new((aspect * f64::from(height)) as u32, height);
            Some((picture, (this.draw)(tile.recipe.clone(), size, priority, cx)))
        });
        let Ok(Some((picture, drawing))) = begun else { return };
        let drawn = drawing.await;
        this.update(cx, |_, cx| {
            match drawn {
                Ok(image) => picture.borrow_mut().add(image, &tile.recipe, height),
                Err(RenderError::PhotoMissing) => cx.emit(PhotoMissing),
                Err(RenderError::Cancelled) => return,
                Err(problem) => picture.borrow_mut().fail(problem.to_string()),
            }
            cx.notify();
        })
        .ok();
    }

    /// The smallest shared size that looks sharp at this many pixels.
    pub fn height(pixels: f32) -> u32 {
        [640, 1080, 1600].into_iter().find(|height| *height as f32 >= pixels * 0.88).unwrap_or(pixels.round().min(5120.0) as u32)
    }
}
