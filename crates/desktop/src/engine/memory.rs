//! What displays showed before Freshcoat. On disk before the desktop changes, so it survives a crash.

use std::{collections::BTreeMap, io, path::PathBuf};

use freshcoat_kit::WallpaperFolder;
use serde::{Deserialize, Serialize};

use crate::{spaces::file_name, world::DesktopImage};

/// What was there before a picture was only tried on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub display: String,
    /// The tried picture's file name.
    pub file: String,
    pub before: DesktopImage,
}

pub(crate) struct Borrowed {
    entries: Vec<Entry>,
    folder: WallpaperFolder,
}

impl Borrowed {
    const MOST: usize = 40;

    pub fn new(folder: &WallpaperFolder) -> Self {
        Self { entries: folder.read(&Self::file(folder)).unwrap_or_default(), folder: folder.clone() }
    }

    fn file(folder: &WallpaperFolder) -> PathBuf {
        folder.desktop().join("before.json")
    }

    /// The names of the pictures that may be put back. Some are drawings of Freshcoat's.
    pub fn names(&self) -> impl Iterator<Item = String> + '_ {
        self.entries.iter().map(|entry| file_name(&entry.before.file))
    }

    pub fn entry(&self, display: &str, showing: &DesktopImage) -> Option<&Entry> {
        let name = file_name(&showing.file);
        self.entries.iter().rfind(|entry| entry.display == display && entry.file == name)
    }

    pub fn add(&mut self, entry: Entry) -> io::Result<()> {
        if self.entries.contains(&entry) {
            return Ok(());
        }
        let mut next: Vec<_> = self.entries.iter().filter(|old| old.display != entry.display || old.file != entry.file).cloned().collect();
        next.push(entry);
        next.drain(..next.len().saturating_sub(Self::MOST));
        self.folder.write(&next, &Self::file(&self.folder))?;
        self.entries = next;
        Ok(())
    }

    /// Set for real now: there is nothing to put back.
    pub fn forget(&mut self, display: &str, name: &str) {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.display != display || entry.file != name);
        if self.entries.len() != before {
            // Kept on disk it is only tried again after the next start, and then nothing shows that file any more.
            self.folder.write(&self.entries, &Self::file(&self.folder)).ok();
        }
    }
}

/// Your own wallpaper on each display from before Freshcoat set one.
pub(crate) struct Own {
    images: BTreeMap<String, DesktopImage>,
    folder: WallpaperFolder,
}

impl Own {
    pub fn new(folder: &WallpaperFolder) -> Self {
        Self { images: folder.read(&Self::file(folder)).unwrap_or_default(), folder: folder.clone() }
    }

    fn file(folder: &WallpaperFolder) -> PathBuf {
        folder.root.join("own-wallpapers.json")
    }

    pub fn images(&self) -> &BTreeMap<String, DesktopImage> {
        &self.images
    }

    pub fn remember(&mut self, display: &str, image: &DesktopImage) {
        if self.images.insert(display.to_owned(), image.clone()).as_ref() != Some(image) {
            self.save();
        }
    }

    pub fn forget(&mut self, display: &str) {
        if self.images.remove(display).is_some() {
            self.save();
        }
    }

    /// Without it the desktop changes all the same: this is a favour, not a promise the page makes.
    fn save(&self) {
        self.folder.write(&self.images, &Self::file(&self.folder)).ok();
    }
}
