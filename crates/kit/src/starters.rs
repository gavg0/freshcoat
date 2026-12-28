use crate::{Date, collection::WallpaperCollection, folder::WallpaperFolder, picture::Picture};
use serde::Deserialize;
use std::{io, sync::LazyLock};

/// What the library starts with, so the page is never empty. The ids are fixed: one you delete stays deleted.
///
/// `starters.json` is in the exact form [`crate::json`] writes, which a test checks.
#[derive(Debug, Deserialize)]
pub struct Starters {
    pub(crate) pictures: Vec<Picture>,
    pub(crate) collections: Vec<WallpaperCollection>,
}

/// One collection and the pictures made for it.
#[derive(Clone, Copy, Debug)]
pub struct Batch {
    pub collection: &'static WallpaperCollection,
    pub pictures: &'static [Picture],
}

static ALL: LazyLock<Starters> =
    LazyLock::new(|| serde_json::from_str(include_str!("starters.json")).expect("starters.json is part of the program and tested"));

impl Starters {
    /// The day the pictures were picked. Older than anything you change.
    pub fn date() -> Date {
        Date::constant(1_798_000_000 - 86_400 * 14, 0)
    }

    pub fn pictures() -> &'static [Picture] {
        &ALL.pictures
    }

    pub fn collections() -> &'static [WallpaperCollection] {
        &ALL.collections
    }

    /// Every collection with its pictures, in the order of the wall. No picture is in two of them.
    pub fn batches() -> Vec<Batch> {
        let mut rest = Self::pictures();
        let split = |collection: &'static WallpaperCollection| {
            let (pictures, left) = rest.split_at(collection.pictures.len().min(rest.len()));
            rest = left;
            Batch { collection, pictures }
        };
        Self::collections().iter().map(split).collect()
    }

    /// Writes the ones that were never here. Returns whether anything was added.
    pub fn add(folder: &WallpaperFolder) -> io::Result<bool> {
        let mut added = false;
        for picture in Self::pictures().iter().filter(|picture| !folder.picture_file(&picture.id).exists()) {
            folder.save_picture(picture)?;
            added = true;
        }
        for collection in Self::collections().iter().filter(|collection| !folder.collection_file(&collection.id).exists()) {
            folder.save_collection(collection)?;
            added = true;
        }
        Ok(added)
    }
}
