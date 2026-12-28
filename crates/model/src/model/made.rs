//! New pictures on their way into a collection, and out again as if they had never been there.

use std::collections::BTreeSet;

use freshcoat_kit::{CollectionID, IntervalSetup, Mode, Part, Picture, PictureID, Recipe, Showing, ShuffleOptions, WallpaperCollection};
use gpui::Context;

use super::WallpaperModel;

/// One that was added, as it was then.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub id: PictureID,
    pub name: String,
    pub recipe: Recipe,
}

/// One that was added, and what Shuffle learned from it. Nothing while the picture isn't there.
pub(super) struct Taught {
    id: PictureID,
    recipe: Recipe,
    parts: Option<Vec<Part>>,
}

impl WallpaperModel {
    /// Where new pictures change, until somebody says otherwise.
    const EVERY: i64 = 60;

    /// Keeps new pictures and puts them into a collection, or into a new one called `name`. All of it is one step. What
    /// couldn't be saved was said and isn't in the answer; None when nothing could.
    pub fn add_made(
        &mut self,
        made: &[(String, Recipe)],
        to: Option<&str>,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Option<(CollectionID, Vec<Added>)> {
        let mut added = Vec::new();
        for (name, recipe) in made {
            let free = Self::free(name, self.names_given());
            let picture = Picture::new(free, recipe.clone());
            // A full disk is said once.
            if !self.save_picture(&picture, cx) {
                break;
            }
            added.push(Added { id: picture.id, name: picture.name, recipe: picture.recipe });
        }
        let ids: Vec<PictureID> = added.iter().map(|added| added.id.clone()).collect();
        let into = (!ids.is_empty()).then(|| match to.filter(|to| self.collection(to).is_some()) {
            Some(to) => self.add(&ids, to, None, cx).then(|| to.to_owned()),
            None => {
                let name = Self::free(name, self.collections.iter().map(|collection| collection.name.as_str()));
                let interval = IntervalSetup { minutes: Self::EVERY, ..IntervalSetup::default() };
                let new =
                    WallpaperCollection { mode: Mode::Interval, dark_only: true, interval, ..WallpaperCollection::new(name, ids.clone()) };
                self.save_collection(&new, cx).then_some(new.id)
            }
        });
        let Some(into) = into.flatten() else {
            let new: Vec<Picture> = ids.iter().filter_map(|id| self.picture(id)).cloned().collect();
            self.throw_away(&new, cx);
            return None;
        };
        self.taught.extend(added.iter().map(|added| Taught { id: added.id.clone(), recipe: added.recipe.clone(), parts: None }));
        self.follow_taught(cx);
        Some((into, added))
    }

    /// Takes them out of the collection, and out of the library too when nobody has changed them or found another place for them
    /// since. `is_new`: the collection was begun with them and goes with its last one. One step, without a notice.
    pub fn take_made_out(&mut self, made: &[Added], from: &str, is_new: bool, cx: &mut Context<Self>) -> bool {
        let ids: BTreeSet<PictureID> = made.iter().map(|made| made.id.clone()).collect();
        let is_untouched = |picture: &Picture| {
            picture.counts_as_dark.is_none()
                && made.iter().any(|made| made.id == picture.id && made.name == picture.name && made.recipe == picture.recipe)
                && !self.is_used(&picture.id, Some(from))
        };
        let spare: Vec<Picture> = ids.iter().filter_map(|id| self.picture(id)).filter(|picture| is_untouched(picture)).cloned().collect();
        if let Some(stored) = self.collection(from).cloned() {
            // One that was deleted lately may come back into it.
            let is_empty = stored.pictures.iter().all(|id| ids.contains(id) || self.is_gone_for_good(id));
            let worked = if is_empty && is_new && !self.is_set(&Showing::Collection(from.to_owned())) {
                self.save_collection(&WallpaperCollection { deleted_at: Some(stored.created_at), ..stored }, cx)
            } else {
                self.unlist(&ids, from, None, cx)
            };
            if !worked {
                return false;
            }
        }
        let worked = self.throw_away(&spare, cx);
        self.follow_taught(cx);
        worked
    }

    /// Shuffle learns from what was added here, and forgets it again when that goes, with Undo too.
    pub(super) fn follow_taught(&mut self, cx: &mut Context<Self>) {
        let mut taste = self.taste().clone();
        for taught in &mut self.taught {
            match (self.pictures.contains_key(&taught.id), taught.parts.take()) {
                (true, None) => taught.parts = Some(taste.learn(&taught.recipe, &ShuffleOptions::default(), true)),
                (false, Some(parts)) => taste.unlearn(&parts, true),
                (_, parts) => taught.parts = parts,
            }
        }
        self.set_taste(&taste, cx);
    }
}
