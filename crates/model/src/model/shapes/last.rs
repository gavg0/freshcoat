//! How pictures with a shape from a file looked last, for the time when the file isn't there.

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use freshcoat_kit::{PixelSize, Recipe, WallpaperFolder};
use freshcoat_render::{Cancel, PictureCache, Quality, last_name, unfinished};
use gpui::{Context, Task};

use super::super::WallpaperModel;

#[derive(Default)]
pub(in crate::model) struct Last {
    drawing: Option<Task<()>>,
    is_behind: bool,
}

/// Enough for a large display, a few hundred kilobytes.
const WIDTH: u32 = 2560;
/// The window draws first.
const PAUSE: Duration = Duration::from_millis(800);

fn index_file(folder: &WallpaperFolder) -> std::path::PathBuf {
    folder.kept_shapes().join("last.json")
}

/// Draws those that aren't as they look now. The index says which file each was drawn with.
fn draw(recipes: &[Recipe], size: PixelSize, cache: &PictureCache) {
    let folder = &cache.shelf.folder;
    let mut index: HashMap<String, u64> = folder.read(&index_file(folder)).unwrap_or_default();
    for recipe in recipes {
        let (name, stamp) = (last_name(recipe), recipe.stamp());
        let file = folder.last_drawn(&name);
        if index.get(&name) == Some(&stamp) && file.is_file() || recipe.missing().is_some() {
            continue;
        }
        let picture = cache.renderer.image(&unfinished(recipe), size, Quality::Full, &*cache.shelf, &Cancel::new());
        // Changed or gone while it was drawn: the next round sees to it.
        if picture.is_ok_and(|picture| recipe.stamp() == stamp && picture.write(&file, 0.9).is_ok()) {
            index.insert(name, stamp);
            let _ = folder.write(&index, &index_file(folder));
        }
    }
}

impl WallpaperModel {
    /// Of every picture there is, deleted ones and the one in the Studio too.
    pub(super) fn every_recipe(&self) -> impl Iterator<Item = &Recipe> {
        let all = self.pictures.values().chain(self.deleted.pictures.values()).map(|picture| &picture.recipe);
        let in_hand = self.draft.iter().chain(self.unfinished().map(|work| &work.draft)).map(|draft| &draft.recipe);
        all.chain(in_hand)
    }

    fn with_own_shapes(&self) -> impl Iterator<Item = &Recipe> {
        self.every_recipe().filter(|recipe| recipe.own().next().is_some())
    }

    /// In the background, one after the other.
    pub(in crate::model) fn keep_last(&mut self, cx: &mut Context<Self>) {
        if self.is_on_trial || !self.shapes.has_looked {
            return;
        }
        if self.shapes.last.drawing.is_some() {
            self.shapes.last.is_behind = true;
            return;
        }
        if self.with_own_shapes().next().is_none() {
            return;
        }
        self.shapes.last.drawing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let Ok(drawn) = this.update(cx, |model, cx| {
                model.shapes.last.is_behind = false;
                model.draw_last(cx)
            }) else {
                return;
            };
            drawn.await;
            this.update(cx, |model, cx| {
                model.shapes.last.drawing = None;
                if std::mem::take(&mut model.shapes.last.is_behind) {
                    model.keep_last(cx);
                }
            })
            .ok();
        }));
    }

    /// Those that aren't as they look now, right away.
    pub(in crate::model) fn draw_last(&self, cx: &Context<Self>) -> Task<()> {
        if self.is_on_trial {
            return Task::ready(());
        }
        let recipes: Vec<Recipe> = self.with_own_shapes().filter(|recipe| recipe.missing().is_none()).cloned().collect();
        let size = PixelSize::new(WIDTH, (f64::from(WIDTH) / self.main_display().size.aspect()).round() as u32);
        let cache = self.cache().clone();
        cx.background_executor().spawn(async move { draw(&recipes, size, &cache) })
    }

    /// The names of all that could still be asked for.
    pub(in crate::model) fn last_names(&self) -> HashSet<String> {
        let steps = self.history.recipes().filter(|recipe| recipe.own().next().is_some());
        self.with_own_shapes().chain(steps).map(last_name).collect()
    }
}
