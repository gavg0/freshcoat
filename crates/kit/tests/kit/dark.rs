use crate::date;
use freshcoat_kit::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

fn fields(value: &impl Serialize) -> serde_json::Map<String, Value> {
    json::from_slice(&json::to_vec(value).unwrap()).unwrap()
}

fn back<T: Serialize + DeserializeOwned>(value: &T) -> T {
    json::from_slice(&json::to_vec(value).unwrap()).unwrap()
}

#[test]
fn documents_from_before_still_read() {
    let text = r#"{"createdAt":"2026-12-09T16:27:03.250Z","focus":[],"id":"c","interval":{"dayStart":540,"minutes":120,"random":false},"mode":"interval","name":"Old","pictures":["a","b"],"sun":{"starts":{},"swaps":{}},"updatedAt":"2026-12-09T16:27:03.250Z"}"#;
    let old: WallpaperCollection = json::from_slice(text.as_bytes()).unwrap();
    assert!(!old.dark_only && old.pictures == ["a", "b"] && old.single.is_none() && old.deleted_at.is_none());
    assert_eq!(json::to_string(&old).unwrap(), text);
}

#[test]
fn everything_in_a_collection_comes_back() {
    let day = date("2026-12-23T15:27:00Z");
    let full = WallpaperCollection {
        id: "c".into(),
        mode: Mode::Sun,
        single: Some("b".into()),
        interval: IntervalSetup { minutes: 15, random: true, day_start: 60 },
        sun: SunSetup {
            picture: Some("a".into()),
            swaps: BTreeMap::from([(SunLight::Night, "b".into())]),
            starts: BTreeMap::from([(SunLight::Noon, LightStart::new(Anchor::Noon, 5))]),
        },
        focus: vec![FocusRule { focus: "sleep".into(), name: "Sleep".into(), picture: "b".into() }],
        dark_only: true,
        created_at: day,
        updated_at: adding(day, 1.0),
        deleted_at: Some(adding(day, 2.0)),
        ..WallpaperCollection::new("Full", ["a".into(), "b".into()])
    };
    assert_eq!(back(&full), full);
    assert_eq!(fields(&full)["darkOnly"], Value::Bool(true));
    assert!(!fields(&Samples::collections()[0]).contains_key("darkOnly"));
    // A light nobody knows yet is left out, the rest is read.
    let text = json::to_string(&full).unwrap().replace(r#""swaps":{"#, r#""swaps":{"dusk":"b","#).replace(":15,", ":15.0,");
    assert_eq!(json::from_slice::<WallpaperCollection>(text.as_bytes()).unwrap(), full);
}

#[test]
fn your_word_on_a_picture_is_only_written_when_there_is_one() {
    let mut picture = Samples::pictures()[0].clone();
    assert!(!fields(&picture).contains_key("countsAsDark") && back(&picture).counts_as_dark.is_none());
    for word in [true, false] {
        picture.counts_as_dark = Some(word);
        assert_eq!(back(&picture).counts_as_dark, Some(word));
        assert_eq!((picture.counts_as_dark_in(None), picture.counts_as_dark_in(Some(SunLight::Noon))), (Some(word), None));
    }
}

fn collection(mode: Mode) -> WallpaperCollection {
    let ids = ["a", "b", "c", "d"].map(String::from);
    WallpaperCollection { id: "c".into(), mode, dark_only: true, ..WallpaperCollection::new("C", ids) }
}

fn single(id: Option<&str>) -> WallpaperCollection {
    WallpaperCollection { single: id.map(String::from), ..collection(Mode::Single) }
}

#[test]
fn stand_ins_are_never_written() {
    let sun = collection(Mode::Sun);
    let shown = sun.in_dark(|slot| slot.light == Some(SunLight::Night));
    assert_ne!(shown, sun);
    assert_eq!(json::to_vec(&shown).unwrap(), json::to_vec(&sun).unwrap());
    assert_eq!(back(&shown).sun_slot(SunLight::Noon), Some(PictureSlot::lit("a", SunLight::Noon)));
}

#[test]
fn without_the_toggle_nothing_changes() {
    for mode in Mode::ALL {
        let collection = WallpaperCollection { dark_only: false, ..collection(mode) };
        assert_eq!(collection.in_dark(|slot| slot.picture == "c" || slot.light == Some(SunLight::Night)), collection);
    }
}

#[test]
fn dark_pictures_take_turns_in_their_order() {
    let interval = collection(Mode::Interval);
    assert_eq!(interval.in_dark(|slot| ["d", "b"].contains(&slot.picture.as_str())).pictures, ["b", "d"]);
    assert_eq!(interval.in_dark(|_| false), interval);
    assert_eq!(interval.in_dark(|_| true), interval);
    let empty = WallpaperCollection { dark_only: true, ..WallpaperCollection::new("Empty", []) };
    assert_eq!(empty.in_dark(|_| true), empty);
}

#[test]
fn a_bright_single_picture_gives_way_to_the_next_dark_one() {
    let shown = |id: Option<&str>, dark: &[&str]| single(id).in_dark(|slot| dark.contains(&slot.picture.as_str())).single;
    assert_eq!(shown(Some("b"), &["b", "c"]).as_deref(), Some("b"));
    assert_eq!(shown(Some("b"), &["a", "d"]).as_deref(), Some("d"));
    // Around the end.
    assert_eq!(shown(Some("c"), &["b"]).as_deref(), Some("b"));
    assert_eq!(shown(None, &["c"]).as_deref(), Some("c"));
    assert!(shown(Some("b"), &[]).as_deref() == Some("b") && shown(None, &[]).is_none());
    assert_eq!(single(Some("b")).in_dark(|slot| slot.picture == "d").pictures, ["a", "b", "c", "d"]);
    let empty = WallpaperCollection { mode: Mode::Single, dark_only: true, ..WallpaperCollection::new("Empty", []) };
    assert_eq!(empty.in_dark(|_| true), empty);
}

#[test]
fn a_chosen_picture_from_outside_the_list_stays_when_it_is_dark() {
    let outside = single(Some("x"));
    assert_eq!(outside.shows().into_iter().map(|slot| slot.picture).collect::<Vec<_>>(), ["a", "b", "c", "d", "x"]);
    assert_eq!(single(Some("b")).shows().len(), 4);
    assert_eq!(outside.in_dark(|slot| ["b", "x"].contains(&slot.picture.as_str())), outside);
    assert_eq!(outside.in_dark(|slot| slot.picture == "b").single.as_deref(), Some("b"));
}

#[test]
fn bright_lights_show_the_night() {
    let dark = BTreeSet::from([Some(SunLight::Night), Some(SunLight::Sunset)]);
    let main = collection(Mode::Sun).in_dark(|slot| dark.contains(&slot.light));
    for light in SunLight::ALL {
        let expected = if light == SunLight::Sunset { SunLight::Sunset } else { SunLight::Night };
        assert_eq!(main.sun_slot(light), Some(PictureSlot::lit("a", expected)));
    }
    let mut swapped = collection(Mode::Sun);
    swapped.sun.swaps = BTreeMap::from([(SunLight::Night, "b".into()), (SunLight::Noon, "c".into())]);
    let swapped = swapped.in_dark(|slot| ["b", "c"].contains(&slot.picture.as_str()));
    assert_eq!(swapped.sun_slot(SunLight::Night), Some(PictureSlot::new("b")));
    assert_eq!(swapped.sun_slot(SunLight::Dawn), Some(PictureSlot::new("b")));
    assert_eq!(swapped.sun_slot(SunLight::Noon), Some(PictureSlot::new("c")));
}

#[test]
fn a_bright_night_changes_nothing() {
    let sun = collection(Mode::Sun);
    assert_eq!(sun.in_dark(|slot| slot.light == Some(SunLight::Sunset)), sun);
    let empty = WallpaperCollection { mode: Mode::Sun, dark_only: true, ..WallpaperCollection::new("Empty", []) };
    assert_eq!(empty.in_dark(|_| true), empty);
}
