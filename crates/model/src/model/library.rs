//! What the pages do to an open collection and to the library as a whole.

use std::{collections::BTreeSet, rc::Rc};

use freshcoat_desktop::DefaultWallpaper;
use freshcoat_kit::{
    LightStart, Mode, Now, PhotoBase, Picture, PictureID, PictureSlot, Recipe, Showing, SunLight, SunSetup, WallpaperCollection,
};
use gpui::Context;

use super::{Draft, PhotoInHand, WallpaperModel, pictures::with};
use crate::{Film, RingItem, RingOrder};

impl WallpaperModel {
    // One collection ------------------------------------------------------------------------------------------------

    /// What this collection shows on the first display that runs it.
    pub fn shown(&self, collection: &WallpaperCollection) -> Option<Now> {
        let showing = Showing::Collection(collection.id.clone());
        let main = self.main_display();
        let mut displays = std::iter::once(&main.id).chain(self.displays.iter().map(|display| &display.id));
        let display = displays.find(|id| self.running(Some(id)).is_some_and(|running| running.showing == showing))?;
        self.showing(Some(display))
    }

    /// The slot this collection shows now, or would show if it were set.
    pub fn slot_now(&self, collection: &WallpaperCollection) -> Option<PictureSlot> {
        if let Some(shown) = self.shown(collection) {
            return Some(shown.slot);
        }
        let collection = self.on_desktop(collection);
        match collection.mode {
            Mode::Sun => collection.sun_slot(self.schedule().light(&collection.sun, self.now).light),
            Mode::Single => collection.single.or(collection.pictures.into_iter().next()).map(PictureSlot::new),
            Mode::Interval => collection.pictures.into_iter().next().map(PictureSlot::new),
        }
    }

    /// Whether one picture stays up only while macOS is dark: the one dark one of several, or one in place of the chosen one.
    pub fn is_standing_in(&self, collection: &WallpaperCollection) -> bool {
        let up = self.strip(&self.on_desktop(collection));
        collection.mode != Mode::Sun && up.len() == 1 && up != self.strip(collection)
    }

    /// The light that comes after the one that is up.
    pub fn next_light(&self, on: Option<&str>) -> Option<SunLight> {
        let collection = self.collection_showing(on).filter(|collection| collection.mode == Mode::Sun)?;
        let light = Film::light(&collection.sun, self.running(on)?, &self.showing(on)?, self.now, &self.schedule());
        Some(light.next())
    }

    /// The library picture for a dragged or clicked item. A macOS wallpaper is kept as it is the first time.
    pub fn kept(&mut self, item: &RingItem, cx: &mut Context<Self>) -> PictureID {
        match item {
            RingItem::Picture(id) => id.clone(),
            RingItem::Mac(id) => self.keep_photo(&PhotoInHand::new(PhotoBase::mac(id), DefaultWallpaper::title_for(id)), cx).id,
        }
    }

    /// Puts a picture at a position among the shown ones, new or moved. False when it couldn't be saved.
    pub fn place_picture(&mut self, id: &str, collection: &str, index: usize, cx: &mut Context<Self>) -> bool {
        let Some(stored) = self.collection(collection).filter(|_| self.pictures.contains_key(id)) else { return false };
        let pictures = RingOrder::placed(id, &stored.pictures, &self.usable(stored).pictures, index);
        if pictures == stored.pictures {
            return true;
        }
        let copy = WallpaperCollection { pictures, ..stored.clone() };
        self.save_collection(&copy, cx)
    }

    pub fn take_out(&mut self, id: &str, of: &str, cx: &mut Context<Self>) {
        let (Some(collection), Some(picture)) = (self.collection(of).cloned(), self.picture(id)) else { return };
        let (id, text) = (id.to_owned(), format!("Took {} out of {}", picture.name, collection.name));
        if !self.remove_it(&id, of, cx) {
            return;
        }
        self.show_with(text, "Undo", cx, move |model, cx| model.restore(&id, &collection, cx));
    }

    /// `swap`, for one light by hand: says what it shows now, with the way back.
    pub fn swap_in(&mut self, light: SunLight, id: &str, collection: &str, cx: &mut Context<Self>) {
        let before = self.collection(collection).cloned();
        if self.swap(light, id, collection, cx)
            && before.as_ref() != self.collection(collection)
            && let Some(name) = self.picture(id).map(|picture| picture.name.clone())
        {
            self.show_step(format!("{} shows {name} now", light.title()), cx);
        }
    }

    /// Shows a picture in one light instead of the main one. In a collection without pictures it becomes the main one.
    /// False when it couldn't be saved.
    pub fn swap(&mut self, light: SunLight, id: &str, collection: &str, cx: &mut Context<Self>) -> bool {
        let Some(stored) = self.collection(collection).filter(|_| self.pictures.contains_key(id)) else { return false };
        let mut copy = stored.clone();
        match self.usable(stored).sun_picture() {
            None => copy.sun.picture = Some(id.to_owned()),
            Some(main) if main == id => self.show_main(light, &mut copy),
            Some(_) => drop(copy.sun.swaps.insert(light, id.to_owned())),
        }
        if !copy.pictures.iter().any(|other| other == id) {
            copy.pictures.push(id.to_owned());
        }
        copy == *stored || self.save_collection(&copy, cx)
    }

    /// The main picture again instead of the light's own.
    pub fn put_back(&mut self, light: SunLight, collection: &str, cx: &mut Context<Self>) {
        let Some(stored) = self.collection(collection).cloned() else { return };
        let Some(own) = stored.sun.swaps.get(&light).cloned() else { return };
        let mut copy = stored.clone();
        self.show_main(light, &mut copy);
        if copy == stored {
            return;
        }
        if !self.save_collection(&copy, cx) {
            return;
        }
        let main = self.usable(&copy).sun_picture().and_then(|main| self.picture(main)).map(|main| main.name.clone());
        if let Some(main) = main.filter(|_| self.pictures.contains_key(&own)) {
            self.show_step(format!("{} shows {main} now", light.title()), cx);
        }
    }

    /// The main picture, lit for that time of day. Among five others with a picture of their own it stays as it is: only
    /// this light would be relit. Once no light has another picture, all six are lit again.
    fn show_main(&self, light: SunLight, collection: &mut WallpaperCollection) {
        let shown = self.usable(collection);
        let Some(main) = shown.sun_picture() else { return };
        let is_as_it_is = shown.sun.swaps.get(&light) == Some(main)
            || SunLight::ALL.iter().all(|other| *other == light || shown.sun.swaps.contains_key(other));
        if is_as_it_is {
            collection.sun.swaps.insert(light, main.clone());
        } else {
            collection.sun.swaps.remove(&light);
        }
        if collection.sun.swaps.values().all(|id| id == main || self.is_gone_for_good(id)) {
            collection.sun.swaps.clear();
        }
    }

    /// The picture the six lights are made of. Lights with a picture of their own keep it, unless all have one: nothing of
    /// the new picture would show then.
    pub fn use_in_six_lights(&mut self, id: &str, collection: &str, cx: &mut Context<Self>) {
        let (Some(mut copy), Some(name)) = (self.collection(collection).cloned(), self.picture(id).map(|picture| picture.name.clone()))
        else {
            return;
        };
        let (before, id) = (copy.clone(), id.to_owned());
        let covers = has_own_pictures(&self.usable(&before).sun);
        copy.sun.picture = Some(id.clone());
        copy.sun.swaps.retain(|_, swapped| !covers && *swapped != id);
        if !copy.pictures.contains(&id) {
            copy.pictures.push(id);
        }
        if copy == before || !self.save_collection(&copy, cx) {
            return;
        }
        let lights = match SunLight::ALL.len() - self.usable(&copy).sun.swaps.len() {
            6 => "six lights".to_owned(),
            1 => "one light".to_owned(),
            many => format!("{many} lights"),
        };
        self.show_step(format!("{name} in {lights}"), cx);
    }

    /// "One picture in six lights": the main one, also where a light had another.
    pub fn use_in_every_light(&mut self, id: &str, collection: &str, cx: &mut Context<Self>) {
        let (Some(mut copy), Some(name)) = (self.collection(collection).cloned(), self.picture(id).map(|picture| picture.name.clone()))
        else {
            return;
        };
        copy.sun.swaps.clear();
        copy.sun.picture = Some(id.to_owned());
        if !copy.pictures.iter().any(|other| other == id) {
            copy.pictures.push(id.to_owned());
        }
        if self.save_collection(&copy, cx) {
            self.show_step(format!("{name} in six lights"), cx);
        }
    }

    /// "A picture for every light": the collection's own, the darkest at night and the brightest at noon.
    pub fn use_for_every_light(&mut self, collection: &str, cx: &mut Context<Self>) {
        let Some(mut copy) = self.collection(collection).cloned() else { return };
        let Some(sun) = self.spread(&copy) else { return };
        copy.sun = sun;
        if self.save_collection(&copy, cx) {
            self.show_step(format!("{} has a picture for every light", copy.name), cx);
        }
    }

    /// The collection's pictures over the six lights. None when there is only one.
    pub(super) fn spread(&self, collection: &WallpaperCollection) -> Option<SunSetup> {
        const FROM_DARK: [SunLight; 6] =
            [SunLight::Night, SunLight::Dawn, SunLight::Sunset, SunLight::Golden, SunLight::Morning, SunLight::Noon];
        let brightness = |id: &PictureID| self.brightness(&PictureSlot::new(id.clone())).unwrap_or(0.5);
        let mut pictures = self.usable(collection).pictures;
        // Equally bright ones keep their order.
        pictures.sort_by(|a, b| brightness(a).total_cmp(&brightness(b)));
        let count = pictures.len();
        if count < 2 {
            return None;
        }
        let which = |rank: usize| if count < FROM_DARK.len() { rank * count / FROM_DARK.len() } else { rank * (count - 1) / 5 };
        let swaps = FROM_DARK.into_iter().enumerate().map(|(rank, light)| (light, pictures[which(rank)].clone()));
        Some(SunSetup { picture: pictures.last().cloned(), swaps: swaps.collect(), starts: collection.sun.starts.clone() })
    }

    /// The first time a collection follows the sun: with several pictures each light gets one.
    pub(super) fn ready_for_sun(&self, collection: &mut WallpaperCollection) {
        if collection.sun.picture.is_none()
            && collection.sun.swaps.is_empty()
            && let Some(sun) = self.spread(collection)
        {
            collection.sun = sun;
        }
    }

    /// None goes back to the light's standard.
    pub fn set_start(&mut self, light: SunLight, start: Option<LightStart>, collection: &str, cx: &mut Context<Self>) {
        let Some(mut copy) = self.collection(collection).cloned() else { return };
        match start {
            Some(start) => copy.sun.starts.insert(light, start),
            None => copy.sun.starts.remove(&light),
        };
        self.save_collection(&copy, cx);
    }

    // The library ----------------------------------------------------------------------------------------------------

    /// What the Studio opens with for a library picture. Open `Route::Studio` after it.
    pub fn draft_of(&mut self, id: &str, collection: Option<&str>) {
        if let Some(picture) = self.picture(id) {
            let (recipe, name) = (picture.recipe.clone(), picture.name.clone());
            self.draft = Some(Draft { recipe, name, picture: Some(id.to_owned()), collection: collection.map(str::to_owned) });
        }
    }

    /// The library's picture with this recipe, so nothing is kept twice.
    pub fn picture_like(&self, recipe: &Recipe) -> Option<&Picture> {
        self.pictures.values().find(|picture| picture.recipe == *recipe)
    }

    /// Pictures in no collection, newest first.
    pub fn loose_pictures(&self) -> Vec<&Picture> {
        let used: BTreeSet<&PictureID> = self.collections.iter().flat_map(members).collect();
        self.newest().into_iter().filter(|picture| !used.contains(&picture.id)).collect()
    }

    /// One notice for all of them, and Undo brings all back.
    pub fn delete_from_library(&mut self, ids: &[PictureID], cx: &mut Context<Self>) {
        let up = self.orphans();
        let mut gone: Vec<Picture> = ids.iter().filter_map(|id| self.picture(id)).cloned().collect();
        match &gone[..] {
            [] => {}
            [one] => self.delete_picture(one, cx),
            many => {
                let filled = self.filled();
                for picture in many {
                    self.save_picture(&Self::gone_picture(picture), cx);
                }
                let wanted = many.len();
                gone.retain(|picture| self.picture(&picture.id).is_none());
                if gone.is_empty() {
                    return;
                }
                let text = format!("Deleted {} picture{}", gone.len(), if gone.len() == 1 { "" } else { "s" });
                let text = with(text, self.now_empty(&filled));
                let failed = wanted - gone.len();
                let undo = move |model: &mut Self, cx: &mut Context<Self>| {
                    for picture in &gone {
                        model.save_picture(picture, cx);
                    }
                };
                if failed > 0 {
                    return self.show_some(text, failed, "Undo", cx, undo);
                }
                self.say_deleted(text, self.still_up(&up, "The last one"), Rc::new(undo), cx);
            }
        }
    }

    /// Says where they went, with Undo for the ones that weren't in it before.
    pub fn add_from_library(&mut self, ids: &[PictureID], to: &str, cx: &mut Context<Self>) {
        let Some(collection) = self.collection(to).cloned() else { return };
        let is_new = |id: &&PictureID| self.pictures.contains_key(*id) && !collection.pictures.contains(id);
        let new: Vec<PictureID> = ids.iter().filter(is_new).cloned().collect();
        let name = |id: &PictureID| self.picture(id).map(|picture| picture.name.clone());
        if new.is_empty() {
            let one = ids.first().filter(|_| ids.len() == 1).and_then(name);
            return self.show(already_in(one.as_deref(), &collection.name), cx);
        }
        let what = match &new[..] {
            [one] => name(one).unwrap_or_else(|| "a picture".to_owned()),
            many => format!("{} pictures", many.len()),
        };
        if !self.add(&new, to, None, cx) {
            return;
        }
        let ids: BTreeSet<PictureID> = new.into_iter().collect();
        self.show_with(format!("Added {what} to {}", collection.name), "Undo", cx, move |model, cx| {
            model.unlist(&ids, &collection.id, collection.single.as_ref(), cx);
        });
    }

    /// Looks for macOS's wallpapers again, after a download or after one was removed.
    pub fn mac_wallpapers_changed(&mut self, cx: &mut Context<Self>) {
        let mac = self.mac.clone();
        let looked = cx.background_executor().spawn(async move { drop(mac.scan(true)) });
        cx.spawn(async move |this, cx| {
            looked.await;
            this.update(cx, Self::photos_changed).ok();
        })
        .detach();
    }
}

/// `one` is the name of the only one.
pub(super) fn already_in(one: Option<&str>, collection: &str) -> String {
    match one {
        Some(one) => format!("{one} is already in {collection}"),
        None => format!("They are already in {collection}"),
    }
}

/// Every picture a collection has a use for.
pub fn members(collection: &WallpaperCollection) -> impl Iterator<Item = &PictureID> {
    let extra = collection.single.iter().chain(&collection.sun.picture).chain(collection.sun.swaps.values());
    collection.pictures.iter().chain(extra)
}

/// The light shows another picture than the main one, so there is something to put back.
pub fn is_swapped(collection: &WallpaperCollection, light: SunLight) -> bool {
    collection.sun.swaps.get(&light).is_some_and(|own| Some(own) != collection.sun_picture())
}

/// Every light has a picture of its own.
pub fn has_own_pictures(sun: &SunSetup) -> bool {
    SunLight::ALL.iter().all(|light| sun.swaps.contains_key(light))
}
