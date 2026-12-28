use crate::Lab;
use freshcoat_kit::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};

fn set<T: Ord>(items: impl IntoIterator<Item = T>) -> BTreeSet<T> {
    items.into_iter().collect()
}

/// Every document of the library by its name, as it is on disk.
fn documents(folder: &WallpaperFolder) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for place in [folder.pictures(), folder.collections()] {
        for file in fs::read_dir(&place).unwrap().map(|entry| entry.unwrap().path()) {
            let name = format!("{}/{}", place.file_name().unwrap().display(), file.file_name().unwrap().display());
            out.insert(name, fs::read(file).unwrap());
        }
    }
    out
}

#[test]
fn nothing_is_there_twice() {
    let (pictures, collections) = (Starters::pictures(), Starters::collections());
    assert_eq!((pictures.len(), collections.len()), (107, 15));
    assert_eq!(set(pictures.iter().map(|p| &p.id)).len(), 107);
    assert_eq!(set(pictures.iter().map(|p| &p.name)).len(), 107);
    assert_eq!(set(collections.iter().map(|c| &c.id)).len(), 15);
    assert_eq!(set(collections.iter().map(|c| &c.name)).len(), 15);
}

/// A picture that is in both looks the same in both: whoever has one of them has the other.
#[test]
fn an_id_never_stands_for_another_picture() {
    let mut both = 0;
    for old in Samples::pictures() {
        for new in Starters::pictures().iter().filter(|new| new.id == old.id) {
            assert_eq!((&new.name, &new.recipe), (&old.name, &old.recipe));
            both += 1;
        }
    }
    assert_eq!(both, 38);
}

#[test]
fn starters_point_at_pictures_that_exist() {
    let known = set(Starters::pictures().iter().map(|picture| &picture.id));
    for collection in Starters::collections() {
        assert!(collection.pictures.iter().chain(collection.sun.swaps.values()).all(|id| known.contains(id)));
    }
    assert!(Starters::date() < Date::now());
}

/// Reading the file and writing it again has to give the same bytes.
#[test]
fn the_file_is_in_the_form_documents_have() {
    let text = include_str!("../../src/starters.json");
    let own = BTreeMap::from([
        ("pictures", json::to_string(Starters::pictures()).unwrap()),
        ("collections", json::to_string(Starters::collections()).unwrap()),
    ]);
    assert_eq!(text, format!("{{\"collections\":{},\"pictures\":{}}}", own["collections"], own["pictures"]));
}

#[test]
fn every_collection_holds_its_own_pictures() {
    let batches = Starters::batches();
    assert_eq!(batches.iter().map(|batch| batch.pictures.len()).sum::<usize>(), Starters::pictures().len());
    for batch in batches {
        let ids: Vec<_> = batch.pictures.iter().map(|picture| picture.id.clone()).collect();
        // Paper Weather is one picture that goes through the day.
        let is_enough = (6..=9).contains(&ids.len()) || batch.collection.sun.picture.as_ref() == Some(&ids[0]);
        assert!(batch.collection.pictures == ids && is_enough, "{}", batch.collection.name);
        assert!(batch.collection.sun.swaps.values().all(|id| ids.contains(id)));
        assert!(batch.pictures.iter().all(|p| p.created_at == batch.collection.created_at && p.updated_at == p.created_at));
        // After Closing goes on every 1 h 30 min, as it came.
        let is_step = |minutes| IntervalSetup::STEPS.contains(&minutes) || batch.collection.name == "After Closing" && minutes == 90;
        assert!(batch.collection.mode == Mode::Sun || is_step(batch.collection.interval.minutes), "{}", batch.collection.name);
    }
}

#[test]
fn recipes_stay_in_range() {
    let check = |values: &Values, params: &[Param], place: &str| {
        for (id, value) in values {
            let param = params.iter().find(|param| param.id == id);
            assert!(param.is_some_and(|param| param.range.contains(value)), "{place}.{id} = {value}");
        }
    };
    for picture in Starters::pictures() {
        if let Base::Shape(shape, values) = &picture.recipe.base {
            check(values, shape.params(), &picture.name);
        }
        for layer in &picture.recipe.layers {
            check(&layer.values, layer.kind.params(), &format!("{} {:?}", picture.name, layer.kind));
            assert_eq!(layer.kind == EffectKind::Text, layer.text.is_some());
        }
        assert_eq!(set(picture.recipe.layers.iter().map(|layer| layer.id)).len(), picture.recipe.layers.len());
    }
}

#[test]
fn a_long_day_travels() {
    let batches = Starters::batches();
    let day = batches.iter().find(|batch| batch.collection.name == "Long Day").unwrap();
    let shown = SunLight::ALL.map(|light| {
        let slot = day.collection.sun_slot(light).unwrap();
        assert_eq!(slot.light, None);
        day.pictures.iter().find(|picture| picture.id == slot.picture).unwrap()
    });
    assert_eq!(set(shown.iter().map(|picture| &picture.id)).len(), 6);
    let places: Vec<f32> = shown[..5]
        .iter()
        .filter_map(|picture| match &picture.recipe.base {
            Base::Shape(ShapeKind::Arch, values) => values.get("x").copied(),
            _ => None,
        })
        .collect();
    assert!(places.len() == 5 && places.is_sorted_by(|a, b| a < b));
}

#[test]
fn the_wall_keeps_their_order() {
    let mut wall: Vec<_> = Starters::collections().iter().collect();
    wall.sort_by_key(|collection| (collection.created_at, &collection.id));
    assert!(wall.iter().map(|collection| &collection.id).eq(Starters::collections().iter().map(|collection| &collection.id)));
    let names: Vec<_> = wall[..6].iter().map(|collection| collection.name.as_str()).collect();
    assert_eq!(names, ["Blue Hour", "Coats", "Glass Works", "Night Drive", "Velvet", "After Closing"]);
    assert!(wall.iter().all(|collection| collection.created_at > Starters::date() && collection.created_at < Date::now()));
}

#[test]
fn an_existing_library_only_gets_the_new_ones() {
    let folder = Lab::open();
    for picture in Samples::pictures() {
        folder.save_picture(picture).unwrap();
    }
    for collection in Samples::collections() {
        folder.save_collection(collection).unwrap();
    }
    let now = Some(Date::now());
    let glass = Samples::collections().iter().find(|collection| collection.id == "starter-glass-works").unwrap();
    let mut changed = Samples::pictures()[3].clone();
    changed.recipe.grain = 0.4;
    changed.updated_at = Date::now();
    folder.save_picture(&changed).unwrap();
    folder.save_picture(&Picture { deleted_at: now, ..Samples::pictures()[17].clone() }).unwrap();
    folder.save_collection(&WallpaperCollection { name: "My glass".into(), ..glass.clone() }).unwrap();
    folder.save_collection(&WallpaperCollection { deleted_at: now, ..Samples::collections()[5].clone() }).unwrap();
    folder.save_collection(&WallpaperCollection { id: "mine".into(), ..WallpaperCollection::new("Mine", [changed.id]) }).unwrap();
    let before = documents(&folder);

    assert!(Starters::add(&folder).unwrap());
    let mut after = documents(&folder);
    for (name, document) in &before {
        assert_eq!(after.remove(name).as_ref(), Some(document), "{name}");
    }
    let pictures = Starters::pictures().iter().map(|picture| format!("pictures/{}.json", picture.id));
    let collections = Starters::collections().iter().map(|collection| format!("collections/{}.json", collection.id));
    let new: BTreeSet<_> = pictures.chain(collections).filter(|name| !before.contains_key(name)).collect();
    assert_eq!(after.into_keys().collect::<BTreeSet<_>>(), new);
    assert!(!Starters::add(&folder).unwrap());

    let dropped = WallpaperCollection { deleted_at: now, ..Starters::collections()[0].clone() };
    folder.save_collection(&dropped).unwrap();
    assert!(!Starters::add(&folder).unwrap());
    assert!(folder.all_collections().iter().any(|c| c.id == dropped.id && c.deleted_at.is_some()));
}

#[test]
fn the_samples_are_alone_in_their_folder() {
    let folder = Lab::open();
    Samples::add(&folder).unwrap();
    assert!(!Starters::add(&folder).unwrap());
    let there = |deleted: Option<Date>| deleted.is_none();
    assert_eq!(folder.all_pictures().iter().filter(|picture| there(picture.deleted_at)).count(), Samples::pictures().len());
    assert_eq!(folder.all_collections().iter().filter(|collection| there(collection.deleted_at)).count(), Samples::collections().len());
}
