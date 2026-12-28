//! How bright pictures are, and running collections that change without the desktop jumping.

use std::collections::HashMap;

use freshcoat_kit::{CollectionID, Mode, Picture, PictureID, PictureSlot, Recipe, Running, Showing, WallpaperCollection};
use freshcoat_render::{Cancel, Hues, PictureTone};
use gpui::Context;

use super::WallpaperModel;

#[derive(Clone)]
pub(super) struct Tone {
    recipe: Recipe,
    /// `Recipe::stamp` when it was measured.
    stamp: u64,
    /// None: its photo isn't on this Mac yet.
    pub value: Option<PictureTone>,
}

/// How many pictures are measured at once.
const BATCH: usize = 4;

impl WallpaperModel {
    /// Whether a picture is dark enough for dark mode, by your word or as measured. None: not measured yet.
    pub fn slot_is_dark(&self, slot: &PictureSlot) -> Option<bool> {
        // An edited picture keeps its old answer for the moment until the new one is there.
        let measured = || Some(self.tones.get(slot)?.value?.is_dark());
        self.picture(&slot.picture)?.counts_as_dark_in(slot.light).or_else(measured)
    }

    /// What was measured, whatever you said about the picture. None: not measured yet.
    pub fn measured_dark(&self, picture: &Picture) -> Option<bool> {
        self.meter.known(&picture.recipe).map(|tone| tone.is_dark())
    }

    /// How many of a collection's pictures are dark, with the sun how many of its six lights. None until all are measured.
    /// A photo that isn't on this Mac yet doesn't count: the desktop can't show it either.
    pub fn dark_count(&self, collection: &WallpaperCollection) -> Option<usize> {
        let slots = self.usable(collection).shows();
        let is_known = |slot: &PictureSlot| {
            self.is_measured(slot) || self.picture(&slot.picture).is_some_and(|picture| picture.counts_as_dark_in(slot.light).is_some())
        };
        slots.iter().all(is_known).then(|| slots.iter().filter(|slot| self.slot_is_dark(slot) == Some(true)).count())
    }

    /// In dark mode, only the collection's dark pictures.
    pub fn set_dark_only(&mut self, on: bool, id: &str, cx: &mut Context<Self>) {
        if let Some(collection) = self.collection(id).filter(|collection| collection.dark_only != on).cloned() {
            self.save_collection(&WallpaperCollection { dark_only: on, ..collection }, cx);
        }
    }

    /// Overrules what was measured. None goes back to that.
    pub fn set_counts_as_dark(&mut self, dark: Option<bool>, id: &str, cx: &mut Context<Self>) {
        if let Some(picture) = self.picture(id).filter(|picture| picture.counts_as_dark != dark).cloned() {
            self.save_picture(&Picture { counts_as_dark: dark, ..picture }, cx);
        }
    }

    /// 0…1. None: not measured yet.
    pub(super) fn brightness(&self, slot: &PictureSlot) -> Option<f64> {
        Some(self.tones.get(slot)?.value?.brightness)
    }

    fn is_measured(&self, slot: &PictureSlot) -> bool {
        let recipe = self.picture(&slot.picture).map(|picture| &picture.recipe);
        self.tones.get(slot).is_some_and(|tone| Some(&tone.recipe) == recipe && tone.stamp == tone.recipe.stamp())
    }

    /// The collections that run on a display, plugged in or not.
    fn running_collections(&self) -> Vec<&WallpaperCollection> {
        let running = self.state.shared.iter().chain(self.state.displays.values().filter_map(|memory| memory.running.as_ref()));
        let ids: Vec<&CollectionID> = running
            .filter_map(|running| match &running.showing {
                Showing::Collection(id) => Some(id),
                Showing::Picture(_) => None,
            })
            .collect();
        self.collections.iter().filter(|collection| ids.contains(&&collection.id)).collect()
    }

    /// Changes the library without the desktop jumping to another picture of a running collection, and tells the driver.
    pub(super) fn keeping_pace(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Self)) {
        let running: Vec<_> = self.running_collections().into_iter().cloned().collect();
        for collection in running.iter().filter(|collection| !self.pace.contains_key(&collection.id)).collect::<Vec<_>>() {
            self.pace.insert(collection.id.clone(), self.on_desktop(collection));
        }
        change(self);
        self.is_waiting = true;
        self.catch_up(cx);
        self.measure(cx);
        cx.notify();
    }

    /// The second half of `keeping_pace`. In dark mode it waits for a new picture's brightness: before, nobody knows
    /// whether it takes a turn, and the desktop would change twice.
    fn catch_up(&mut self, cx: &mut Context<Self>) {
        if !self.is_waiting {
            return;
        }
        let running = self.running_collections();
        if self.is_dark && running.iter().any(|collection| collection.dark_only && self.dark_count(collection).is_none()) {
            return;
        }
        let after: HashMap<CollectionID, WallpaperCollection> =
            running.into_iter().map(|collection| (collection.id.clone(), self.on_desktop(collection))).collect();
        let before = std::mem::take(&mut self.pace);
        self.is_waiting = false;
        let (schedule, now) = (self.schedule(), self.now);
        let steady = |running: &mut Running| {
            let Showing::Collection(id) = &running.showing else { return };
            if let (Some(old), Some(new)) = (before.get(id), after.get(id)) {
                *running = schedule.rebased(running, old, new, now);
            }
        };
        let mut next = self.state.clone();
        next.shared.iter_mut().for_each(steady);
        next.displays.values_mut().filter_map(|memory| memory.running.as_mut()).for_each(steady);
        if next != self.state {
            self.write(next, false, cx);
        }
        self.driver.changed();
    }

    /// What was measured another time, at once, so the right picture is up from the start.
    pub(super) fn recall(&mut self, cx: &mut Context<Self>) {
        for slot in self.dark_slots() {
            if !self.is_measured(&slot)
                && let Some(value) = self.recipe(&slot).and_then(|recipe| self.meter.known(&recipe))
            {
                self.learn(slot, Some(value));
            }
        }
        self.catch_up(cx);
    }

    /// What collections that only show dark pictures put on the desktop.
    fn dark_slots(&self) -> Vec<PictureSlot> {
        let mut all: Vec<_> = self.collections.iter().filter(|collection| collection.dark_only).collect();
        all.sort_by_key(|collection| !self.wanted.contains(&collection.id));
        all.into_iter().flat_map(|collection| self.usable(collection).shows()).collect()
    }

    /// Somebody looks at these soon: until they are measured, dark mode shows them as they are in light mode.
    pub fn measure_first(&mut self, ids: &[&str]) {
        self.wanted = ids.iter().map(|id| (*id).to_owned()).collect();
    }

    fn learn(&mut self, slot: PictureSlot, value: Option<PictureTone>) {
        if let Some(recipe) = self.picture(&slot.picture).map(|picture| picture.recipe.clone()) {
            self.tones.insert(slot, Tone { stamp: recipe.stamp(), recipe, value });
        }
    }

    /// Photos may have arrived: what couldn't be measured is tried again.
    pub(super) fn forget_missing(&mut self) {
        self.tones.retain(|_, tone| tone.value.is_some());
    }

    /// Measures what is missing in the background: first the collections that need it, then the rest of the library.
    pub(super) fn measure(&mut self, cx: &mut Context<Self>) {
        if self.measuring.is_some() || self.unmeasured().is_empty() {
            return;
        }
        let meter = self.meter.clone();
        self.measuring = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok((batch, arrivals)) = this.read_with(cx, |model, _| (model.unmeasured(), model.photo_arrivals)) else { return };
                if batch.is_empty() {
                    break;
                }
                let jobs: Vec<_> = batch
                    .into_iter()
                    .map(|(slot, recipe)| {
                        let meter = meter.clone();
                        cx.background_executor().spawn(async move {
                            let tone = meter.measure(&recipe, &Cancel::new());
                            (slot, recipe, tone)
                        })
                    })
                    .collect();
                let mut found = Vec::new();
                for job in jobs {
                    found.push(job.await);
                }
                let learned = this.update(cx, |model, cx| {
                    for (slot, recipe, value) in found {
                        // Edited meanwhile, or not found while its photo arrived: the next batch has it again.
                        if model.recipe(&slot) == Some(recipe) && (value.is_some() || model.photo_arrivals == arrivals) {
                            // An older measurement is better than none.
                            let known = || model.tones.get(&slot)?.value.map(|tone| PictureTone { hues: Some(Hues::default()), ..tone });
                            let value = value.or_else(known);
                            model.learn(slot, value);
                        }
                    }
                    model.catch_up(cx);
                    cx.notify();
                });
                if learned.is_err() {
                    return;
                }
            }
            this.update(cx, |model, _| model.measuring.take().map(gpui::Task::detach)).ok();
        }));
    }

    /// The next few to measure.
    fn unmeasured(&self) -> Vec<(PictureSlot, Recipe)> {
        let suns = self.collections.iter().filter(|collection| !collection.dark_only && collection.mode == Mode::Sun);
        let mut slots = self.dark_slots();
        slots.extend(suns.flat_map(|collection| self.usable(collection).shows()));
        slots.extend(self.newest().into_iter().map(|picture| PictureSlot::new(picture.id.clone())));
        // Those of an older version last: only the filter by colour waits for them.
        let has_hues = |slot: &PictureSlot| self.tones.get(slot).and_then(|tone| tone.value).is_none_or(|tone| tone.hues.is_some());
        let older: Vec<_> = slots.iter().filter(|slot| self.is_measured(slot) && !has_hues(slot)).cloned().collect();
        slots.retain(|slot| !self.is_measured(slot));
        slots.extend(older);
        let mut found: Vec<(PictureSlot, Recipe)> = Vec::new();
        for slot in slots {
            if found.len() == BATCH {
                break;
            }
            if found.iter().any(|(known, _)| *known == slot) {
                continue;
            }
            if let Some(recipe) = self.recipe(&slot) {
                found.push((slot, recipe));
            }
        }
        found
    }

    /// Whether dark mode has dark pictures to show in this collection. Not before they are measured. With the sun, Night
    /// stands in for the bright lights, so nothing changes without a dark Night.
    pub fn has_dark_ones(&self, collection: &WallpaperCollection) -> bool {
        if !collection.dark_only || self.dark_count(collection).unwrap_or(0) == 0 {
            return false;
        }
        let night = || self.usable(collection).sun_slot(freshcoat_kit::SunLight::Night);
        collection.mode != Mode::Sun || night().and_then(|night| self.slot_is_dark(&night)) == Some(true)
    }

    /// Whether every picture of the library was measured.
    pub fn is_library_measured(&self) -> bool {
        let everything: Vec<PictureID> = self.pictures.keys().cloned().collect();
        self.dark_count(&WallpaperCollection::new("", everything)).is_some()
    }
}
