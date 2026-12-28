use std::fs;
use std::io;
use std::path::PathBuf;

use freshcoat_kit::WallpaperFolder;
use serde::{Deserialize, Serialize};

use crate::{AccentSetup, MacAccent};

/// What the accent was set for, and your own from before. On disk before the accent changes, so switching the setting off
/// brings yours back even after a crash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccentMatch {
    /// `ToneMeter::key` of the picture. An accent you pick yourself meanwhile stays until another one is up. None once the
    /// app shows nothing, so the same picture counts again later.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    pub set: MacAccent,
    pub before: AccentSetup,
}

impl AccentMatch {
    pub fn read(folder: &WallpaperFolder) -> Option<Self> {
        folder.read(&Self::file(folder))
    }

    pub fn write(&self, folder: &WallpaperFolder) -> io::Result<()> {
        folder.write(self, &Self::file(folder))
    }

    pub fn remove(folder: &WallpaperFolder) {
        let _ = fs::remove_file(Self::file(folder));
    }

    fn file(folder: &WallpaperFolder) -> PathBuf {
        folder.desktop().join("accent.json")
    }

    /// The match for the next picture. Yours is what was there before the app, or what you picked since.
    pub fn next(picture: &str, accent: MacAccent, after: Option<&Self>, now: &AccentSetup) -> Self {
        let before = after.filter(|last| last.is_up(now)).map_or(now, |last| &last.before);
        Self { picture: Some(picture.to_owned()), set: accent, before: before.clone() }
    }

    pub fn is_up(&self, now: &AccentSetup) -> bool {
        now.accent == Some(self.set.raw_value())
    }

    /// What to set when the accent stops following. None when you picked another one since.
    pub fn back(&self, now: &AccentSetup) -> Option<AccentSetup> {
        if !self.is_up(now) {
            return None;
        }
        // The app never writes a highlight and only takes away one that came with your accent. Any other is your choice since.
        let own = if self.before.has_own_highlight() { None } else { self.before.highlight.clone() };
        let back = AccentSetup { accent: self.before.accent, highlight: now.highlight.clone().or(own) };
        (back != *now).then_some(back)
    }
}
