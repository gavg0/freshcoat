use std::{collections::HashMap, rc::Rc};

use freshcoat_desktop::DefaultWallpaper;
use freshcoat_kit::{Date, PhotoBaseSource, Picture, PictureKind, Recipe, Shuffler, adding};
use gpui::Context;

use super::{
    PhotoInHand, WallpaperModel,
    history::{Part, never_there},
};

impl WallpaperModel {
    /// Keeps a picture in the library, and in a collection when one is given. Without a name it gets one of its own.
    /// When it couldn't be saved, that was said, and `picture` doesn't know its id.
    pub fn keep(&mut self, recipe: &Recipe, name: Option<&str>, collection: Option<&str>, cx: &mut Context<Self>) -> Picture {
        let photo = recipe.photo().and_then(|photo| match &photo.source {
            PhotoBaseSource::Mac(id) => Some(DefaultWallpaper::title_for(id)),
            source => self.photo_in_hand.as_ref().filter(|hand| hand.photo.source == *source).map(|hand| hand.name.clone()),
        });
        let name = name.map_or_else(|| Shuffler::name(recipe, photo.as_deref()), str::to_owned);
        let free = Self::free(&name, self.pictures.values().map(|picture| picture.name.as_str()));
        let picture = Picture::new(free, recipe.clone());
        self.save_picture(&picture, cx);
        if let Some(collection) = collection {
            self.add(std::slice::from_ref(&picture.id), collection, None, cx);
        }
        picture
    }

    /// A photo or a macOS wallpaper as it is. The same one is only in the library once.
    pub fn keep_photo(&mut self, photo: &PhotoInHand, cx: &mut Context<Self>) -> Picture {
        let there = self.newest().into_iter().find(|picture| {
            picture.recipe.photo().is_some_and(|own| own.source == photo.photo.source && picture.recipe == Recipe::plain(own.clone()))
        });
        if let Some(there) = there.cloned() {
            if let Some(collection) = &photo.collection {
                self.add(std::slice::from_ref(&there.id), collection, None, cx);
            }
            return there;
        }
        self.keep(&Recipe::plain(photo.photo.clone()), Some(&photo.name), photo.collection.as_deref(), cx)
    }

    /// Your own photos and videos, each one once, the one that came last in front. Named like the picture that shows it as it is.
    pub fn own_photos(&self) -> Vec<PhotoInHand> {
        let mut all: Vec<PhotoInHand> = Vec::new();
        let mut places = HashMap::new();
        for picture in self.newest().into_iter().rev() {
            let Some(photo) = picture.recipe.photo().filter(|photo| matches!(photo.source, PhotoBaseSource::File(_))) else { continue };
            match places.get(&photo.source) {
                Some(&at) if picture.recipe.is_plain_photo() => all[at] = PhotoInHand::new(photo.clone(), &picture.name),
                Some(_) => {}
                None if self.is_missing(&picture.recipe) => {}
                None => {
                    places.insert(photo.source.clone(), all.len());
                    all.push(PhotoInHand::new(photo.clone(), &picture.name));
                }
            }
        }
        all.reverse();
        all
    }

    pub fn has_own_photos(&self) -> bool {
        self.pictures.values().any(|picture| picture.kind() == PictureKind::Photo)
    }

    /// False when it couldn't be saved. Then that was said, and everything is as it was.
    pub fn save_picture(&mut self, picture: &Picture, cx: &mut Context<Self>) -> bool {
        let known = self.picture(&picture.id).map(|known| known.updated_at);
        let stored = self.folder.read::<Picture>(&self.folder.picture_file(&picture.id));
        let updated_at = Self::stamp([known, stored.as_ref().map(|stored| stored.updated_at)]);
        let copy = Picture { updated_at, ..picture.clone() };
        if let Err(error) = self.folder.save_picture(&copy) {
            self.show_problem(format!("{} couldn't be saved: {error}", picture.name), cx);
            return false;
        }
        let before = self.picture(&copy.id).cloned().or(stored).unwrap_or_else(|| never_there(&copy));
        self.note(Part::Picture(Box::new(before), Box::new(copy.clone())), cx);
        self.keeping_pace(cx, |model| {
            if copy.deleted_at.is_none() {
                model.deleted.pictures.remove(&copy.id);
                model.pictures.insert(copy.id.clone(), copy);
            } else {
                model.pictures.remove(&copy.id);
                model.deleted.pictures.insert(copy.id.clone(), copy);
            }
        });
        self.see_to_videos(cx);
        self.keep_last(cx);
        true
    }

    pub fn rename_picture(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        let (Some(name), Some(picture)) = (Self::clean(name), self.picture(id).cloned()) else { return };
        if name != picture.name {
            self.save_picture(&Picture { name, ..picture }, cx);
        }
    }

    /// The notice offers Undo.
    pub fn delete_picture(&mut self, picture: &Picture, cx: &mut Context<Self>) {
        let (filled, up) = (self.filled(), self.orphans());
        if !self.save_picture(&Self::gone_picture(picture), cx) {
            return;
        }
        let picture = picture.clone();
        let text = with(format!("Deleted {}", picture.name), self.now_empty(&filled));
        self.say_deleted(text, self.still_up(&up, "It"), Rc::new(move |model, cx| _ = model.save_picture(&picture, cx)), cx);
    }

    /// One that was only just kept, by the same key that kept it: no notice has to offer that once more.
    pub fn unkeep(&mut self, picture: &Picture, cx: &mut Context<Self>) -> bool {
        let worked = self.quietly(cx, |model, cx| model.throw_away(std::slice::from_ref(picture), cx));
        self.drop_spent_steps();
        worked
    }

    /// A change is always newer than what it changes, also when the clock was set back or the file came from another Mac.
    pub(super) fn stamp(known: [Option<Date>; 2]) -> Date {
        let newest = known.into_iter().flatten().max();
        newest.map_or_else(freshcoat_kit::now, |newest| freshcoat_kit::now().max(adding(newest, 0.002)))
    }
}

/// Two sentences, when there is a second one.
pub(super) fn with(text: String, more: Option<String>) -> String {
    more.map_or(text.clone(), |more| format!("{text}. {more}"))
}
