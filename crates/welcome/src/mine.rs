//! The pictures somebody keeps here. The last one goes on through the steps that follow, and small prints of them and of others
//! lie on the pages.

use std::{collections::HashMap, sync::Arc};

use freshcoat_kit::{Palette, Picture, PictureID, PixelSize, RGB, Recipe, ShapeKind, Shuffler};
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Plate, Priority};
use gpui::{Context, Entity, Hsla, Task, rgb};

/// Pixels in height of a print. The kernel that lays them takes averages, so they may be shown much smaller.
const HIGH: u32 = 360;
/// So many prints stay, some 40 MB. Whoever presses on and on would fill the memory with pictures nobody sees any more.
const PRINTS: usize = 48;

struct Small {
    plate: Arc<Plate>,
    /// None: it is there.
    loading: Option<Task<()>>,
    /// When somebody asked for it last.
    used: u64,
}

struct Kept {
    recipe: Arc<Recipe>,
    /// Everything it has looked like, from when it was first kept on. A sheet may still show any of them.
    looks: Vec<Arc<Recipe>>,
    id: PictureID,
    /// It was in the library before, so it isn't ours to delete.
    was_there: bool,
}

pub struct Mine {
    model: Entity<WallpaperModel>,
    seen: Arc<Recipe>,
    kept: Vec<Kept>,
    /// What became of one that was kept, until the library has it. Another one may have been kept meanwhile.
    changed: Option<(PictureID, Arc<Recipe>)>,
    plates: HashMap<Arc<Recipe>, Small>,
    asked: u64,
}

/// For whoever never saw another one.
fn first() -> Recipe {
    Recipe::shaped(ShapeKind::Pour, [("scale", 0.5)], Palette::PLUM.colors).with_seed(3.0).with_grain(0.12).with_vignette(0.25)
}

impl Mine {
    pub fn new(model: Entity<WallpaperModel>) -> Self {
        Self { model, seen: Arc::new(first()), kept: Vec::new(), changed: None, plates: HashMap::new(), asked: 0 }
    }

    /// The one that goes on through the introduction: the last one that was kept, or the last one that was looked at.
    pub fn now(&self) -> Arc<Recipe> {
        self.kept.last().map_or_else(|| self.seen.clone(), |kept| self.look_of(kept))
    }

    fn look_of(&self, kept: &Kept) -> Arc<Recipe> {
        self.changed.as_ref().filter(|(id, _)| *id == kept.id).map_or(&kept.recipe, |(_, changed)| changed).clone()
    }

    fn place(&self, look: &Arc<Recipe>) -> Option<usize> {
        self.kept.iter().rposition(|kept| kept.looks.contains(look))
    }

    /// The one that was looked at last, kept or not.
    pub fn seen(&self) -> Arc<Recipe> {
        self.seen.clone()
    }

    /// What was kept, the last one first.
    pub fn kept(&self) -> impl Iterator<Item = Arc<Recipe>> {
        self.kept.iter().rev().map(|kept| kept.recipe.clone())
    }

    pub fn looks_at(&mut self, recipe: &Arc<Recipe>) {
        self.seen = recipe.clone();
    }

    /// It looks like this from here on.
    pub fn change(&mut self, recipe: Arc<Recipe>) {
        let Some(kept) = self.kept.last_mut() else { return self.seen = recipe };
        self.changed = Some((kept.id.clone(), recipe));
    }

    /// The library takes what became of it, in the place of what was kept.
    pub fn settle(&mut self, cx: &mut Context<Self>) {
        let Some((id, changed)) = self.changed.clone() else { return };
        let Some(kept) = self.kept.iter_mut().find(|kept| kept.id == id && kept.recipe != changed) else {
            self.changed = None;
            return;
        };
        let picture = self.model.read(cx).picture(&id).cloned();
        let is_saved = if kept.was_there {
            // The one that was there before stays as it was, and this is one of its own.
            let id = self.model.update(cx, |model, cx| model.keep(&changed, None, None, cx).id);
            let is_saved = self.model.read(cx).picture(&id).is_some();
            if is_saved {
                (kept.id, kept.was_there) = (id, false);
            }
            is_saved
        } else if let Some(picture) = picture {
            // "Cobalt Pour" is no name for a golden one.
            let has_own_name = picture.name != Shuffler::name(&kept.recipe, None);
            let name = if has_own_name { picture.name.clone() } else { Shuffler::name(&changed, None) };
            self.model.update(cx, |model, cx| model.save_picture(&Picture { recipe: (*changed).clone(), name, ..picture }, cx))
        } else {
            false
        };
        // Otherwise that was said, and the next one who leaves tries it again.
        if is_saved {
            kept.recipe = changed.clone();
            kept.looks.push(changed);
            self.changed = None;
        }
        cx.notify();
    }

    /// What became of one that was kept.
    pub fn now_of(&self, look: &Arc<Recipe>) -> Arc<Recipe> {
        self.place(look).map_or_else(|| look.clone(), |at| self.look_of(&self.kept[at]))
    }

    /// Into the library. False when it couldn't be saved, and then that was said.
    pub fn keep(&mut self, recipe: &Arc<Recipe>, cx: &mut Context<Self>) -> bool {
        if self.kept.iter().any(|kept| kept.recipe == *recipe) {
            return true;
        }
        let there = self.model.read(cx).picture_like(recipe).map(|there| there.id.clone());
        let was_there = there.is_some();
        let id = there.unwrap_or_else(|| self.model.update(cx, |model, cx| model.keep(recipe, None, None, cx).id));
        let is_saved = self.model.read(cx).picture(&id).is_some();
        if is_saved {
            self.kept.push(Kept { recipe: recipe.clone(), looks: vec![recipe.clone()], id, was_there });
            cx.notify();
        }
        is_saved
    }

    /// Out of the library again, unless it was there before.
    pub fn take_out(&mut self, recipe: &Arc<Recipe>, cx: &mut Context<Self>) {
        let changed = self.changed.as_ref().filter(|(_, changed)| changed == recipe).map(|(id, _)| id);
        let changed = changed.and_then(|id| self.kept.iter().position(|kept| kept.id == *id));
        let Some(index) = changed.or_else(|| self.place(recipe)) else { return };
        let kept = self.kept.remove(index);
        self.changed.take_if(|(id, _)| *id == kept.id);
        let picture = self.model.read(cx).picture(&kept.id).filter(|_| !kept.was_there).cloned();
        if let Some(picture) = picture {
            self.model.update(cx, |model, cx| model.delete_picture(&picture, cx));
        }
        cx.notify();
    }

    /// A print of this picture: its colours until it is drawn.
    pub fn plate(&mut self, recipe: &Arc<Recipe>, cx: &mut Context<Self>) -> Arc<Plate> {
        self.asked += 1;
        if let Some(there) = self.plates.get_mut(recipe) {
            there.used = self.asked;
            return there.plate.clone();
        }
        if self.plates.len() >= PRINTS
            && let Some(oldest) = self.plates.iter().min_by_key(|(_, small)| small.used).map(|(recipe, _)| recipe.clone())
        {
            self.plates.remove(&oldest);
        }
        let model = self.model.read(cx);
        let wide = (f64::from(HIGH) * model.main_display().size.aspect()).round().max(1.0) as u32;
        let pending = model.pool.thumbnail(recipe, PixelSize::new(wide, HIGH), true, Priority::Visible);
        let name = recipe.clone();
        let loading = cx.spawn(async move |own, cx| {
            let drawn = pending.get().await;
            let plate = cx.background_executor().spawn(async move { drawn.ok().and_then(|drawn| Plate::of(&drawn)) }).await;
            own.update(cx, |own, cx| {
                if let Some(small) = own.plates.get_mut(&name) {
                    if let Some(plate) = plate {
                        small.plate = Arc::new(plate);
                    }
                    if let Some(task) = small.loading.take() {
                        task.detach();
                    }
                    cx.notify();
                }
            })
            .ok();
        });
        let plate = Arc::new(Plate::colors(recipe));
        self.plates.insert(recipe.clone(), Small { plate: plate.clone(), loading: Some(loading), used: self.asked });
        plate
    }
}

#[cfg(test)]
impl Mine {
    pub fn prints(&self) -> usize {
        self.plates.len()
    }

    pub fn has_print(&self, recipe: &Arc<Recipe>) -> bool {
        self.plates.contains_key(recipe)
    }
}

/// What a drop of these colours looks like: the one that has most to say in the picture, and a deep one beside it.
pub fn inks(colors: &[RGB; 5]) -> [Hsla; 2] {
    let strong = |color: &RGB| {
        let [r, g, b] = [color.r, color.g, color.b];
        r.max(g).max(b) - r.min(g).min(b) + 0.35 * r.max(g).max(b)
    };
    let strongest = |of: &[RGB], but: Option<RGB>| {
        of.iter().copied().filter(|color| Some(*color) != but).max_by(|a, b| strong(a).total_cmp(&strong(b))).unwrap_or(colors[0])
    };
    let bright = strongest(&colors[1..], None);
    [bright, strongest(&colors[..3], Some(bright))].map(|color| {
        let [r, g, b] = color.bytes();
        rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)).into()
    })
}
