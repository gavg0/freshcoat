//! `live/scene.json`: what every display shows. Freshcoat writes it, and the extension reads it. Of the keys it doesn't know the
//! extension takes no notice; they let Freshcoat know after a restart what is up.

use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
};

use freshcoat_kit::{PixelSize, Recipe, WallpaperFolder};
use serde::{Deserialize, Serialize};

use crate::spaces::file_name;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub still: PathBuf,
    /// None while it isn't made yet, and for a picture that stands still.
    #[serde(rename = "loop", default)]
    pub film: Option<PathBuf>,
    /// The part of the film that is seen: x, y, width and height as shares. None fills the display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<Recipe>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<PixelSize>,
    /// When the display was last connected, in seconds since 1970.
    #[serde(default)]
    pub seen: f64,
}

impl Entry {
    pub fn of(still: &Path) -> Self {
        Self { still: still.to_owned(), film: None, crop: None, recipe: None, size: None, seen: 0.0 }
    }

    pub fn name(&self) -> String {
        file_name(&self.still)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Scene {
    pub version: u32,
    #[serde(default)]
    pub revision: u16,
    #[serde(default)]
    pub displays: BTreeMap<String, Entry>,
    /// For previews and displays that aren't listed: what the main display shows, or another one.
    #[serde(default)]
    pub other: Option<Entry>,
}

impl Default for Scene {
    fn default() -> Self {
        Self { version: 1, revision: 0, displays: BTreeMap::new(), other: None }
    }
}

impl Scene {
    /// A display that hasn't been here for this long is forgotten, with its picture.
    const FORGOTTEN: f64 = 60.0 * 86_400.0;

    pub fn file(folder: &WallpaperFolder) -> PathBuf {
        folder.root.join("live/scene.json")
    }

    pub fn load(folder: &WallpaperFolder) -> Option<Self> {
        folder.read(&Self::file(folder)).filter(|scene: &Self| scene.version == 1)
    }

    pub fn save(&self, folder: &WallpaperFolder) -> std::io::Result<()> {
        folder.write(self, &Self::file(folder))
    }

    /// What the extension shows on a display.
    pub fn on(&self, display: &str) -> Option<&Entry> {
        self.displays.get(display).or(self.other.as_ref())
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.displays.values().chain(&self.other)
    }

    /// Whether the extension would show the same.
    pub fn looks_like(&self, other: &Self) -> bool {
        let plain = |scene: &Self| {
            let mut scene = Self { revision: 0, ..scene.clone() };
            scene.displays.values_mut().chain(&mut scene.other).for_each(|entry| entry.seen = 0.0);
            scene
        };
        plain(self) == plain(other)
    }

    /// Brings `other` and the dates up to date before it is written.
    pub fn settle(&mut self, connected: &[String], main: Option<&str>, now: f64) {
        for (display, entry) in &mut self.displays {
            // Never dated, or by a clock that was ahead: it counts from now.
            if connected.contains(display) || entry.seen <= 0.0 || entry.seen > now {
                entry.seen = now;
            }
        }
        self.displays.retain(|_, entry| now - entry.seen < Self::FORGOTTEN);
        // What no display shows any more would stay for good where the main one never has a picture of Freshcoat's.
        let is_old = self.other.as_ref().is_none_or(|other| self.displays.values().all(|entry| entry.still != other.still));
        if let Some(entry) = main.and_then(|main| self.displays.get(main)).or(self.displays.values().next().filter(|_| is_old)) {
            self.other = Some(entry.clone());
        }
    }

    /// The file names of the stills and films in it.
    pub fn needed(&self) -> HashSet<String> {
        self.entries().flat_map(|entry| [Some(entry.name()), entry.film.as_deref().map(file_name)]).flatten().collect()
    }
}
