use crate::{Starters, collection::WallpaperCollection, folder::WallpaperFolder, picture::Picture};
use std::{io, sync::LazyLock};

/// The library Freshcoat 0.3 began with. Tests and labs work on it, so what a new library begins with can change without them.
/// Libraries from then still hold these pictures.
pub struct Samples;

static ALL: LazyLock<Starters> =
    LazyLock::new(|| serde_json::from_str(include_str!("samples.json")).expect("samples.json is part of the program"));

impl Samples {
    pub fn pictures() -> &'static [Picture] {
        &ALL.pictures
    }

    pub fn collections() -> &'static [WallpaperCollection] {
        &ALL.collections
    }

    /// Fills a folder with them alone: today's starters count as deleted there, so they don't come along. What is there stays.
    pub fn add(folder: &WallpaperFolder) -> io::Result<()> {
        let later = Starters::pictures().iter().map(|picture| Picture { deleted_at: Some(picture.created_at), ..picture.clone() });
        for picture in Self::pictures().iter().cloned().chain(later) {
            if !folder.picture_file(&picture.id).exists() {
                folder.save_picture(&picture)?;
            }
        }
        let later = Starters::collections()
            .iter()
            .map(|collection| WallpaperCollection { deleted_at: Some(collection.created_at), ..collection.clone() });
        for collection in Self::collections().iter().cloned().chain(later) {
            if !folder.collection_file(&collection.id).exists() {
                folder.save_collection(&collection)?;
            }
        }
        Ok(())
    }
}
