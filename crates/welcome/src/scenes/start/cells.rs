//! The small pictures of the wall: drawn once for their place, and once more for how large they get under the pointer.

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use freshcoat_kit::{PictureSlot, PixelSize, Recipe};
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Drawn, Pending, PicturePool, Priority};
use freshcoat_ui::{Follow, Motion};
use gpui::{App, Context, RenderImage, Task};
use image::{Frame, RgbaImage};

use super::Start;

/// Heights in pixels of what is drawn for a place. gpui takes no averages, so more than twice as many as are seen flicker.
const SMALL: [u32; 4] = [90, 120, 160, 240];
const LARGE: u32 = 480;
/// So many large ones stay, the last ones that were asked for.
const KEPT: usize = 24;
const COMES: Motion = Motion::Ease(0.22);

#[derive(Default)]
struct Level {
    image: Option<Arc<RenderImage>>,
    loading: Option<Task<()>>,
}

struct Cell {
    recipe: Arc<Recipe>,
    small: Level,
    large: Level,
    /// How much of the picture is there over its colours.
    shown: Follow,
}

/// What a cell shows in this frame.
#[derive(Clone)]
pub struct Print {
    pub recipe: Arc<Recipe>,
    pub image: Option<Arc<RenderImage>>,
    pub shown: f32,
}

type Gone = Rc<RefCell<Vec<Arc<RenderImage>>>>;

#[derive(Default)]
pub struct Cells {
    all: HashMap<PictureSlot, Cell>,
    /// Pixels in height of the small ones.
    size: u32,
    aspect: f64,
    /// The large ones, the last one asked for at the end.
    large: Vec<PictureSlot>,
    /// They leave graphics memory with the next frame.
    gone: Gone,
}

impl Cells {
    /// Keeps the pictures of these places and lets the others go.
    pub fn keep<'a>(&mut self, slots: impl Iterator<Item = &'a PictureSlot>, model: &WallpaperModel) {
        let mut before = std::mem::take(&mut self.all);
        self.aspect = model.main_display().size.aspect();
        for slot in slots {
            let Some(recipe) = model.recipe(slot) else { continue };
            let known = before.remove(slot).filter(|cell| *cell.recipe == recipe);
            let new =
                || Cell { recipe: Arc::new(recipe), small: Level::default(), large: Level::default(), shown: Follow::new(0.0, COMES) };
            self.all.insert(slot.clone(), known.unwrap_or_else(new));
        }
        before.into_values().for_each(|cell| self.drop_level(cell.small));
        self.large.retain(|slot| self.all.contains_key(slot));
    }

    fn drop_level(&self, level: Level) {
        self.gone.borrow_mut().extend(level.image);
    }

    /// The images nobody shows any more.
    pub fn gone(&self) -> Gone {
        self.gone.clone()
    }

    /// Lets go of all of them, outside of a frame.
    pub fn clear(&mut self, cx: &mut App) {
        let images = self.all.drain().flat_map(|(_, cell)| [cell.small.image, cell.large.image]).flatten();
        let images: Vec<_> = images.chain(self.gone.borrow_mut().drain(..)).collect();
        cx.defer(move |cx| images.into_iter().for_each(|image| cx.drop_image(image, None)));
    }

    /// Asks for what isn't there yet. `high`: how many pixels high a cell is that nobody points at. None: nobody sees them yet.
    pub fn look(&mut self, high: Option<f32>, pool: &Arc<PicturePool>, cx: &mut Context<Start>) {
        let wanted = high.map_or(160, |high| SMALL.into_iter().find(|size| *size as f32 >= high * 1.1).unwrap_or(LARGE));
        let is_other = high.is_some() && self.size != wanted;
        if is_other || self.size == 0 {
            self.size = wanted;
        }
        let priority = if high.is_some() { Priority::Visible } else { Priority::Ahead };
        let size = sized(self.size, self.aspect);
        for (slot, cell) in &mut self.all {
            if is_other || cell.small.image.is_none() && cell.small.loading.is_none() {
                let pending = pool.thumbnail(&cell.recipe, size, true, priority);
                cell.small.loading = Some(load(slot.clone(), pending, false, cx));
            }
        }
    }

    /// The pointer is near these: they get large.
    pub fn enlarge(&mut self, slots: &[&PictureSlot], pool: &Arc<PicturePool>, cx: &mut Context<Start>) {
        for (index, slot) in slots.iter().copied().enumerate() {
            self.large.retain(|known| known != slot);
            self.large.push(slot.clone());
            let Some(cell) = self.all.get_mut(slot).filter(|_| self.size < LARGE) else { continue };
            if cell.large.image.is_none() && cell.large.loading.is_none() {
                let priority = if index == 0 { Priority::Now } else { Priority::Visible };
                let pending = pool.thumbnail(&cell.recipe, sized(LARGE, self.aspect), true, priority);
                cell.large.loading = Some(load(slot.clone(), pending, true, cx));
            }
        }
        for slot in self.large.drain(..self.large.len().saturating_sub(KEPT)) {
            if let Some(cell) = self.all.get_mut(&slot) {
                self.gone.borrow_mut().extend(std::mem::take(&mut cell.large).image);
            }
        }
    }

    fn arrive(&mut self, slot: &PictureSlot, is_large: bool, image: Option<Arc<RenderImage>>) {
        let Some(cell) = self.all.get_mut(slot) else { return self.gone.borrow_mut().extend(image) };
        let level = if is_large { &mut cell.large } else { &mut cell.small };
        // A task that ends itself would never get here.
        if let Some(task) = level.loading.take() {
            task.detach();
        }
        if image.is_some() {
            self.gone.borrow_mut().extend(std::mem::replace(&mut level.image, image));
            cell.shown.to(1.0);
        }
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.all.values_mut().fold(false, |is_moving, cell| {
            cell.shown.step(dt);
            is_moving | cell.shown.is_moving()
        })
    }

    /// `high` is how many pixels high it is now.
    pub fn print(&self, slot: &PictureSlot, high: f32) -> Option<Print> {
        let cell = self.all.get(slot)?;
        let large = cell.large.image.as_ref().filter(|_| high > self.size as f32);
        let image = large.or(cell.small.image.as_ref()).or(cell.large.image.as_ref()).cloned();
        Some(Print { recipe: cell.recipe.clone(), image, shown: cell.shown.at() })
    }
}

fn sized(height: u32, aspect: f64) -> PixelSize {
    PixelSize::new((f64::from(height) * aspect).round().max(1.0) as u32, height)
}

fn load(slot: PictureSlot, pending: Pending, is_large: bool, cx: &mut Context<Start>) -> Task<()> {
    cx.spawn(async move |own, cx| {
        let drawn = pending.get().await;
        let image = cx.background_executor().spawn(async move { drawn.ok().and_then(|drawn| pixels(&drawn)) }).await;
        own.update(cx, |own, cx| {
            own.cells.arrive(&slot, is_large, image);
            cx.notify();
        })
        .ok();
    })
}

fn pixels(drawn: &Drawn) -> Option<Arc<RenderImage>> {
    let pixels = RgbaImage::from_raw(drawn.width as u32, drawn.height as u32, drawn.bgra.to_vec())?;
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}
