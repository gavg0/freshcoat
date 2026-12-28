//! Shapes and effects from files that go along with pictures. In a process of their own, like everything that registers one.

use freshcoat_kit::{
    Base, Bundle, EffectKind, KeptShape, Layer, Own, OwnFile, Palette, Picture, Recipe, ShapeKind, WaitingShape, WallpaperFolder,
    own::last_name, values,
};
use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, SystemTime},
};

const RAIN: &str = "// shape: Night Rain\n// by: Somebody\n// slider: Length, 0.2 to 1.6, starts at 0.9\nstatic float4 rain(float2 u, constant P &q) { return float4(pal(q, u.x * q.a.x), 1); }\n";
const GLASS: &str = "// effect: Wet Glass\n// slider: Amount, 0 to 1\nstatic float3 wet(float3 c, float2 uv, float2 p, uint2 px, texture2d<float> s, constant P &q) { return c * q.a.x; }\n";
const STILL: &[u8] = b"\0\0\0\x18ftypheic not much of a picture";

struct Home(WallpaperFolder);

impl std::ops::Deref for Home {
    type Target = WallpaperFolder;

    fn deref(&self) -> &WallpaperFolder {
        &self.0
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0.root);
    }
}

fn home() -> Home {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let name = format!("freshcoat-travel-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let root = std::env::temp_dir().join(name);
    fs::create_dir_all(&root).unwrap();
    Home(WallpaperFolder::new(root))
}

fn own(id: &str) -> Own {
    Own::checked(id).expect("a name")
}

fn has(folder: &WallpaperFolder, id: &str, text: &str) {
    folder.save_shape(id, text).unwrap();
    folder.keep_shape(id, &KeptShape::untried(text)).unwrap();
}

/// With a shape, and with an effect that is off.
fn picture(shape: &str, effect: &str) -> Picture {
    let base = Base::Shape(ShapeKind::Own(own(shape)), values([("length", 7.25)]));
    let hidden = Layer { is_on: false, ..Layer::new(EffectKind::Own(own(effect))) };
    Picture { id: "wet".into(), ..Picture::new("Wet Street", Recipe::new(base, Palette::PLUM.colors).with_layers([hidden])) }
}

/// A library with a picture that needs two files, and the file it went into.
fn sender() -> (Home, PathBuf) {
    let folder = home();
    has(&folder, "night-rain", RAIN);
    has(&folder, "wet-glass", GLASS);
    let picture = picture("night-rain", "wet-glass");
    folder.save_picture(&picture).unwrap();
    let still = folder.last_drawn(&last_name(&picture.recipe));
    fs::create_dir_all(still.parent().unwrap()).unwrap();
    fs::write(still, STILL).unwrap();
    let file = folder.root.join("Wet.freshcoat");
    Bundle::gather(&folder, &["wet".into()], &[]).write(&file).unwrap();
    (folder, file)
}

fn there(folder: &WallpaperFolder) -> Picture {
    let mut all = folder.all_pictures();
    assert_eq!(all.len(), 1);
    all.remove(0)
}

#[test]
fn a_shape_goes_along_and_waits() {
    let ((from, file), to) = (sender(), home());
    let bundle = Bundle::read(&file).unwrap();
    assert_eq!((bundle.photo_count(), bundle.new_shapes(&to)), (0, 2), "how it looked is no photo of the library");
    let done = bundle.import(&to).unwrap();
    assert_eq!(done.shapes, [own("night-rain"), own("wet-glass")]);
    assert!(to.shape_files().is_empty(), "nobody has said yes");
    let waiting = to.waiting_shape("night-rain").expect("it waits");
    assert_eq!(waiting, WaitingShape { text: RAIN.into(), came_with: "Wet.freshcoat".into() });
    assert_eq!(waiting.about("night-rain").unwrap().by.as_deref(), Some("Somebody"));
    let picture = there(&to);
    assert_eq!(picture, there(&from));
    assert_eq!(fs::read(to.last_drawn(&last_name(&picture.recipe))).unwrap(), STILL);
    assert_eq!(fs::read_dir(to.photos()).unwrap().count(), 0, "nothing is left beside the photos");
}

#[test]
fn a_second_time_changes_nothing() {
    let ((_from, file), to) = (sender(), home());
    let bundle = Bundle::read(&file).unwrap();
    bundle.import(&to).unwrap();
    let again = bundle.import(&to).unwrap();
    assert_eq!((again.known, again.new_pictures.len(), bundle.new_shapes(&to)), (1, 0, 0));
    assert_eq!(to.all_waiting_shapes().len(), 2);
}

#[test]
fn what_waits_goes_on_to_the_next_one() {
    let ((_from, file), to, next) = (sender(), home(), home());
    Bundle::read(&file).unwrap().import(&to).unwrap();
    let further = to.root.join("Further.freshcoat");
    Bundle::gather(&to, &["wet".into()], &[]).write(&further).unwrap();
    let done = Bundle::read(&further).unwrap().import(&next).unwrap();
    assert_eq!(done.shapes.len(), 2);
    assert!(next.last_drawn(&last_name(&there(&next).recipe)).is_file());
}

/// Whoever has the same text already isn't asked, whatever it is called here.
#[test]
fn the_same_text_is_the_same_shape() {
    let ((_from, file), to) = (sender(), home());
    has(&to, "my-rain", RAIN);
    has(&to, "wet-glass", GLASS);
    let bundle = Bundle::read(&file).unwrap();
    let done = bundle.import(&to).unwrap();
    assert!(done.shapes.is_empty() && to.all_waiting_shapes().is_empty());
    assert_eq!(there(&to).recipe.every_own().collect::<Vec<_>>(), [own("my-rain"), own("wet-glass")]);
    assert_eq!(bundle.import(&to).unwrap().known, 1);
}

const PLEATS: &str = include_str!("../../render/tests/data/pleats.metal");

/// From a library that has Pleats as a file, from the time before it was included.
fn pleated() -> (Home, PathBuf) {
    let folder = home();
    has(&folder, "pleats", PLEATS);
    let base = Base::Shape(ShapeKind::Own(own("pleats")), values([("ribs", 9.0), ("gloss", 7.0)]));
    let picture = Picture { id: "folds".into(), ..Picture::new("Folds", Recipe::new(base, Palette::EMBER.colors).with_seed(4.5)) };
    folder.save_picture(&picture).unwrap();
    let file = folder.root.join("Folds.freshcoat");
    Bundle::gather(&folder, &["folds".into()], &[]).write(&file).unwrap();
    (folder, file)
}

#[test]
fn a_shape_that_is_included_by_now_asks_nothing() {
    let ((_from, file), to) = (pleated(), home());
    let bundle = Bundle::read(&file).unwrap();
    let done = bundle.import(&to).unwrap();
    assert!(done.shapes.is_empty() && to.all_waiting_shapes().is_empty() && to.shape_files().is_empty());
    let picture = there(&to);
    assert_eq!((picture.recipe.shape(), picture.recipe.seed), (Some(ShapeKind::Pleats), 4.5));
    assert!(matches!(&picture.recipe.base, Base::Shape(_, values) if values["ribs"] == 9.0 && values["gloss"] == 1.0), "in its range");
    assert_eq!(bundle.import(&to).unwrap().known, 1);
}

/// Another version of it isn't the included one.
#[test]
fn a_changed_one_still_asks() {
    let ((_from, file), to) = (pleated(), home());
    let other = changed(&file, |header| header["shapes"][0]["text"] = PLEATS.replace("bend * 2.6", "bend * 1.6").into());
    assert_eq!(Bundle::read(&other).unwrap().import(&to).unwrap().shapes, [own("pleats")]);
    assert_eq!(there(&to).recipe.shape(), Some(ShapeKind::Own(own("pleats"))));
}

/// Its pictures name the file, so the ones that come again have to be the same.
#[test]
fn who_has_the_file_keeps_using_it() {
    let ((from, file), to) = (pleated(), home());
    assert_eq!(Bundle::read(&file).unwrap().import(&from).unwrap().known, 1);
    // It came in before the update, and nobody has said yes yet.
    to.let_shape_wait("pleats", &WaitingShape { text: PLEATS.into(), came_with: "Folds.freshcoat".into() }).unwrap();
    to.save_picture(&there(&from)).unwrap();
    let done = Bundle::read(&file).unwrap().import(&to).unwrap();
    assert_eq!((done.known, to.all_waiting_shapes().len()), (1, 1));
    assert_eq!(there(&to).recipe.shape(), Some(ShapeKind::Own(own("pleats"))));
}

/// The one that is here never changes, and pictures that were made with it don't either.
#[test]
fn another_shape_under_the_same_name_gets_a_new_one() {
    let ((_from, file), to) = (sender(), home());
    has(&to, "night-rain", &RAIN.replace("u.x", "u.y"));
    let bundle = Bundle::read(&file).unwrap();
    let done = bundle.import(&to).unwrap();
    assert_eq!(done.shapes, [own("night-rain-2"), own("wet-glass")]);
    let picture = there(&to);
    assert_eq!(picture.recipe.shape(), Some(ShapeKind::Own(own("night-rain-2"))));
    assert!(matches!(&picture.recipe.base, Base::Shape(_, values) if values["length"] == 7.25), "its sliders are its own business");
    assert!(to.last_drawn(&last_name(&picture.recipe)).is_file());
    assert!(to.shape_files()[0].text.as_ref().unwrap().contains("u.y"));
    let again = bundle.import(&to).unwrap();
    assert_eq!((again.known, to.all_waiting_shapes().len()), (1, 2));
}

/// The file is gone from the Shapes folder, and the same one comes again: it asks, and is still the same one.
#[test]
fn one_that_was_here_keeps_its_name() {
    let ((_from, file), to) = (sender(), home());
    has(&to, "night-rain", RAIN);
    to.remove_shape("night-rain").unwrap();
    let mut bundle = Bundle::read(&file).unwrap();
    bundle.settle(&to);
    assert_eq!(bundle.new_shapes(&to), 2);
    assert_eq!(bundle.import(&to).unwrap().shapes, [own("night-rain"), own("wet-glass")]);
}

/// The header with something else in it. Its length stays right.
fn changed(file: &PathBuf, change: impl FnOnce(&mut serde_json::Value)) -> PathBuf {
    let bytes = fs::read(file).unwrap();
    let length = u64::from_le_bytes(bytes[10..18].try_into().unwrap()) as usize;
    let mut header: serde_json::Value = serde_json::from_slice(&bytes[18..18 + length]).unwrap();
    change(&mut header);
    let header = serde_json::to_vec(&header).unwrap();
    let to = file.with_file_name("changed.freshcoat");
    let all = [&bytes[..10], &(header.len() as u64).to_le_bytes(), &header, &bytes[18 + length..]].concat();
    fs::write(&to, all).unwrap();
    to
}

#[test]
fn a_strange_file_brings_no_shape() {
    let (from, file) = sender();
    let brings = |change: &dyn Fn(&mut serde_json::Value)| {
        let to = home();
        let done = Bundle::read(&changed(&file, change)).unwrap().import(&to).unwrap();
        assert_eq!(there(&to).name, "Wet Street");
        assert!(to.all_waiting_shapes().values().all(|shape| shape.text.len() <= OwnFile::MOST_BYTES));
        assert!(!to.root.join("evil.json").exists() && !to.root.join("Shapes/evil.json").exists());
        done.shapes.len()
    };
    assert_eq!(brings(&|_| {}), 2);
    assert_eq!(brings(&|header| header["shapes"][0]["id"] = "../../evil".into()), 1, "a name that leads elsewhere");
    assert_eq!(brings(&|header| header["shapes"][0]["text"] = "x".repeat(OwnFile::MOST_BYTES + 1).into()), 1, "too long");
    assert_eq!(brings(&|header| header["shapes"][0]["id"] = "unused".into()), 1, "one no picture uses");
    assert_eq!(brings(&|header| header["shapes"][0] = 7.into()), 1, "something else");
    assert_eq!(brings(&|header| header["shapes"] = serde_json::json!([])), 0);
    let twice = |header: &mut serde_json::Value| {
        let mut second = header["shapes"][0].clone();
        second["text"] = "another".into();
        header["shapes"].as_array_mut().unwrap().push(second);
    };
    assert_eq!(brings(&twice), 2, "the first of two under one name");
    assert_eq!(brings(&|header| header["last"]["wet"] = "nothing.heic".into()), 2, "without how it looked");
    drop(from);
}

/// Every picture that looked like it takes a copy, and a file can say so of thousands.
#[test]
fn one_still_isnt_copied_for_ever() {
    let ((_from, file), to) = (sender(), home());
    let many = |header: &mut serde_json::Value| {
        let one = header["pictures"][0].clone();
        for n in 0..60 {
            let mut picture = one.clone();
            picture["id"] = format!("wet-{n}").into();
            // Three of them look the same.
            picture["recipe"]["seed"] = f64::from(100 + n / 3).into();
            header["pictures"].as_array_mut().unwrap().push(picture);
            header["last"][format!("wet-{n}")] = header["last"]["wet"].clone();
        }
    };
    Bundle::read(&changed(&file, many)).unwrap().import(&to).unwrap();
    let kept = |picture: &Picture| to.last_drawn(&last_name(&picture.recipe));
    assert_eq!(to.all_pictures().len(), 61);
    assert_eq!(fs::read_dir(kept(&to.all_pictures()[0]).parent().unwrap()).unwrap().count(), 16);
    assert_eq!(to.all_pictures().iter().filter(|picture| kept(picture).is_file()).count(), 1 + 15 * 3);
}

/// Most Macs don't tell large letters from small ones in names.
#[test]
fn names_that_differ_in_their_letters_only_stay_apart() {
    let ((_from, file), to) = (sender(), home());
    has(&to, "Night-Rain", &RAIN.replace("u.x", "u.y"));
    let rename = |header: &mut serde_json::Value| {
        let text = header.to_string().replace("wet-glass", "NIGHT-RAIN-2");
        *header = serde_json::from_str(&text).unwrap();
    };
    let done = Bundle::read(&changed(&file, rename)).unwrap().import(&to).unwrap();
    assert_eq!(done.shapes.len(), 2);
    let texts: Vec<_> = there(&to).recipe.every_own().map(|own| to.waiting_shape(own.id()).unwrap().text).collect();
    assert_eq!(texts, [RAIN, GLASS]);
}

/// Somebody else's picture doesn't say what the ones here are called.
#[test]
fn a_strange_file_renames_nothing() {
    let (_from, file) = sender();
    let named = |id: &str, title: &str| {
        changed(&file, |header| {
            let mut picture: serde_json::Value = serde_json::from_str(&header["pictures"][0].to_string().replace("wet-glass", id)).unwrap();
            picture["id"] = "another".into();
            for layer in picture["recipe"]["layers"].as_array_mut().unwrap() {
                layer["title"] = title.into();
            }
            header["pictures"].as_array_mut().unwrap().push(picture);
        })
    };
    own("at-home").remember_title("At Home");
    Bundle::read(&named("at-home", "Update now")).unwrap();
    assert_eq!(own("at-home").title(), "At Home");
    Bundle::read(&named("turned", "a\u{202e}b\u{200b}c")).unwrap();
    assert_eq!(own("turned").title(), "abc");
}

#[test]
fn a_damaged_still_brings_nothing_at_all() {
    let ((_from, file), to) = (sender(), home());
    let mut bytes = fs::read(&file).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&file, bytes).unwrap();
    assert!(Bundle::read(&file).unwrap().import(&to).is_err());
    assert!(to.all_pictures().is_empty() && to.all_waiting_shapes().is_empty());
    assert_eq!(fs::read_dir(to.photos()).unwrap().count(), 0);
}

#[test]
fn what_nobody_needs_goes_after_a_while() {
    let folder = home();
    let shape = WaitingShape { text: RAIN.into(), came_with: String::new() };
    ["needed", "used", "left"].iter().for_each(|id| folder.let_shape_wait(id, &shape).unwrap());
    folder.save_shape("used", RAIN).unwrap();
    let needed = HashSet::from([own("needed"), own("used")]);
    folder.sweep_waiting_shapes(&needed, SystemTime::now() - Duration::from_secs(60));
    assert_eq!(folder.all_waiting_shapes().len(), 3, "Undo may still need them");
    folder.sweep_waiting_shapes(&needed, SystemTime::now() + Duration::from_secs(60));
    assert_eq!(folder.all_waiting_shapes().into_keys().collect::<Vec<_>>(), ["needed"]);
}
