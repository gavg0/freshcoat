use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

use freshcoat_kit::{Mode, PictureID, WallpaperCollection};
use gpui::Context;

use super::{WallpaperModel, history::Part};

impl WallpaperModel {
    /// False when it couldn't be saved. Then that was said, and everything is as it was.
    pub fn save_collection(&mut self, collection: &WallpaperCollection, cx: &mut Context<Self>) -> bool {
        let mut copy = self.keeping_absent(collection);
        let known = self.collection(&copy.id).map(|known| known.updated_at);
        let stored = self.folder.read::<WallpaperCollection>(&self.folder.collection_file(&copy.id));
        copy.updated_at = Self::stamp([known, stored.as_ref().map(|stored| stored.updated_at)]);
        if let Err(error) = self.folder.save_collection(&copy) {
            self.show_problem(format!("{} couldn't be saved: {error}", collection.name), cx);
            return false;
        }
        self.follow_adjusted(&copy, cx);
        let never = || WallpaperCollection { deleted_at: Some(copy.created_at), ..copy.clone() };
        let before = self.collection(&copy.id).cloned().or(stored).unwrap_or_else(never);
        self.note(Part::Collection(Box::new(before), Box::new(copy.clone())), cx);
        self.keeping_pace(cx, |model| {
            model.collections.retain(|known| known.id != copy.id);
            if copy.deleted_at.is_none() {
                model.deleted.collections.remove(&copy.id);
                model.collections.push(copy);
                model.collections.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
            } else {
                model.deleted.collections.insert(copy.id.clone(), copy);
            }
        });
        true
    }

    /// Undo for one picture that was taken out: back at its place, with what it was used for. Later changes stay.
    pub fn restore(&mut self, id: &str, old: &WallpaperCollection, cx: &mut Context<Self>) {
        let Some(mut copy) = self.collection(&old.id).cloned().filter(|_| old.pictures.iter().any(|other| other == id)) else { return };
        put_back(&mut copy, old, |other| other == id);
        self.save_collection(&copy, cx);
    }

    /// Pages change a collection without the pictures they can't show: deleted ones that Undo may bring back. What was
    /// stored about those stays.
    fn keeping_absent(&self, collection: &WallpaperCollection) -> WallpaperCollection {
        let mut copy = collection.clone();
        if let Some(stored) = self.collection(&collection.id) {
            put_back(&mut copy, stored, |id| !self.pictures.contains_key(id) && !self.is_gone_for_good(id));
        }
        copy
    }

    /// New ones show only their dark pictures in dark mode, until you switch that off. When it couldn't be saved, that was
    /// said, and `collection` doesn't know its id.
    pub fn new_collection(&mut self, name: &str, mut pictures: Vec<PictureID>, mode: Mode, cx: &mut Context<Self>) -> WallpaperCollection {
        pictures.retain(|id| self.pictures.contains_key(id));
        let name = Self::free(name, self.collections.iter().map(|collection| collection.name.as_str()));
        let made = WallpaperCollection { mode, dark_only: true, ..WallpaperCollection::new(name, pictures) };
        self.save_collection(&made, cx);
        made
    }

    /// "Slow Halo copy" with the same pictures and every mode's setup.
    pub fn duplicate(&mut self, collection: &WallpaperCollection, cx: &mut Context<Self>) -> WallpaperCollection {
        let name = Self::free(&format!("{} copy", collection.name), self.collections.iter().map(|collection| collection.name.as_str()));
        let WallpaperCollection { id, created_at, updated_at, .. } = WallpaperCollection::new("", []);
        let copy =
            WallpaperCollection { id, name, created_at, updated_at, deleted_at: None, stand_ins: BTreeMap::new(), ..collection.clone() };
        self.save_collection(&copy, cx);
        copy
    }

    pub fn rename_collection(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        let (Some(name), Some(collection)) = (Self::clean(name), self.collection(id).cloned()) else { return };
        if name != collection.name {
            self.save_collection(&WallpaperCollection { name, ..collection }, cx);
        }
    }

    /// Adds pictures that aren't in it yet, at `index` or at the end. Whether all of them are in it now: one that isn't in the
    /// library, because it couldn't be saved, stays out.
    pub fn add(&mut self, ids: &[PictureID], to: &str, index: Option<usize>, cx: &mut Context<Self>) -> bool {
        let Some(mut copy) = self.collection(to).cloned() else { return false };
        let mut new: Vec<PictureID> = Vec::new();
        for id in ids.iter().filter(|id| self.pictures.contains_key(*id) && !copy.pictures.contains(id)) {
            if !new.contains(id) {
                new.push(id.clone());
            }
        }
        if !new.is_empty() {
            let at = index.unwrap_or(copy.pictures.len()).min(copy.pictures.len());
            copy.pictures.splice(at..at, new);
            if !self.save_collection(&copy, cx) {
                return false;
            }
        }
        ids.iter().all(|id| copy.pictures.contains(id))
    }

    /// Takes a picture out, with everything the collection used it for.
    pub fn remove(&mut self, id: &str, from: &str, cx: &mut Context<Self>) {
        self.remove_it(id, from, cx);
    }

    /// `remove`, for a caller with something to say about it. False when it couldn't be saved.
    pub(super) fn remove_it(&mut self, id: &str, from: &str, cx: &mut Context<Self>) -> bool {
        let Some(mut copy) = self.collection(from).cloned() else { return false };
        let is_it = |other: &PictureID| other == id;
        copy.pictures.retain(|other| !is_it(other));
        copy.sun.swaps.retain(|_, swapped| !is_it(swapped));
        copy.single = copy.single.filter(|single| !is_it(single));
        copy.sun.picture = copy.sun.picture.filter(|picture| !is_it(picture));
        copy.focus.retain(|rule| !is_it(&rule.picture));
        self.save_collection(&copy, cx)
    }

    /// Undo for `add`. Unlike `remove`, a light that uses one of them keeps it, and so does Single when it did `before`.
    /// False when that couldn't be saved.
    pub fn unlist(&mut self, ids: &BTreeSet<PictureID>, from: &str, before: Option<&PictureID>, cx: &mut Context<Self>) -> bool {
        let Some(stored) = self.collection(from) else { return true };
        let mut copy = stored.clone();
        copy.pictures.retain(|id| !ids.contains(id));
        copy.single = copy.single.filter(|single| Some(single) == before || !ids.contains(single));
        copy == *stored || self.save_collection(&copy, cx)
    }

    /// The pictures stay in the library. The notice offers Undo.
    pub fn delete_collection(&mut self, id: &str, cx: &mut Context<Self>) {
        // The stored one, not a page's: that leaves out pictures it can't show.
        let Some(whole) = self.collection(id).cloned() else { return };
        let up = self.orphans();
        if !self.save_collection(&Self::gone_collection(&whole), cx) {
            return;
        }
        let up = self.still_up(&up, "Its last picture");
        let kept = if up.is_none() { ". Its pictures are still in the library." } else { "" };
        let text = format!("Deleted {}{kept}", whole.name);
        self.say_deleted(text, up, Rc::new(move |model, cx| _ = model.save_collection(&whole, cx)), cx);
    }
}

/// Everything `old` says about the pictures `is_it` names comes back into `copy`, where nothing took its place.
fn put_back(copy: &mut WallpaperCollection, old: &WallpaperCollection, is_it: impl Fn(&PictureID) -> bool) {
    for (index, id) in old.pictures.iter().enumerate().filter(|(_, id)| is_it(id)) {
        if copy.pictures.contains(id) {
            continue;
        }
        let before = old.pictures[..index].iter().rev().find_map(|before| copy.pictures.iter().position(|other| other == before));
        copy.pictures.insert(before.map_or(0, |before| before + 1), id.clone());
    }
    for (light, id) in old.sun.swaps.iter().filter(|(_, id)| is_it(id)) {
        copy.sun.swaps.entry(*light).or_insert_with(|| id.clone());
    }
    if copy.single.is_none() {
        copy.single = old.single.clone().filter(&is_it);
    }
    if copy.sun.picture.is_none() {
        copy.sun.picture = old.sun.picture.clone().filter(&is_it);
    }
    for rule in old.focus.iter().filter(|rule| is_it(&rule.picture)) {
        if !copy.focus.iter().any(|other| other.focus == rule.focus) {
            copy.focus.push(rule.clone());
        }
    }
}
