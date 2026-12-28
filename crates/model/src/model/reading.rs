use freshcoat_desktop::TryOnProblem;
use freshcoat_kit::{
    DisplayInfo, Mode, Now, Picture, PictureKind, PictureSlot, PixelSize, Place, Recipe, Rect, Running, Schedule, Showing, SunLight,
    WallpaperCollection,
};
use freshcoat_render::{Hues, MacAccent, PhotoSource};

use super::WallpaperModel;

impl WallpaperModel {
    pub fn place(&self) -> &Place {
        self.state.place.as_ref().unwrap_or(&self.city)
    }

    pub fn schedule(&self) -> Schedule {
        Schedule::new(self.place().clone(), self.zone.clone())
    }

    /// The display the pages are built around: the main one, or the usual shape while none is connected.
    pub fn main_display(&self) -> DisplayInfo {
        let main = self.displays.iter().find(|display| display.is_main).or(self.displays.first());
        main.cloned().unwrap_or_else(|| DisplayInfo {
            is_built_in: true,
            has_notch: true,
            is_main: true,
            ..DisplayInfo::new("none", "MacBook Pro", PixelSize::new(3456, 2234), Rect::new(0.0, 0.0, 1728.0, 1117.0))
        })
    }

    pub fn picture(&self, id: &str) -> Option<&Picture> {
        self.pictures.get(id)
    }

    pub fn collection(&self, id: &str) -> Option<&WallpaperCollection> {
        self.collections.iter().find(|collection| collection.id == id)
    }

    /// The collection with pictures that no longer exist left out. What the schedule and the pages count with.
    pub fn usable(&self, collection: &WallpaperCollection) -> WallpaperCollection {
        let is_there = |id: &String| self.pictures.contains_key(id);
        let mut copy = collection.clone();
        copy.pictures.retain(is_there);
        copy.sun.swaps.retain(|_, id| is_there(id));
        copy.single = copy.single.filter(is_there);
        copy.sun.picture = copy.sun.picture.filter(is_there);
        copy
    }

    /// The collection as it runs on the desktop now: `usable`, and in dark mode only its dark pictures if you want that.
    /// For showing what is on and what comes next. Never save it: pictures are missing from it.
    pub fn on_desktop(&self, collection: &WallpaperCollection) -> WallpaperCollection {
        let usable = self.usable(collection);
        if self.is_dark { usable.in_dark(|slot| self.slot_is_dark(slot) == Some(true)) } else { usable }
    }

    /// The recipe to draw for a slot, in its light.
    pub fn recipe(&self, slot: &PictureSlot) -> Option<Recipe> {
        let recipe = &self.picture(&slot.picture)?.recipe;
        Some(if slot.light.is_some() { recipe.lit(slot.light) } else { recipe.clone() })
    }

    /// Whether the photo in it isn't on this Mac any more.
    pub fn is_missing(&self, recipe: &Recipe) -> bool {
        recipe.photo().is_some_and(|photo| self.cache().shelf.file(&photo.source).is_none())
    }

    /// What runs on a display (None: the main one).
    pub fn running(&self, on: Option<&str>) -> Option<&Running> {
        match on {
            Some(display) => self.state.running(display),
            None => self.state.running(&self.main_display().id),
        }
    }

    pub fn collection_showing(&self, on: Option<&str>) -> Option<&WallpaperCollection> {
        match &self.running(on)?.showing {
            Showing::Collection(id) => self.collection(id),
            Showing::Picture(_) => None,
        }
    }

    /// What a display shows at this moment, until when and what follows.
    pub fn showing(&self, on: Option<&str>) -> Option<Now> {
        self.now_of(self.running(on)?)
    }

    /// The same for anything that could run.
    pub fn now_of(&self, running: &Running) -> Option<Now> {
        let collection = match &running.showing {
            Showing::Collection(id) => Some(self.on_desktop(self.collection(id)?)),
            Showing::Picture(id) => {
                self.picture(id)?;
                None
            }
        };
        self.schedule().now(running, collection.as_ref(), self.now, None)
    }

    /// "Slow Halo": the collection's name, or the picture's when only a picture is set.
    pub fn title_of(&self, showing: &Showing) -> Option<&str> {
        match showing {
            Showing::Collection(id) => Some(&self.collection(id)?.name),
            Showing::Picture(id) => Some(&self.picture(id)?.name),
        }
    }

    pub fn is_showing(&self, showing: &Showing) -> bool {
        let shows = |running: Option<&Running>| running.is_some_and(|running| running.showing == *showing);
        if self.state.separate {
            self.displays.iter().any(|display| shows(self.running(Some(&display.id))))
        } else {
            shows(self.state.shared.as_ref())
        }
    }

    /// It is on a desktop, also on one that isn't connected.
    pub fn is_set(&self, showing: &Showing) -> bool {
        let away = || self.state.displays.values().filter_map(|away| away.running.as_ref()).any(|running| running.showing == *showing);
        self.is_showing(showing) || self.state.separate && away()
    }

    /// Names of pictures, also of those that were deleted lately and may come back.
    pub fn names_given(&self) -> impl Iterator<Item = &str> {
        let deleted = self.deleted.pictures.values().filter(|picture| picture.can_come_back(self.now));
        self.pictures.values().chain(deleted).map(|picture| picture.name.as_str())
    }

    /// Somebody has found a place for it: a collection besides `but` has it, or it is on a desktop.
    pub fn is_used(&self, picture: &str, but: Option<&str>) -> bool {
        let has = |collection: &WallpaperCollection| {
            let sun = &collection.sun;
            let others = sun.swaps.values().chain(&sun.picture).chain(&collection.single);
            collection.pictures.iter().chain(others).any(|there| there == picture)
        };
        self.collections.iter().filter(|collection| Some(collection.id.as_str()) != but).any(has)
            || self.is_set(&Showing::Picture(picture.to_owned()))
    }

    /// The pictures a collection's strip shows, in order: six lights for the sun, one for single.
    pub fn strip(&self, collection: &WallpaperCollection) -> Vec<PictureSlot> {
        let collection = self.usable(collection);
        match collection.mode {
            Mode::Sun => SunLight::ALL.into_iter().filter_map(|light| collection.sun_slot(light)).collect(),
            Mode::Single => collection.single.or(collection.pictures.into_iter().next()).map(PictureSlot::new).into_iter().collect(),
            Mode::Interval => collection.pictures.into_iter().map(PictureSlot::new).collect(),
        }
    }

    /// Every picture, the newest first.
    pub fn newest(&self) -> Vec<&Picture> {
        let mut all: Vec<_> = self.pictures.values().collect();
        all.sort_by(|a, b| (b.created_at, &b.name, &b.id).cmp(&(a.created_at, &a.name, &a.id)));
        all
    }

    pub fn pictures_of(&self, kind: PictureKind) -> Vec<&Picture> {
        self.newest().into_iter().filter(|picture| picture.kind() == kind).collect()
    }

    /// The accent that would fit what the main display shows, when it isn't the one macOS has, doesn't follow by itself
    /// and wasn't dismissed for this picture.
    pub fn accent_suggestion(&self) -> Option<MacAccent> {
        if self.accent_follows() {
            return None;
        }
        let slot = self.showing(None)?.slot;
        let fitting = self.accent_fitting(&slot).filter(|_| !self.settings.dismissed_accents.contains(&slot.picture))?;
        (Some(fitting) != self.accent).then_some(fitting)
    }

    /// None: not measured yet.
    pub fn accent_fitting(&self, slot: &PictureSlot) -> Option<MacAccent> {
        Some(self.tones.get(slot)?.value?.accent)
    }

    /// The colours to find a picture by. None: not measured yet.
    pub fn hues(&self, slot: &PictureSlot) -> Option<Hues> {
        let tone = self.tones.get(slot)?.value?;
        Some(tone.hues.unwrap_or_else(|| Hues::from_iter([tone.accent])))
    }

    /// Why a picture can't be tried on a display (None: any of them) now. Ask before windows are hidden for it.
    pub fn try_on_problem(&self, on: Option<&str>) -> Option<TryOnProblem> {
        let mut asked = self.displays.iter().filter(|display| on.is_none_or(|on| on == display.id));
        asked.find_map(|display| self.driver.try_on_problem(&display.id))
    }

    /// When a picture is new here: its place among names like "Slow Halo 2".
    pub(super) fn free<'a>(name: &str, taken: impl Iterator<Item = &'a str>) -> String {
        let taken: std::collections::HashSet<&str> = taken.collect();
        if !taken.contains(name) {
            return name.to_owned();
        }
        (2..).map(|number| format!("{name} {number}")).find(|name| !taken.contains(name.as_str())).unwrap_or_default()
    }

    /// Without spaces around it and not too long. None when nothing is left.
    pub(super) fn clean(name: &str) -> Option<String> {
        let name = name.trim();
        (!name.is_empty()).then(|| name.chars().take(60).collect())
    }
}
