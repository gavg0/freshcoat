mod bundle;
mod dark;
mod film;
mod folder;
mod keeping;
mod movie;
mod recipe;
mod reference;
mod schedule;
mod starters;
mod videos;

use freshcoat_kit::{Date, WallpaperFolder};
use std::{ops::Deref, path::Path};

/// A library of its own that goes when the test is over.
pub struct Lab(WallpaperFolder);

impl Lab {
    pub fn open() -> Self {
        let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/lab/kit").join(freshcoat_kit::new_id());
        std::fs::create_dir_all(&place).unwrap();
        Self(WallpaperFolder::new(place))
    }
}

impl Deref for Lab {
    type Target = WallpaperFolder;
    fn deref(&self) -> &WallpaperFolder {
        &self.0
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub fn date(text: &str) -> Date {
    text.parse().unwrap()
}
