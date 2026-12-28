//! What goes from the wall into the library, and out again.

use std::collections::BTreeSet;

use freshcoat_kit::{CollectionID, Picture, PictureID, Recipe, Shuffler};
use freshcoat_model::{PhotoInHand, TryThis, WallpaperModel};
use gpui::{App, Entity};

use crate::{ShuffleWall, WallGrid, WallTile, wall::Kept};

pub(crate) fn has(model: &WallpaperModel, collection: Option<&CollectionID>, id: &str) -> Option<bool> {
    Some(model.collection(collection?)?.pictures.iter().any(|there| there == id))
}

impl ShuffleWall {
    /// What is in the tray, oldest first. Deleted pictures are gone from it and come back with Undo.
    pub fn kept<'a>(&self, model: &'a WallpaperModel) -> Vec<&'a Picture> {
        self.tray.iter().filter_map(|kept| model.picture(&kept.id)).collect()
    }

    /// What the library calls a tile: "Lone Tree, engraving" instead of "Engraved".
    pub fn library_name(&self, tile: &WallTile) -> String {
        match &self.photo {
            Some(photo) if tile.recipe == Recipe::plain(photo.photo.clone()) => photo.name.clone(),
            Some(photo) => Shuffler::name(&tile.recipe, Some(&photo.name)),
            None => tile.name.to_string(),
        }
    }

    /// The library picture a tile was kept as.
    pub fn picture<'a>(&self, tile: &WallTile, model: &'a WallpaperModel) -> Option<&'a Picture> {
        model.picture(self.kept_tiles.get(&tile.id)?)
    }

    /// The same, also for one that was kept somewhere else. One the chosen collection doesn't have can still be kept there.
    pub fn in_library<'a>(&self, tile: &WallTile, model: &'a WallpaperModel) -> Option<&'a Picture> {
        let is_there = |there: &&Picture| self.collection.is_none() || has(model, self.collection.as_ref(), &there.id) == Some(true);
        self.picture(tile, model).or_else(|| model.picture_like(&tile.recipe).filter(is_there))
    }

    /// A tile, with the rest of its wall to flip through.
    pub fn to_try(&self, tile: &WallTile, model: &WallpaperModel) -> TryThis {
        let kept = self.picture(tile, model);
        TryThis {
            recipe: tile.recipe.clone(),
            name: kept.map_or_else(|| tile.name.to_string(), |kept| kept.name.clone()),
            picture: kept.map(|kept| kept.id.clone()),
            others: self.beside().filter(|other| other.id != tile.id).map(|other| (other.name.to_string(), other.recipe.clone())).collect(),
        }
    }

    /// The rest of a wall. One by one that is what comes next, then the last ones.
    fn beside(&self) -> Box<dyn Iterator<Item = &WallTile> + '_> {
        if !self.is_single {
            return Box::new(self.tiles().iter());
        }
        let gone = self.sheets[..self.index.min(self.sheets.len())].iter().rev().filter_map(|sheet| sheet.tiles.first());
        Box::new(self.coming().chain(gone).take(WallGrid::COUNT))
    }

    /// When it couldn't be saved, that was said, and the tile isn't marked. A new picture that only its collection couldn't
    /// take is in the library, so it is in the tray too.
    pub fn keep(&mut self, tile: &WallTile, model: &Entity<WallpaperModel>, cx: &mut App) {
        if self.picture(tile, model.read(cx)).is_some() {
            return;
        }
        let into = self.collection.clone();
        let members = into.as_ref().and_then(|id| model.read(cx).collection(id)).map(|collection| collection.pictures.clone());
        let plain = self.photo.as_ref().and_then(|photo| {
            let own = tile.recipe.photo().unwrap_or(&photo.photo).clone();
            let is_plain = tile.recipe == Recipe::plain(own.clone());
            is_plain.then(|| PhotoInHand { photo: own, name: photo.name.clone(), collection: into.clone() })
        });
        let (id, was_there) = model.update(cx, |model, cx| {
            if let Some(photo) = plain {
                let before: BTreeSet<PictureID> = model.pictures().keys().cloned().collect();
                let id = model.keep_photo(&photo, cx).id;
                let was_there = before.contains(&id);
                return (id, was_there);
            }
            if let Some(there) = model.picture_like(&tile.recipe).map(|there| there.id.clone()) {
                if let Some(into) = &into {
                    model.add(std::slice::from_ref(&there), into, None, cx);
                }
                return (there, true);
            }
            (model.keep(&tile.recipe, None, into.as_deref(), cx).id, false)
        });
        let there = has(model.read(cx), into.as_ref(), &id);
        if model.read(cx).picture(&id).is_none() || was_there && there == Some(false) {
            return;
        }
        self.kept_tiles.insert(tile.id, id.clone());
        let has_joined = there == Some(true) && members.is_some_and(|members| !members.contains(&id));
        let joined: Vec<CollectionID> = into.filter(|_| has_joined).into_iter().collect();
        let name = model.read(cx).picture(&id).map_or_else(String::new, |picture| picture.name.clone());
        // One that was made here stays that, also when the same picture is kept once more.
        let earlier = self.tray.iter().position(|kept| kept.id == id).map(|at| self.tray.remove(at));
        self.tray.push(match earlier {
            Some(kept) => Kept { joined: [kept.joined, joined].concat(), ..kept },
            None => Kept { id, was_there, joined, name },
        });
        model.update(cx, |model, cx| model.know_tip("shuffle/keep", cx));
    }

    /// Out of the tray and, when it was made here, out of the library.
    pub fn take_out(&mut self, id: &str, model: &Entity<WallpaperModel>, cx: &mut App) {
        let Some(entry) = self.tray.iter().find(|kept| kept.id == id).cloned() else { return };
        let Some(picture) = model.read(cx).picture(id).cloned() else { return };
        if !entry.was_there {
            return model.update(cx, |model, cx| model.delete_picture(&picture, cx));
        }
        let only = BTreeSet::from([id.to_owned()]);
        if !model.update(cx, |model, cx| entry.joined.iter().all(|from| model.unlist(&only, from, None, cx))) {
            return;
        }
        self.tray.retain(|kept| kept.id != id);
        self.kept_tiles.retain(|_, kept| kept != id);
    }

    /// As if it had never been kept. One that was changed, named or given a place since then goes with a notice that can bring
    /// it back.
    pub fn unkeep(&mut self, tile: &WallTile, model: &Entity<WallpaperModel>, cx: &mut App) {
        let Some(id) = self.kept_tiles.get(&tile.id).cloned() else { return };
        if self.kept_tiles.iter().any(|(other, kept)| *kept == id && *other != tile.id) {
            self.kept_tiles.remove(&tile.id);
            return;
        }
        let entry = self.tray.iter().find(|kept| kept.id == id && !kept.was_there);
        let is_untouched = |picture: &&Picture| {
            entry.is_some_and(|entry| entry.name == picture.name)
                && picture.recipe == tile.recipe
                && !model.read(cx).is_used(&id, entry.and_then(|entry| entry.joined.last()).map(String::as_str))
        };
        let picture = model.read(cx).picture(&id).filter(is_untouched).cloned();
        let Some(picture) = picture else { return self.take_out(&id, model, cx) };
        if model.update(cx, |model, cx| model.unkeep(&picture, cx)) {
            self.tray.retain(|kept| kept.id != id);
            self.kept_tiles.retain(|_, kept| *kept != id);
        }
    }
}
