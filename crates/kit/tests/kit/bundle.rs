use crate::Lab;
use freshcoat_kit::*;
use std::{fs, path::PathBuf};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot much of a picture";
const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0another one, a little longer than the first";

/// A library with two photos, a starter and a collection of all three.
fn library() -> Lab {
    let folder = Lab::open();
    let photo = |id: &str, bytes: &[u8], extension: &str| Picture {
        id: id.into(),
        ..Picture::new(format!("Photo {id}"), Recipe::plain(PhotoBase::new(folder.store_photo(bytes, extension).unwrap())))
    };
    folder.save_picture(&photo("one", PNG, "png")).unwrap();
    folder.save_picture(&photo("two", JPEG, "jpeg")).unwrap();
    folder.save_picture(&Samples::pictures()[0]).unwrap();
    let mut shelf = WallpaperCollection::new("Mixed", ["one".into(), "starter-slow-halo".into(), "missing".into()]);
    shelf.id = "mixed".into();
    shelf.single = Some("two".into());
    shelf.sun.swaps.insert(SunLight::Night, "two".into());
    shelf.sun.swaps.insert(SunLight::Dawn, "missing".into());
    shelf.focus = vec![FocusRule { focus: "sleep".into(), name: "Sleep".into(), picture: "one".into() }];
    folder.save_collection(&shelf).unwrap();
    folder
}

fn export(folder: &Lab) -> PathBuf {
    let file = folder.root.join("Mixed.freshcoat");
    Bundle::gather(folder, &[], &["mixed".into()]).write(&file).unwrap();
    file
}

fn count(folder: PathBuf) -> usize {
    fs::read_dir(folder).map_or(0, |entries| entries.count())
}

fn picture(folder: &Lab, id: &str) -> Picture {
    folder.read(&folder.picture_file(id)).unwrap()
}

#[test]
fn a_collection_travels_with_its_pictures_and_photos() {
    let (from, to) = (library(), Lab::open());
    let file = export(&from);
    let bundle = Bundle::read(&file).unwrap();
    assert_eq!((bundle.pictures.len(), bundle.collections.len(), bundle.photo_count(), bundle.unreadable), (3, 1, 2, 0));
    assert_eq!(bundle.bytes(), (PNG.len() + JPEG.len()) as u64);
    let done = bundle.import(&to).unwrap();
    assert_eq!((done.pictures.len(), done.known, done.renumbered, done.without_photo), (3, 0, 0, 0));
    assert_eq!(done.collections, ["mixed"]);
    for id in ["one", "two", "starter-slow-halo"] {
        assert_eq!(fs::read(to.picture_file(id)).unwrap(), fs::read(from.picture_file(id)).unwrap());
    }
    let shelf = &to.all_collections()[0];
    assert_eq!(shelf.pictures, ["one", "starter-slow-halo"]);
    assert_eq!((shelf.single.as_deref(), shelf.sun.swaps.len()), (Some("two"), 1));
    let PhotoBaseSource::File(name) = &picture(&to, "two").recipe.photo().unwrap().source.clone() else { panic!() };
    assert_eq!(fs::read(to.photo_file(name).unwrap()).unwrap(), JPEG);
}

#[test]
fn importing_twice_or_at_home_changes_nothing() {
    let (from, to) = (library(), Lab::open());
    let bundle = Bundle::read(&export(&from)).unwrap();
    bundle.import(&to).unwrap();
    for folder in [&from, &to] {
        let before = fs::read(folder.collection_file("mixed")).unwrap();
        let again = bundle.import(folder).unwrap();
        assert_eq!((again.known, again.renumbered), (4, 0));
        assert_eq!((count(folder.pictures()), count(folder.collections()), count(folder.photos())), (3, 1, 2));
        assert_eq!(fs::read(folder.collection_file("mixed")).unwrap(), before);
    }
}

#[test]
fn something_else_under_the_same_id_stays() {
    let (from, to) = (library(), Lab::open());
    let bundle = Bundle::read(&export(&from)).unwrap();
    let mine = Picture { id: "one".into(), ..Picture::new("Mine", Recipe::shaped(ShapeKind::Pools, [], Palette::ICE.colors)) };
    to.save_picture(&mine).unwrap();
    // A deleted one is something else, too.
    to.save_picture(&Picture { deleted_at: Some(Date::now()), ..Samples::pictures()[0].clone() }).unwrap();
    // So is one nobody can read.
    fs::write(to.picture_file("two"), "{}").unwrap();
    let done = bundle.import(&to).unwrap();
    assert_eq!((done.renumbered, done.known, done.pictures.len()), (3, 0, 3));
    assert_eq!(picture(&to, "one"), mine);
    assert!(picture(&to, "starter-slow-halo").deleted_at.is_some());
    assert_eq!(fs::read(to.picture_file("two")).unwrap(), b"{}");
    let shelf = &to.all_collections()[0];
    let halo = Samples::pictures()[0].name.as_str();
    assert_eq!(shelf.pictures.iter().map(|id| picture(&to, id).name).collect::<Vec<_>>(), ["Photo one", halo]);
    assert_eq!(picture(&to, shelf.single.as_ref().unwrap()).name, "Photo two");

    let again = bundle.import(&to).unwrap();
    assert_eq!((again.known, again.renumbered), (4, 0));
    assert_eq!(again.pictures, done.pictures);
}

#[test]
fn focus_modes_stay_at_home() {
    let from = library();
    let mut shelf = from.all_collections().remove(0);
    shelf.focus.push(FocusRule { focus: "custom".into(), name: "Reading".into(), picture: "starter-blue-sheets".into() });
    from.save_picture(Samples::pictures().iter().find(|picture| picture.id == "starter-blue-sheets").unwrap()).unwrap();
    from.save_collection(&shelf).unwrap();
    let file = export(&from);
    let bytes = fs::read(&file).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("Reading"));
    let bundle = Bundle::read(&file).unwrap();
    // Nor does a picture come along that only a Focus shows.
    assert!(bundle.collections[0].focus.is_empty() && bundle.pictures.iter().all(|picture| picture.id != "starter-blue-sheets"));
    // The library's own file keeps them, also when the export comes back.
    assert_eq!(bundle.import(&from).unwrap().renumbered, 0);
    assert_eq!(from.all_collections()[0].focus, shelf.focus);
}

#[test]
fn deleted_ones_and_missing_photos() {
    let (from, to) = (library(), Lab::open());
    let mut gone = picture(&from, "two");
    gone.deleted_at = Some(Date::now());
    from.save_picture(&gone).unwrap();
    fs::remove_dir_all(from.photos()).unwrap();
    let bundle = Bundle::gather(&from, &["one".into(), "one".into(), "two".into(), "nope".into()], &["nope".into()]);
    assert_eq!((bundle.pictures.len(), bundle.photo_count(), bundle.is_empty()), (1, 0, false));
    let file = from.root.join("a.freshcoat");
    bundle.write(&file).unwrap();
    let done = Bundle::read(&file).unwrap().import(&to).unwrap();
    assert_eq!((done.pictures.len(), done.without_photo), (1, 1));
}

fn header(json: &str) -> Vec<u8> {
    let mut out = b"FRESHCOAT\n".to_vec();
    out.extend((json.len() as u64).to_le_bytes());
    out.extend(json.as_bytes());
    out
}

#[test]
fn a_damaged_file_adds_nothing() {
    let (from, to) = (library(), Lab::open());
    let whole = fs::read(export(&from)).unwrap();
    let file = to.root.join("broken.freshcoat");
    let attempt = |bytes: &[u8]| {
        fs::write(&file, bytes).unwrap();
        Bundle::read(&file).and_then(|bundle| bundle.import(&to))
    };
    let nothing = || (count(to.pictures()), count(to.collections()), count(to.photos())) == (0, 0, 0);
    for length in 0..whole.len() {
        assert!(attempt(&whole[..length]).is_err() && nothing(), "{length}");
    }
    assert!(matches!(attempt(&[&whole[..], b"x"].concat()), Err(BundleError::Damaged)));
    // Any byte of a photo.
    for back in 1..=PNG.len() + JPEG.len() {
        let mut bytes = whole.clone();
        let index = bytes.len() - back;
        bytes[index] ^= 1;
        assert!(matches!(attempt(&bytes), Err(BundleError::Damaged)) && nothing(), "{back}");
    }
    // Any byte of the header: read as something else or refused, but never a crash or a file outside.
    for index in 0..whole.len() - PNG.len() - JPEG.len() {
        let mut bytes = whole.clone();
        bytes[index] ^= 0x15;
        let _ = attempt(&bytes);
    }
    let names: Vec<_> = fs::read_dir(&to.root).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    assert!(names.iter().all(|name| ["pictures", "collections", "photos", "broken.freshcoat"].contains(&name.as_str())), "{names:?}");
}

#[test]
fn a_hostile_file_gets_nowhere() {
    let to = Lab::open();
    let file = to.root.join("x.freshcoat");
    let read = |bytes: &[u8]| {
        fs::write(&file, bytes).unwrap();
        Bundle::read(&file)
    };
    let hash = "a".repeat(64);
    let named = |id: &str| {
        format!(r#"{{"format":1,"pictures":[{}]}}"#, json::to_string(&Picture { id: id.into(), ..Samples::pictures()[0].clone() }).unwrap())
    };
    for damaged in [
        r#"{"pictures":[]}"#.to_owned(),
        r#"{"format":0}"#.to_owned(),
        r#"{"format":1,"photos":[{"name":"../../x.png","size":0}]}"#.to_owned(),
        r#"{"format":1,"photos":[{"name":"x.png","size":0}]}"#.to_owned(),
        format!(r#"{{"format":1,"photos":[{{"name":"{hash}.app/x.png","size":0}}]}}"#),
        format!(r#"{{"format":1,"photos":[{{"name":"{hash}.command","size":0}}]}}"#),
        format!(r#"{{"format":1,"photos":[{{"name":"{hash}.png","size":18446744073709551615}}]}}"#),
        format!(r#"{{"format":1,"photos":[{{"name":"{hash}.png","size":0}},{{"name":"{hash}.png","size":0}}]}}"#),
        // An empty photo, by its right name.
        format!(r#"{{"format":1,"photos":[{{"name":"{}.png","size":0}}]}}"#, folder::sha256(b"")),
        named("../../../escape"),
        named("/tmp/escape"),
        named(""),
        "[".repeat(100_000),
        format!("{{\"format\":1,\"pictures\":[{}", "[".repeat(100_000)),
    ] {
        assert!(matches!(read(&header(&damaged)), Err(BundleError::Damaged)), "{}", &damaged[..damaged.len().min(120)]);
    }
    assert!(matches!(read(&header(r#"{"format":3,"anything":[1]}"#)), Err(BundleError::Newer)));
    assert!(matches!(read(b"PK\x03\x04 a zip instead"), Err(BundleError::NotABundle)));
    assert!(matches!(read(&[&b"FRESHCOAT\n"[..], &[0xFF; 8]].concat()), Err(BundleError::Damaged)));
    // One byte, and its hash isn't all a's.
    let wrong = format!(
        r#"{{"format":1,"photos":[{{"name":"{hash}.png","size":1}}],"pictures":[{{"id":"p","name":"P","createdAt":"2026-12-09T16:27:03.250Z","updatedAt":"2026-12-09T16:27:03.250Z","recipe":{{"photo":{{"file":"{hash}.png"}}}}}}]}}"#
    );
    let bundle = read(&[header(&wrong), b"x".to_vec()].concat()).unwrap();
    assert!(matches!(bundle.import(&to), Err(BundleError::Damaged)));
    assert_eq!((count(to.pictures()), count(to.photos())), (0, 0));
}

#[test]
fn settings_out_of_range_come_back_into_it() {
    let (from, to) = (Lab::open(), Lab::open());
    let mut wild =
        Picture::new("x".repeat(5_000), Recipe::shaped(ShapeKind::Terrain, [("rows", 1e30), ("later", 7.0)], Palette::ICE.colors));
    wild.recipe.layers = vec![Layer::with(EffectKind::Ascii, [("rows", -1e9)]); 500];
    from.save_picture(&wild).unwrap();
    let file = from.root.join("wild.freshcoat");
    Bundle::gather(&from, std::slice::from_ref(&wild.id), &[]).write(&file).unwrap();
    Bundle::read(&file).unwrap().import(&to).unwrap();
    let tame = picture(&to, &wild.id);
    assert_eq!((tame.name.len(), tame.recipe.layers.len()), (200, 64));
    assert_eq!(tame.recipe.base, Base::Shape(ShapeKind::Terrain, values([("rows", 180.0), ("later", 7.0)])));
    assert_eq!(tame.recipe.layers[0].values["rows"], 16.0);
    // At home it is still the same picture.
    assert_eq!(Bundle::read(&file).unwrap().import(&from).unwrap().known, 1);
}

#[test]
fn documents_of_a_newer_version_are_counted() {
    let to = Lab::open();
    let file = to.root.join("x.freshcoat");
    let known = json::to_string(&Samples::pictures()[0]).unwrap();
    let newer = known.replace("\"halo\"", "\"hologram\"").replace("starter-slow-halo", "newer");
    fs::write(&file, header(&format!(r#"{{"format":1,"pictures":[{newer},{known}],"collections":[{{"id":"c"}}]}}"#))).unwrap();
    let done = Bundle::read(&file).unwrap().import(&to).unwrap();
    assert_eq!((done.pictures.len(), done.unreadable), (1, 2));
}

#[test]
fn a_failed_export_leaves_the_old_file() {
    let from = library();
    let file = export(&from);
    let before = fs::read(&file).unwrap();
    let bundle = Bundle::gather(&from, &[], &["mixed".into()]);
    fs::remove_dir_all(from.photos()).unwrap();
    assert!(bundle.write(&file).is_err());
    assert_eq!(fs::read(&file).unwrap(), before);
    assert!(fs::read_dir(&from.root).unwrap().all(|entry| !entry.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
}

/// 1e300 is no `f32`: it becomes infinity, which JSON can only write as null, and then nobody can read the picture again.
#[test]
fn a_number_too_large_doesnt_break_the_picture() {
    let to = Lab::open();
    let file = to.root.join("x.freshcoat");
    let mut wild = Picture::new("Wild", Recipe::shaped(ShapeKind::Terrain, [("later", 7.0)], Palette::ICE.colors));
    wild.recipe.layers = vec![Layer::with(EffectKind::Ascii, [("later", 7.0)]), Layer::text(PosterLayout::Stacked.block(None, None))];
    let text = json::to_string(&wild).unwrap().replace("\"later\":7", "\"later\":1e300,\"low\":-1e300,\"rows\":1e300,\"kept\":7");
    let text = text.replace("\"seed\":1,", "\"seed\":1e300,").replace("\"spacing\":", "\"spacing\":1e30");
    fs::write(&file, header(&format!(r#"{{"format":1,"pictures":[{text}]}}"#))).unwrap();
    let bundle = Bundle::read(&file).unwrap();
    assert_eq!(bundle.import(&to).unwrap().pictures, [wild.id.clone()]);
    let tame = picture(&to, &wild.id);
    let Base::Shape(_, own) = &tame.recipe.base else { panic!() };
    for own in [own, &tame.recipe.layers[0].values] {
        assert_eq!(own.get("kept"), Some(&7.0));
        assert!(own.values().all(|value| value.is_finite()) && !own.contains_key("later") && !own.contains_key("low"), "{own:?}");
    }
    assert_eq!(bundle.import(&to).unwrap().known, 1);
}

#[test]
fn a_collections_settings_come_back_into_range() {
    let (from, to) = (library(), Lab::open());
    let mut wild = from.all_collections().remove(0);
    wild.interval = IntervalSetup { minutes: i64::MAX, random: true, day_start: i64::MIN };
    wild.sun.starts =
        [(SunLight::Dawn, LightStart::new(Anchor::Noon, i64::MIN)), (SunLight::Night, LightStart::new(Anchor::Sunset, 68))].into();
    wild.pictures = vec!["one".into(); 30_000];
    let file = from.root.join("wild.freshcoat");
    let shelf = json::to_string(&wild).unwrap();
    let pictures = json::to_string(&Picture { id: "one".into(), ..Samples::pictures()[0].clone() }).unwrap();
    fs::write(&file, header(&format!(r#"{{"format":1,"pictures":[{pictures}],"collections":[{shelf}]}}"#))).unwrap();
    let bundle = Bundle::read(&file).unwrap();
    bundle.import(&to).unwrap();
    let tame = to.all_collections().remove(0);
    assert_eq!(tame.interval, IntervalSetup { minutes: 1440 * 36_525, random: true, day_start: i64::MIN.rem_euclid(1440) });
    assert_eq!(tame.sun.starts[&SunLight::Dawn].minutes, -1440);
    assert_eq!(tame.sun.starts[&SunLight::Night].minutes, 68);
    assert_eq!(tame.pictures.len(), 20_000);
    assert_eq!(bundle.import(&to).unwrap().known, 2);
}

/// One that is on disk already stays as it is, and its own export is still the same collection.
#[test]
fn a_collection_out_of_range_at_home_is_known() {
    let from = library();
    let mut wild = from.all_collections().remove(0);
    wild.interval.minutes = -100;
    from.save_collection(&wild).unwrap();
    let before = fs::read(from.collection_file("mixed")).unwrap();
    assert_eq!(Bundle::read(&export(&from)).unwrap().import(&from).unwrap().known, 4);
    assert_eq!(fs::read(from.collection_file("mixed")).unwrap(), before);
    assert_eq!(count(from.collections()), 1);
}

#[test]
fn an_import_says_what_is_new() {
    let (from, to) = (library(), Lab::open());
    let bundle = Bundle::read(&export(&from)).unwrap();
    to.save_picture(&picture(&from, "one")).unwrap();
    let done = bundle.import(&to).unwrap();
    assert_eq!((done.pictures.len(), done.new_pictures.len(), done.new_collections), (3, 2, vec!["mixed".to_owned()]));
    assert!(!done.new_pictures.contains(&"one".to_owned()));
    let again = bundle.import(&to).unwrap();
    assert!(again.new_pictures.is_empty() && again.new_collections.is_empty() && again.pictures.len() == 3);
}
