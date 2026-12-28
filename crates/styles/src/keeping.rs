//! The collection the new pictures go into. It is really there from the first click on.

use std::collections::{BTreeSet, HashMap, HashSet};

use freshcoat_kit::{CollectionID, Picture, PictureID, Recipe, Style};
use freshcoat_model::{Added, WallpaperModel};
use gpui::{App, Entity};

/// A picture of the wall, as it is kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub tile: u64,
    pub name: String,
    pub recipe: Recipe,
}

/// A collection the pictures went into.
struct Place {
    id: CollectionID,
    /// It was begun here, so it goes with its last picture.
    is_new: bool,
    /// What it is called when nobody gives it a name.
    begun: String,
}

#[derive(Default)]
pub struct Keeping {
    pub collection: Option<CollectionID>,
    /// All of them so far: Undo can bring back one from before.
    places: Vec<Place>,
    /// What somebody called it. That name it gets again when it comes back after its last picture went.
    given: Option<String>,
    /// What each tile was kept as. Several when it was taken out and in again: Undo can bring back any of them.
    made: HashMap<u64, Vec<Added>>,
    /// The pictures it had when the page opened.
    old: BTreeSet<PictureID>,
    /// Everything in it that is in the library, in order.
    inside: Vec<PictureID>,
    has: HashSet<PictureID>,
}

impl Keeping {
    /// "More in this style": into a collection that is there.
    pub fn of(id: &str, model: &WallpaperModel) -> Self {
        let place = Place { id: id.to_owned(), is_new: false, begun: String::new() };
        let mut own = Self { collection: Some(id.to_owned()), places: vec![place], ..Self::default() };
        own.renew(model);
        own.old = own.inside.iter().cloned().collect();
        own
    }

    /// The library changed: a click here, an Undo, or somebody else.
    pub fn renew(&mut self, model: &WallpaperModel) {
        let is_there = |id: &CollectionID| model.collection(id).is_some();
        if !self.collection.as_ref().is_some_and(is_there)
            && let Some(before) = self.places.iter().rev().find(|place| is_there(&place.id))
        {
            self.collection = Some(before.id.clone());
        }
        let own = self.collection.as_ref().and_then(|id| model.collection(id));
        self.inside = own.map_or_else(Vec::new, |own| own.pictures.iter().filter(|id| model.picture(id).is_some()).cloned().collect());
        self.has = self.inside.iter().cloned().collect();
        if let (Some(own), Some(place)) = (own, self.place().filter(|place| place.is_new)) {
            self.given = (own.name != place.begun).then(|| own.name.clone());
        }
    }

    fn place(&self) -> Option<&Place> {
        self.places.iter().find(|place| Some(&place.id) == self.collection.as_ref())
    }

    fn is_new(&self) -> bool {
        self.place().is_some_and(|place| place.is_new)
    }

    pub fn pictures<'a>(&self, model: &'a WallpaperModel) -> Vec<&'a Picture> {
        self.inside.iter().filter_map(|id| model.picture(id)).collect()
    }

    pub fn count(&self) -> usize {
        self.inside.len()
    }

    pub fn is_new_here(&self, id: &str) -> bool {
        !self.is_new() && !self.old.is_empty() && !self.old.contains(id)
    }

    pub fn has_old(&self) -> bool {
        self.old.iter().any(|id| self.has.contains(id))
    }

    pub fn is_empty(&self) -> bool {
        self.inside.is_empty()
    }

    /// Whether the picture a tile shows is in the collection. After a change of colour it may show another one.
    pub fn taken(&self, tile: u64, recipe: &Recipe) -> Option<&PictureID> {
        let all = self.made.get(&tile)?;
        all.iter().find(|made| self.has.contains(&made.id) && made.recipe == *recipe).map(|made| &made.id)
    }

    /// Adds them, all in one step. Which ones are in it now.
    pub fn add(&mut self, wanted: &[Wanted], name: &str, model: &Entity<WallpaperModel>, cx: &mut App) -> Vec<(u64, PictureID)> {
        if wanted.is_empty() {
            return Vec::new();
        }
        let was_there = self.collection.as_ref().is_some_and(|id| model.read(cx).collection(id).is_some());
        let made: Vec<(String, Recipe)> = wanted.iter().map(|wanted| (wanted.name.clone(), wanted.recipe.clone())).collect();
        let called = self.given.as_deref().unwrap_or(name);
        let done = model.update(cx, |model, cx| model.add_made(&made, self.collection.as_deref(), called, cx));
        let Some((collection, added)) = done else { return Vec::new() };
        if !was_there {
            let own = model.read(cx).collection(&collection).filter(|_| self.given.is_none());
            let begun = own.map_or_else(|| name.to_owned(), |own| own.name.clone());
            self.places.push(Place { id: collection.clone(), is_new: true, begun });
            self.collection = Some(collection);
        }
        let ids = wanted.iter().zip(&added).map(|(wanted, added)| (wanted.tile, added.id.clone())).collect();
        for (wanted, added) in wanted.iter().zip(added) {
            self.made.entry(wanted.tile).or_default().push(added);
        }
        self.renew(model.read(cx));
        ids
    }

    /// Takes them out again. The ones that were made here go as if they had never been there; one that was in the collection
    /// before stays in the library, and a notice offers it back.
    pub fn take_out(&mut self, ids: &[PictureID], model: &Entity<WallpaperModel>, cx: &mut App) {
        let Some(collection) = self.collection.clone() else { return };
        let (made, others): (Vec<&PictureID>, Vec<&PictureID>) =
            ids.iter().partition(|id| self.made.values().flatten().any(|made| made.id == **id));
        let made: Vec<Added> = self.made.values().flatten().filter(|own| made.contains(&&own.id)).cloned().collect();
        if !made.is_empty() {
            model.update(cx, |model, cx| model.take_made_out(&made, &collection, self.is_new(), cx));
        }
        for id in others {
            model.update(cx, |model, cx| model.take_out(id, &collection, cx));
        }
        self.renew(model.read(cx));
    }

    pub fn rename(&mut self, name: &str, model: &Entity<WallpaperModel>, cx: &mut App) {
        let (Some(id), false) = (self.collection.clone(), name.trim().is_empty()) else { return };
        model.update(cx, |model, cx| model.rename_collection(&id, name, cx));
    }
}

/// What a collection is called that begins with these styles.
pub fn name_for(picked: &[&Style]) -> String {
    match picked {
        [one] if one.id == "mix" => "My mix".to_owned(),
        [one, other] if other.id != "mix" => format!("{} and {}", one.name, other.name.to_lowercase()),
        [one, ..] => one.name.clone(),
        [] => "New collection".to_owned(),
    }
}
