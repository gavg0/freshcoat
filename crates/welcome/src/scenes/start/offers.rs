//! The collections of the wall, and what each would put on the desktop at this moment.

use std::sync::Arc;

use freshcoat_kit::{CollectionID, IntervalSetup, Mode, PictureSlot, Recipe, Running, Showing, WallpaperCollection};
use freshcoat_model::{WallpaperModel, rhythm_label};
use freshcoat_render::PhotoSource;
use gpui::SharedString;

#[derive(Clone, Debug)]
pub struct Offer {
    pub id: CollectionID,
    pub name: SharedString,
    /// "every 2 h"
    pub rhythm: String,
    /// "8 pictures, a new one every 3 hours"
    pub says: SharedString,
    /// What is on now if it is set.
    pub recipe: Arc<Recipe>,
    /// All of its pictures that can be shown.
    pub slots: Vec<PictureSlot>,
}

impl Offer {
    /// None: it is gone, or there is nothing in it.
    pub fn read(model: &WallpaperModel, id: &str) -> Option<Self> {
        let collection = model.collection(id)?;
        let showing = Showing::Collection(id.to_owned());
        // The one that runs may have gone on a picture or two.
        let running = model.running(None).filter(|running| running.showing == showing).cloned();
        let slot = model.now_of(&running.unwrap_or_else(|| Running::new(showing, model.now())))?.slot;
        let recipe = model.recipe(&slot)?;
        let mut slots = model.usable(collection).shows();
        slots.retain(|slot| model.picture(&slot.picture).is_some_and(|picture| is_there(model, &picture.recipe)));
        let is_hourly = collection.mode == Mode::Interval && collection.interval.minutes == 60;
        let rhythm = if is_hourly { "every hour".to_owned() } else { rhythm_label(Some(collection)).1 };
        let (name, says) = (collection.name.clone().into(), says(collection, slots.len()).into());
        Some(Self { id: id.to_owned(), name, rhythm, says, recipe: Arc::new(recipe), slots })
    }
}

fn is_there(model: &WallpaperModel, recipe: &Recipe) -> bool {
    recipe.photo().is_none_or(|photo| model.cache().shelf.file(&photo.source).is_some())
}

/// All of them, the smallest first: there the title has room above them.
pub fn offers(model: &WallpaperModel) -> Vec<Offer> {
    let all = model.collections().iter().map(|collection| collection.id.clone());
    let mut offers: Vec<_> =
        all.filter_map(|id| Offer::read(model, &id)).filter(|offer| is_there(model, &offer.recipe) && !offer.slots.is_empty()).collect();
    offers.sort_by_key(|offer| offer.slots.len());
    offers
}

fn says(collection: &WallpaperCollection, count: usize) -> String {
    let pictures = |count: usize| if count == 1 { "1 picture".to_owned() } else { format!("{count} pictures") };
    match collection.mode {
        Mode::Sun => format!("{count} lights, each when the sun has it"),
        _ if count < 2 => "One picture that stays".to_owned(),
        Mode::Single => format!("{}, and one of them stays", pictures(count)),
        Mode::Interval => format!("{}, a new one {}", pictures(count), every(&collection.interval)),
    }
}

/// In whole words: "every 3 hours".
fn every(interval: &IntervalSetup) -> String {
    let of = |count: i64, one: &str| if count == 1 { format!("every {one}") } else { format!("every {count} {one}s") };
    match interval.in_range().minutes {
        minutes if minutes % 10080 == 0 => of(minutes / 10080, "week"),
        minutes if minutes % 1440 == 0 => of(minutes / 1440, "day"),
        minutes if minutes % 60 == 0 => of(minutes / 60, "hour"),
        minutes if minutes < 60 => of(minutes, "minute"),
        _ => interval.text(),
    }
}

/// The small line under the title: what is on the desktop by now.
pub fn note(model: &WallpaperModel, picked: Option<&Offer>) -> Option<String> {
    let running = model.running(None)?;
    let others = model.state().separate && model.displays().len() > 1;
    Some(match picked {
        Some(_) if others => format!("On {}. The others keep theirs.", model.main_display().name),
        Some(picked) => format!("{}, {}", picked.name, picked.rhythm),
        None => format!("{} is on your desktop.", model.title_of(&running.showing)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rhythm_is_said_in_whole_words() {
        let words = [(5, "5 minutes"), (60, "hour"), (180, "3 hours"), (1440, "day"), (2880, "2 days"), (10080, "week")];
        for (minutes, words) in words {
            assert_eq!(every(&IntervalSetup::new(minutes)), format!("every {words}"));
        }
        assert_eq!(every(&IntervalSetup::new(68)), "every 1 h 8 min");
    }

    #[test]
    fn a_collection_says_what_it_does() {
        let own = WallpaperCollection { interval: IntervalSetup::new(180), ..WallpaperCollection::new("Own", Vec::new()) };
        let of = |mode, count| says(&WallpaperCollection { mode, ..own.clone() }, count);
        assert_eq!(of(Mode::Interval, 8), "8 pictures, a new one every 3 hours");
        assert_eq!(of(Mode::Interval, 1), "One picture that stays");
        assert_eq!(of(Mode::Single, 7), "7 pictures, and one of them stays");
        assert_eq!(of(Mode::Sun, 6), "6 lights, each when the sun has it");
    }
}
