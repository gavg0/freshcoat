use std::collections::{BTreeMap, BTreeSet};

use freshcoat_kit::{
    CollectionID, Date, DesktopState, DisplayInfo, Picture, PictureID, PictureSlot, PixelSize, Place, Recipe, Schedule, Showing,
    WallpaperCollection, WallpaperFolder,
};
use jiff::tz::TimeZone;

/// What one display should show, before anything is drawn.
#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub display: DisplayInfo,
    pub slot: Option<PictureSlot>,
    /// None: nothing was set for it, or nothing is left to show. The desktop stays as it is.
    pub recipe: Option<Recipe>,
    pub until: Option<Date>,
    pub next: Option<Recipe>,
}

/// The state and the documents it points at, read in one go.
#[derive(Default)]
pub(crate) struct Scene {
    pub state: DesktopState,
    /// With pictures that no longer exist left out.
    pub collections: BTreeMap<CollectionID, WallpaperCollection>,
    pub pictures: BTreeMap<PictureID, Picture>,
}

impl Scene {
    pub fn load(folder: &WallpaperFolder) -> Self {
        let mut scene = Self { state: folder.read_state(), ..Self::default() };
        let own = scene.state.displays.values().filter_map(|memory| memory.running.as_ref());
        let showings: BTreeSet<Showing> = scene.state.shared.iter().chain(own).map(|running| running.showing.clone()).collect();
        for showing in showings {
            match showing {
                Showing::Picture(id) => {
                    scene.has(folder, &id);
                }
                Showing::Collection(id) => {
                    let found = folder.read::<WallpaperCollection>(&folder.collection_file(&id));
                    if let Some(mut collection) = found.filter(|collection| collection.deleted_at.is_none()) {
                        scene.keep_existing(folder, &mut collection);
                        scene.collections.insert(id, collection);
                    }
                }
            }
        }
        scene
    }

    fn keep_existing(&mut self, folder: &WallpaperFolder, collection: &mut WallpaperCollection) {
        collection.pictures.retain(|id| self.has(folder, id));
        collection.sun.swaps.retain(|_, id| self.has(folder, id));
        collection.single = collection.single.take().filter(|id| self.has(folder, id));
        collection.sun.picture = collection.sun.picture.take().filter(|id| self.has(folder, id));
    }

    fn has(&mut self, folder: &WallpaperFolder, id: &PictureID) -> bool {
        if self.pictures.contains_key(id) {
            return true;
        }
        let found = folder.read::<Picture>(&folder.picture_file(id)).filter(|picture| picture.deleted_at.is_none());
        found.is_some_and(|picture| self.pictures.insert(id.clone(), picture).is_none())
    }

    pub fn recipe(&self, slot: &PictureSlot) -> Option<Recipe> {
        let recipe = &self.pictures.get(&slot.picture)?.recipe;
        Some(slot.light.map_or_else(|| recipe.clone(), |light| recipe.lit(Some(light))))
    }

    /// Everything the collections on these displays show, beginning with the pictures that are up.
    pub fn coming(&self, plans: &[Plan]) -> Vec<(Recipe, PixelSize)> {
        let rows = plans.iter().map(|plan| {
            let Some(Showing::Collection(id)) = self.state.running(&plan.display.id).map(|running| &running.showing) else {
                return Vec::new();
            };
            let mut slots = self.collections.get(id).map(WallpaperCollection::shows).unwrap_or_default();
            if let Some(up) = slots.iter().position(|slot| Some(slot) == plan.slot.as_ref()) {
                slots.rotate_left(up);
            }
            slots.iter().filter_map(|slot| Some((self.recipe(slot)?, plan.display.size))).collect()
        });
        let rows: Vec<Vec<_>> = rows.collect();
        let longest = rows.iter().map(Vec::len).max().unwrap_or(0);
        (0..longest).flat_map(|at| rows.iter().filter_map(move |row| row.get(at).cloned())).collect()
    }

    pub fn has_dark_only(&self) -> bool {
        self.collections.values().any(|collection| collection.dark_only)
    }

    /// `dark` holds the pictures that are dark enough. None: macOS is in light mode, and all of them count.
    pub fn plans(&self, displays: Vec<DisplayInfo>, now: Date, zone: TimeZone, dark: Option<&BTreeSet<PictureSlot>>) -> Vec<Plan> {
        let place = self.state.place.clone().unwrap_or_else(|| Place::time_zone_city(&zone));
        let schedule = Schedule::new(place, zone);
        displays.into_iter().map(|display| self.plan(display, now, &schedule, dark)).collect()
    }

    fn plan(&self, display: DisplayInfo, now: Date, schedule: &Schedule, dark: Option<&BTreeSet<PictureSlot>>) -> Plan {
        let shown = self.state.running(&display.id).and_then(|running| {
            let collection = match &running.showing {
                Showing::Collection(id) => self.collections.get(id),
                Showing::Picture(_) => None,
            };
            let collection = collection.map(|collection| match dark {
                Some(dark) => collection.in_dark(|slot| dark.contains(slot)),
                None => collection.clone(),
            });
            let shown = schedule.now(running, collection.as_ref(), now, None)?;
            Some((self.recipe(&shown.slot)?, shown))
        });
        let Some((recipe, shown)) = shown else { return Plan { display, slot: None, recipe: None, until: None, next: None } };
        let next = shown.next.and_then(|slot| self.recipe(&slot));
        Plan { display, slot: Some(shown.slot), recipe: Some(recipe), until: shown.until, next }
    }
}
