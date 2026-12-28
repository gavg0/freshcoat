use freshcoat_desktop::FilmSetup;
use freshcoat_kit::{CollectionID, PictureID, Taste, WallpaperFolder};
use serde::{Deserialize, Serialize};
use std::{io, path::PathBuf};

/// What you chose for Freshcoat itself, in `settings.json` next to the library. Keys another version wrote stay.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// macOS's accent follows the picture on the main display.
    pub accent_follows: bool,
    /// Freshcoat goes on without its item in the menu bar.
    pub hides_menu_bar_item: bool,
    /// Buttons, sliders and dice make no sound.
    pub is_silent: bool,
    /// Nobody is asked once a day whether there is a newer Freshcoat.
    pub never_looks_for_updates: bool,
    /// Agents on this Mac may make pictures and collections.
    pub lets_agents_in: bool,
    /// Pictures that can move do so on the lock screen.
    pub moves_on_lock_screen: bool,
    /// Their videos are made for every picture of the collections that run, not only for the next one.
    pub films_whole_collections: bool,
    /// So many gigabytes the videos may take. None: one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub film_gigabytes: Option<u32>,
    /// On battery no videos are made.
    pub films_only_plugged_in: bool,
    /// The introduction was seen to its end or skipped.
    pub knows_freshcoat: bool,
    /// The tips on the pages that were read or found out about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub known_tips: Vec<String>,
    /// Pictures whose accent you didn't want suggested again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dismissed_accents: Vec<PictureID>,
    /// How you sorted the collections. Empty: they sort themselves.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collection_order: Vec<CollectionID>,
    /// What Shuffle has learned.
    #[serde(skip_serializing_if = "Taste::is_empty")]
    pub shuffle_taste: Taste,
    /// The tool that was open last on Home. None: the first time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_tool: Option<String>,
    #[serde(flatten)]
    pub others: serde_json::Map<String, serde_json::Value>,
}

impl Settings {
    pub fn films(&self) -> FilmSetup {
        FilmSetup {
            whole_collections: self.films_whole_collections,
            room: u64::from(self.film_gigabytes.unwrap_or(1).max(1)) * FilmSetup::GIGABYTE,
            only_plugged_in: self.films_only_plugged_in,
        }
    }

    pub fn set_films(&mut self, setup: FilmSetup) {
        self.films_whole_collections = setup.whole_collections;
        self.film_gigabytes = Some((setup.room / FilmSetup::GIGABYTE).max(1) as u32).filter(|gigabytes| *gigabytes > 1);
        self.films_only_plugged_in = setup.only_plugged_in;
    }

    /// The oldest go first.
    pub fn dismiss_accent(&mut self, picture: &str) {
        self.dismissed_accents.retain(|other| other != picture);
        self.dismissed_accents.push(picture.to_owned());
        let extra = self.dismissed_accents.len().saturating_sub(60);
        self.dismissed_accents.drain(..extra);
    }

    fn file(folder: &WallpaperFolder) -> PathBuf {
        folder.root.join("settings.json")
    }

    pub fn read(folder: &WallpaperFolder) -> Self {
        folder.read(&Self::file(folder)).unwrap_or_default()
    }

    pub fn write(&self, folder: &WallpaperFolder) -> io::Result<()> {
        folder.write(self, &Self::file(folder))
    }
}

#[cfg(test)]
mod tests {
    use freshcoat_kit::{Palette, Recipe, ShapeKind, ShuffleOptions};

    use super::*;

    #[test]
    fn a_taste_is_an_optional_key() {
        let old = r#"{"accentFollows":true,"knowsFreshcoat":true,"later":[1]}"#;
        let mut settings: Settings = serde_json::from_str(old).expect("settings");
        assert!(settings.shuffle_taste.is_empty() && settings.accent_follows);
        assert!(!serde_json::to_string(&settings).expect("text").contains("shuffleTaste"));
        let recipe = Recipe::shaped(ShapeKind::Pour, [], Palette::EMBER.colors);
        settings.shuffle_taste.learn(&recipe, &ShuffleOptions::default(), true);
        let text = serde_json::to_string(&settings).expect("text");
        assert!(text.contains("shuffleTaste") && text.contains("later"));
        assert_eq!(serde_json::from_str::<Settings>(&text).expect("settings"), settings);
        // One that can't be read costs nothing else.
        let odd: Settings = serde_json::from_str(r#"{"accentFollows":true,"shuffleTaste":"warm"}"#).expect("settings");
        assert!(odd.accent_follows && odd.shuffle_taste.is_empty());
    }
}
