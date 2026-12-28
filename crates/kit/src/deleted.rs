//! What was deleted lately can come back: the document stays with a date in it, and the photo with it.

use std::{collections::BTreeSet, fs};

use crate::{
    Date, adding,
    collection::WallpaperCollection,
    folder::{VIDEO, WallpaperFolder},
    photo_base::PhotoBaseSource,
    photos::{hash, photos_turn},
    picture::Picture,
};

/// Seconds something deleted can be brought back.
pub const KEPT: f64 = 30.0 * 86_400.0;

/// Whether something deleted then can still be brought back. Not when it was deleted the moment it was made: that is how
/// something looks that was never meant to be there, or that is gone for good.
pub fn can_come_back(created: Date, deleted: Option<Date>, now: Date) -> bool {
    deleted.is_some_and(|deleted| deleted > created && adding(deleted, KEPT) > now)
}

/// The date to delete something with, so it can come back. Clocks get set back, and files come from other Macs.
pub fn deleted_now(created: Date) -> Date {
    crate::now().max(adding(created, 1.0))
}

impl Picture {
    pub fn can_come_back(&self, now: Date) -> bool {
        can_come_back(self.created_at, self.deleted_at, now)
    }
}

impl WallpaperCollection {
    pub fn can_come_back(&self, now: Date) -> bool {
        can_come_back(self.created_at, self.deleted_at, now)
    }
}

impl WallpaperFolder {
    /// Deletes the photos of these pictures and their videos, unless something else still needs them. `also` as in `sweep_photos`.
    pub fn let_go_of_photos(&self, pictures: &[Picture], now: Date, also: &[&crate::Recipe]) {
        let _turn = photos_turn();
        let file = |picture: &Picture| match &picture.recipe.photo()?.source {
            PhotoBaseSource::File(name) => Some(name.clone()),
            PhotoBaseSource::Mac(_) => None,
        };
        let names: BTreeSet<String> = pictures.iter().filter_map(file).collect();
        let used = self.used_photos(&names, also, now);
        for name in names.iter().filter(|name| !used.iter().any(|used| hash(used) == hash(name))) {
            // Not a path from a document that came from elsewhere.
            if self.photo_file(name).is_some_and(|file| fs::remove_file(file).is_ok()) {
                let _ = fs::remove_file(self.photos().join(name).with_extension(VIDEO));
                self.forget_incoming(hash(name));
            }
        }
    }
}
