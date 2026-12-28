//! `live/choice.json`: what Freshcoat chose and when, so that after a restart it still knows a wallpaper you picked yourself
//! from one macOS lost.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

use freshcoat_kit::WallpaperFolder;
use serde::{Deserialize, Serialize};

use crate::world::DesktopImage;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Memo {
    /// Of the extension macOS was given last.
    pub version: String,
    /// The version that was up at least once on this Mac.
    pub worked: Option<String>,
    /// The version that never started here. It isn't tried again unasked.
    pub gave_up: Option<String>,
    pub displays: BTreeMap<String, Choice>,
    /// Your own wallpaper on displays the extension had before. A desktop that wasn't in front can still have it.
    pub left: BTreeMap<String, Left>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Left {
    /// In seconds since 1970. Freshcoat picked in System Settings after that is meant to be there.
    pub at: f64,
    pub image: DesktopImage,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choice {
    /// In seconds since 1970.
    pub at: f64,
    /// The ones there were then, and new ones since that were given something.
    pub spaces: BTreeSet<String>,
    /// Spaces macOS lost the choice for, and until when what is set there can be Freshcoat's own plain picture.
    pub plain: BTreeMap<String, f64>,
    /// You or an app set another wallpaper since. Freshcoat doesn't choose itself again here.
    pub declined: bool,
    /// The app, where its picture says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_app: Option<String>,
}

impl Choice {
    /// What was set on a Space later than this was picked by somebody. None where macOS gave it a wallpaper by itself.
    pub fn since(&self, space: Option<&str>) -> Option<f64> {
        let Some(space) = space else { return Some(self.at) };
        self.spaces.contains(space).then(|| self.plain.get(space).map_or(self.at, |plain| plain.max(self.at)))
    }
}

impl Memo {
    fn file(folder: &WallpaperFolder) -> PathBuf {
        folder.root.join("live/choice.json")
    }

    pub fn load(folder: &WallpaperFolder) -> Self {
        folder.read(&Self::file(folder)).unwrap_or_default()
    }

    /// Lost, a restart may choose once more than it should: nothing worth telling anybody.
    pub fn save(&self, folder: &WallpaperFolder) {
        folder.write(self, &Self::file(folder)).ok();
    }
}
