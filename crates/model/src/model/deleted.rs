//! What was deleted in the last 30 days. It waits in the library with a date in its document, and its photo with it.

use std::collections::HashMap;

use freshcoat_kit::{Date, Picture, Recipe, WallpaperCollection, deleted::KEPT, deleted_now};
use gpui::Context;

use super::{WallpaperModel, history::never_there, photos::count};

/// Something that can come back.
#[derive(Clone, Debug, PartialEq)]
pub enum Gone {
    Picture(Picture),
    Collection(WallpaperCollection),
}

impl Gone {
    pub fn id(&self) -> &str {
        match self {
            Self::Picture(picture) => &picture.id,
            Self::Collection(collection) => &collection.id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Picture(picture) => &picture.name,
            Self::Collection(collection) => &collection.name,
        }
    }

    pub fn deleted_at(&self) -> Option<Date> {
        match self {
            Self::Picture(picture) => picture.deleted_at,
            Self::Collection(collection) => collection.deleted_at,
        }
    }

    /// How many more days it waits, never less than one.
    pub fn days_left(&self, now: Date) -> i64 {
        let since = self.deleted_at().map_or(0.0, |deleted| (now.as_millisecond() - deleted.as_millisecond()) as f64 / 1000.0);
        (((KEPT - since.max(0.0)) / 86_400.0).ceil() as i64).max(1)
    }
}

/// Everything deleted that still has a document, by id.
#[derive(Default)]
pub(super) struct Deleted {
    pub pictures: HashMap<String, Picture>,
    pub collections: HashMap<String, WallpaperCollection>,
}

impl WallpaperModel {
    /// The last one first.
    pub fn recently_deleted(&self) -> Vec<Gone> {
        let pictures = self.deleted.pictures.values().filter(|picture| picture.can_come_back(self.now)).cloned().map(Gone::Picture);
        let collections = self.deleted.collections.values().filter(|own| own.can_come_back(self.now)).cloned().map(Gone::Collection);
        let mut all: Vec<Gone> = pictures.chain(collections).collect();
        all.sort_by(|a, b| (b.deleted_at(), a.name(), a.id()).cmp(&(a.deleted_at(), b.name(), b.id())));
        all
    }

    /// What it looks like. For a collection the first of its pictures that is still there or can come back.
    pub fn look_of(&self, gone: &Gone) -> Option<&Recipe> {
        match gone {
            Gone::Picture(own) => self.deleted.pictures.get(&own.id).map(|own| &own.recipe),
            Gone::Collection(own) => {
                let known = |id: &String| self.pictures.get(id).or_else(|| self.deleted.pictures.get(id));
                let mut own = super::library::members(own).filter(|id| !self.is_gone_for_good(id));
                own.find_map(known).map(|picture| &picture.recipe)
            }
        }
    }

    /// Whether this picture was deleted and can't come back. Collections may still name it.
    pub fn is_gone_for_good(&self, id: &str) -> bool {
        self.deleted.pictures.get(id).is_some_and(|picture| !picture.can_come_back(self.now))
    }

    /// Puts these back where they were: a picture into the library and into every collection it was in.
    pub fn put_back_deleted(&mut self, ids: &[String], cx: &mut Context<Self>) {
        let wanted: Vec<Gone> = self.recently_deleted().into_iter().filter(|gone| ids.iter().any(|id| id == gone.id())).collect();
        let mut back = Vec::new();
        for gone in &wanted {
            let worked = match gone {
                Gone::Picture(picture) => self.save_picture(&Picture { deleted_at: None, ..picture.clone() }, cx),
                Gone::Collection(own) => self.save_collection(&WallpaperCollection { deleted_at: None, ..own.clone() }, cx),
            };
            if worked {
                back.push(gone);
            }
        }
        let text = match &back[..] {
            // What stood in the way was said.
            [] => return,
            [one] => format!("{} is back", one.name()),
            many => format!("{} are back", counted(many.iter().copied())),
        };
        let failed = wanted.len() - back.len();
        if failed > 0 {
            return self.show_problem(format!("{text}. {failed} more couldn't be saved"), cx);
        }
        self.show_step(text, cx);
    }

    /// These go where they can be put back from, without a word about it. False when one of them couldn't be saved: that was said.
    pub fn put_away(&mut self, ids: &[String], cx: &mut Context<Self>) -> bool {
        // A collection first, so that it isn't saved once more without the picture.
        let collections: Vec<_> = self.collections.iter().filter(|own| ids.contains(&own.id)).map(Self::gone_collection).collect();
        let pictures: Vec<_> = ids.iter().filter_map(|id| self.picture(id)).map(Self::gone_picture).collect();
        collections.iter().all(|own| self.save_collection(own, cx)) && pictures.iter().all(|own| self.save_picture(own, cx))
    }

    /// Now, and for good: their photos go too, unless something else shows them. False when one of them couldn't be changed.
    pub fn delete_for_good(&mut self, ids: &[String], cx: &mut Context<Self>) -> bool {
        let wanted: Vec<Gone> = self.recently_deleted().into_iter().filter(|gone| ids.iter().any(|id| id == gone.id())).collect();
        let (mut gone, mut worked) = (Vec::new(), true);
        self.quietly(cx, |model, cx| {
            for one in wanted {
                let done = match &one {
                    Gone::Picture(picture) => model.save_picture(&never_there(picture), cx),
                    Gone::Collection(own) => {
                        model.save_collection(&WallpaperCollection { deleted_at: Some(own.created_at), ..own.clone() }, cx)
                    }
                };
                worked &= done;
                gone.extend(done.then_some(one));
            }
        });
        if gone.is_empty() {
            return worked;
        }
        self.forget_steps_of(&gone.iter().map(|one| one.id().to_owned()).collect::<Vec<_>>());
        if self.is_bringing() {
            // It may be one of theirs. If not, it goes with the other photos nobody uses.
            self.say_gone(&gone, worked, cx);
            return worked;
        }
        let pictures: Vec<Picture> =
            gone.iter().filter_map(|one| if let Gone::Picture(own) = one { Some(own.clone()) } else { None }).collect();
        let (folder, now, kept) = (self.folder.clone(), self.now, self.recipes_in_use());
        let done = cx.background_executor().spawn(async move {
            folder.let_go_of_photos(&pictures, now, &kept.iter().collect::<Vec<&Recipe>>());
        });
        cx.spawn(async move |this, cx| {
            done.await;
            this.update(cx, Self::photos_changed).ok();
        })
        .detach();
        self.say_gone(&gone, worked, cx);
        worked
    }

    fn say_gone(&mut self, gone: &[Gone], worked: bool, cx: &mut Context<Self>) {
        if worked {
            let text = if let [one] = gone { one.name().to_owned() } else { counted(gone.iter()) };
            self.show(format!("{text} {} gone for good", if gone.len() == 1 { "is" } else { "are" }), cx);
        }
    }

    /// The same document with the date in it.
    pub(super) fn gone_picture(picture: &Picture) -> Picture {
        Picture { deleted_at: Some(deleted_now(picture.created_at)), ..picture.clone() }
    }

    pub(super) fn gone_collection(collection: &WallpaperCollection) -> WallpaperCollection {
        WallpaperCollection { deleted_at: Some(deleted_now(collection.created_at)), ..collection.clone() }
    }

    /// Which collections have something to show, before pictures are deleted. For `now_empty`.
    pub(super) fn filled(&self) -> Vec<String> {
        self.collections.iter().filter(|collection| self.has_something(collection)).map(|collection| collection.id.clone()).collect()
    }

    fn has_something(&self, collection: &WallpaperCollection) -> bool {
        super::library::members(collection).any(|id| self.pictures.contains_key(id))
    }

    /// "Posters is empty now", "12 collections are empty now". None when all of `filled` still have something.
    pub(super) fn now_empty(&self, filled: &[String]) -> Option<String> {
        let own = self.collections.iter().filter(|collection| filled.contains(&collection.id) && !self.has_something(collection));
        match &own.collect::<Vec<_>>()[..] {
            [] => None,
            [one] => Some(format!("{} is empty now", one.name)),
            many => Some(format!("{} collections are empty now", many.len())),
        }
    }
}

/// "3 pictures", "2 collections", "2 collections and 14 pictures"
pub(super) fn counted<'a>(gone: impl Iterator<Item = &'a Gone>) -> String {
    let (pictures, collections): (Vec<_>, Vec<_>) = gone.partition(|one| matches!(one, Gone::Picture(_)));
    match (pictures.len(), collections.len()) {
        (pictures, 0) => count(pictures, "picture"),
        (0, collections) => count(collections, "collection"),
        (pictures, collections) => format!("{} and {}", count(collections, "collection"), count(pictures, "picture")),
    }
}
