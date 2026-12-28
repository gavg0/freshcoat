//! What is drawn of the pictures on the table: each small, and those that fill the window as large as it is.

use std::{collections::HashMap, sync::Arc};

use freshcoat_film::luminance;
use freshcoat_kit::{PixelSize, Recipe};
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Plate, Priority};
use gpui::{Context, Entity, Task};

const SMALL: u32 = 360;
/// Along the longer side. Nobody sees more, and a picture for a 5K display takes 60 MB.
const FINEST: u32 = 4096;

struct Print {
    colors: Arc<Plate>,
    small: Option<Arc<Plate>>,
    full: Option<Arc<Plate>>,
    /// What was asked for, and the work on it.
    small_asked: Option<Task<()>>,
    full_asked: Option<(PixelSize, Task<()>)>,
    has_failed: bool,
    /// `Recipe::stamp` when it was asked for.
    stamp: u64,
    /// How bright it is, 0 to 1.
    light: f32,
}

pub struct Prints {
    model: Entity<WallpaperModel>,
    prints: HashMap<Arc<Recipe>, Print>,
}

/// The pixels a picture for a display of that shape needs to cover the window. Where it is cut, it is cut on whole pixels.
pub fn covering(window: PixelSize, aspect: f64) -> PixelSize {
    let (wide, high) = (f64::from(window.width), f64::from(window.height));
    let share = (f64::from(FINEST) / wide.max(high * aspect)).min(1.0);
    let even = |side: f64, of: u32| {
        let side = (side * share).round().max(1.0) as u32;
        if share == 1.0 && side > of { side + (side - of) % 2 } else { side }
    };
    if wide / high > aspect {
        PixelSize::new(even(wide, window.width), even(wide / aspect, window.height))
    } else {
        PixelSize::new(even(high * aspect, window.width), even(high, window.height))
    }
}

impl Prints {
    pub fn new(model: Entity<WallpaperModel>) -> Self {
        Self { model, prints: HashMap::new() }
    }

    fn print(&mut self, recipe: &Arc<Recipe>) -> &mut Print {
        self.prints.entry(recipe.clone()).or_insert_with(|| Print {
            colors: Arc::new(Plate::colors(recipe)),
            small: None,
            full: None,
            small_asked: None,
            full_asked: None,
            has_failed: false,
            stamp: recipe.stamp(),
            light: 0.5,
        })
    }

    /// Has `large` drawn to fill `window`, the most urgent first, and `small` small. What isn't among them is let go.
    pub fn want(&mut self, large: &[Arc<Recipe>], small: &[Arc<Recipe>], window: PixelSize, cx: &mut Context<Self>) {
        self.prints.retain(|recipe, _| large.contains(recipe) || small.contains(recipe));
        for (recipe, print) in &mut self.prints {
            if print.stamp != recipe.stamp() {
                // What is there stays until it is drawn anew.
                (print.stamp, print.small_asked, print.full_asked) = (recipe.stamp(), None, None);
            }
            if !large.contains(recipe) {
                (print.full, print.full_asked) = (None, None);
            }
        }
        let aspect = self.model.read(cx).main_display().size.aspect();
        for (rank, recipe) in large.iter().enumerate() {
            self.ask_small(recipe, aspect, if rank == 0 { Priority::Now } else { Priority::Ahead }, cx);
        }
        let size = covering(window, aspect);
        for (rank, recipe) in large.iter().enumerate() {
            let priority = [Priority::Now, Priority::Visible].get(rank).copied().unwrap_or(Priority::Ahead);
            self.ask_full(recipe, size, priority, cx);
        }
        for recipe in small {
            self.ask_small(recipe, aspect, Priority::Visible, cx);
        }
    }

    fn ask_small(&mut self, recipe: &Arc<Recipe>, aspect: f64, priority: Priority, cx: &mut Context<Self>) {
        if self.print(recipe).small_asked.is_some() {
            return;
        }
        let size = PixelSize::new((f64::from(SMALL) * aspect).round().max(1.0) as u32, SMALL);
        let task =
            self.draw(recipe, size, priority, |print, plate, light| (print.small, print.light) = (plate.or(print.small.take()), light), cx);
        self.print(recipe).small_asked = Some(task);
    }

    fn ask_full(&mut self, recipe: &Arc<Recipe>, size: PixelSize, priority: Priority, cx: &mut Context<Self>) {
        if self.print(recipe).full_asked.as_ref().is_some_and(|(asked, _)| *asked == size) {
            return;
        }
        let done = |print: &mut Print, plate: Option<Arc<Plate>>, _: f32| {
            print.has_failed = plate.is_none();
            print.full = plate.or(print.full.take());
        };
        let task = self.draw(recipe, size, priority, done, cx);
        self.print(recipe).full_asked = Some((size, task));
    }

    fn draw(
        &self,
        recipe: &Arc<Recipe>,
        size: PixelSize,
        priority: Priority,
        done: impl FnOnce(&mut Print, Option<Arc<Plate>>, f32) + 'static,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let pending = self.model.read(cx).pool.thumbnail(recipe, size, false, priority);
        let recipe = recipe.clone();
        cx.spawn(async move |own, cx| {
            let drawn = pending.get().await.ok();
            let light = drawn.as_ref().map_or(0.5, |drawn| light(&drawn.bgra));
            let plate = drawn.and_then(|drawn| Plate::of(&drawn)).map(Arc::new);
            own.update(cx, |own, cx| {
                if let Some(print) = own.prints.get_mut(&recipe) {
                    done(print, plate, light);
                    cx.notify();
                }
            })
            .ok();
        })
    }

    /// The finest there is: its colours until something is drawn.
    pub fn best(&self, recipe: &Arc<Recipe>) -> Option<Arc<Plate>> {
        let print = self.prints.get(recipe)?;
        Some(print.full.as_ref().or(print.small.as_ref()).unwrap_or(&print.colors).clone())
    }

    pub fn small(&self, recipe: &Arc<Recipe>) -> Option<Arc<Plate>> {
        let print = self.prints.get(recipe)?;
        Some(print.small.as_ref().unwrap_or(&print.colors).clone())
    }

    pub fn light(&self, recipe: &Arc<Recipe>) -> f32 {
        self.prints.get(recipe).map_or(0.5, |print| print.light)
    }

    /// It can fill the window. One that can't be drawn is as ready as it will ever be.
    pub fn is_ready(&self, recipe: &Arc<Recipe>) -> bool {
        self.prints.get(recipe).is_some_and(|print| print.full.is_some() || print.has_failed)
    }
}

/// Of about a thousand of its pixels.
fn light(bgra: &[u8]) -> f32 {
    let pixels = bgra.as_chunks::<4>().0;
    let looked = pixels.iter().step_by((pixels.len() / 1009).max(1));
    let (sum, all) = looked.fold((0.0, 0.0_f32), |(sum, all), pixel| {
        let [blue, green, red] = [0, 1, 2].map(|part| f32::from(pixel[part]) / 255.0);
        (sum + luminance([red, green, blue]), all + 1.0)
    });
    sum / all.max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_covers_the_window_and_is_cut_on_whole_pixels() {
        for (wide, high) in [(2880, 1800), (1800, 1200), (3456, 2160), (1801, 1201), (900, 2000)] {
            let made = covering(PixelSize::new(wide, high), 3456.0 / 2234.0);
            assert!(made.width == wide && made.height >= high || made.height == high && made.width >= wide, "{made:?}");
            assert!((made.width - wide).is_multiple_of(2) && (made.height - high).is_multiple_of(2), "{made:?}");
        }
        let wide = covering(PixelSize::new(5120, 2160), 1.6);
        assert_eq!((wide.width, wide.height), (4096, 2560));
    }
}
