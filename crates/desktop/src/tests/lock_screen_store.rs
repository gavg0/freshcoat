//! The store's shapes, written by hand after what macOS 26 and 27 keep in it.

use objc2_foundation::NSPropertyListFormat;

use super::{
    fake::*,
    store::{Store, Wish},
    *,
};
use crate::plist::{self, Dict, Value};

const BUILT_IN: &str = "AAAAAAAA-0000-4000-8000-000000000001";
const OTHER: &str = "BBBBBBBB-0000-4000-8000-000000000002";
const NOW: f64 = 1_800_000_000.0;

fn root(parts: Vec<(&str, Value)>) -> Dict {
    parts.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()
}

fn own() -> Value {
    individual(IMAGE, BEFORE)
}

fn none() -> Value {
    Value::Dict(Dict::new())
}

fn read(root: &Dict) -> Store {
    Store::read(&store_bytes(root, NSPropertyListFormat::BinaryFormat_v1_0)).expect("a store")
}

fn dict(store: &Store) -> Dict {
    let bytes = store.bytes().expect("bytes");
    plist::parse(&bytes).and_then(|value| value.dict().cloned()).expect("a dictionary")
}

fn at<'a>(root: &'a Dict, path: &[&str]) -> Option<&'a Value> {
    let (last, before) = path.split_last()?;
    before.iter().try_fold(root, |dict, key| dict.get(*key)?.dict())?.get(*last)
}

fn wish(displays: &[&str], others: &[&str], has_main: bool) -> Wish {
    let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
    Wish { displays: ids(displays), others: ids(others), has_main, at: NOW }
}

fn chosen(root: &Dict, wish: &Wish) -> Dict {
    let store = read(root).choose(wish).expect("as expected").expect("something to change");
    assert_eq!(store.choose(wish), Ok(None), "once is enough");
    dict(&store)
}

/// One display, shared Spaces, as macOS 27 has it.
fn one_display() -> Dict {
    root(vec![
        ("AllSpacesAndDisplays", idle_only()),
        ("SystemDefault", own()),
        ("Displays", entry([(BUILT_IN, own())])),
        ("Spaces", entry([("", space(Some(own()), &[(BUILT_IN, own())])), ("two", space(Some(own()), &[(BUILT_IN, own())]))])),
    ])
}

/// Two displays, each with Spaces of its own. The one of the other display has a record for the built-in one too.
fn two_displays() -> Dict {
    let both = [(BUILT_IN, own()), (OTHER, own())];
    root(vec![
        ("AllSpacesAndDisplays", idle_only()),
        ("SystemDefault", own()),
        ("Displays", entry(both.clone())),
        ("Spaces", entry([("one", space(Some(own()), &both)), ("side", space(Some(own()), &both))])),
    ])
}

#[test]
fn one_display_is_chosen_on_every_space_and_nothing_else_changes() {
    let before = one_display();
    let after = chosen(&before, &wish(&[BUILT_IN], &[], true));
    let store = read(&after);
    for space in [Some(""), Some("two"), Some("one made tomorrow"), None] {
        assert!(store.is_ours(space, BUILT_IN), "{space:?}");
    }
    let record = at(&after, &["Spaces", "two", "Displays", BUILT_IN]).and_then(Value::dict).unwrap();
    let choices = at(record, &["Desktop", "Content", "Choices"]).and_then(Value::list).unwrap();
    let choice = [
        ("Provider", Value::Text("dev.gavg.freshcoat.live".into())),
        ("Files", Value::List(vec![])),
        ("Configuration", Value::Data(b"freshcoat".into())),
    ];
    assert_eq!(choices, [entry(choice)]);
    assert_eq!(at(record, &["Desktop", "Content", "EncodedOptionValues"]), Some(&Value::Data(b"options".into())));
    assert_eq!(at(record, &["Desktop", "LastSet"]), Some(&Value::Date(NOW)));
    assert_eq!(at(record, &["Desktop", "LastUse"]), Some(&Value::Date(BEFORE)));
    // The screen saver, and "Show on all Spaces", which having a desktop there would switch on.
    let old = at(&before, &["Spaces", "two", "Displays", BUILT_IN]).and_then(Value::dict).unwrap();
    assert_eq!(record.get("Idle"), old.get("Idle"));
    assert_eq!(after.get("AllSpacesAndDisplays"), before.get("AllSpacesAndDisplays"));
    assert_eq!(after.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
}

#[test]
fn another_display_keeps_its_wallpaper() {
    let before = two_displays();
    let after = chosen(&before, &wish(&[BUILT_IN], &[OTHER], true));
    let store = read(&after);
    for space in [Some("one"), Some("side"), None] {
        assert!(store.is_ours(space, BUILT_IN) && !store.is_ours(space, OTHER), "{space:?}");
    }
    assert_eq!(at(&after, &["Displays", OTHER]), at(&before, &["Displays", OTHER]));
    // Only the other one: what counts for all displays stays.
    let after = chosen(&before, &wish(&[OTHER], &[BUILT_IN], false));
    assert_eq!(after.get("SystemDefault"), before.get("SystemDefault"));
    assert_eq!(at(&after, &["Spaces", "one", "Default"]), at(&before, &["Spaces", "one", "Default"]));
    assert!(read(&after).is_ours(Some("side"), OTHER) && !read(&after).is_ours(Some("side"), BUILT_IN));
    // Both, one after the other, are the same as both at once.
    let both = chosen(&after, &wish(&[BUILT_IN, OTHER], &[], true));
    assert_eq!(both, chosen(&before, &wish(&[BUILT_IN, OTHER], &[], true)));
}

#[test]
fn a_display_that_only_had_what_all_have_keeps_it() {
    // On all Spaces, and nothing said about single displays.
    let before = root(vec![("AllSpacesAndDisplays", own()), ("SystemDefault", own()), ("Displays", none()), ("Spaces", none())]);
    let store = read(&chosen(&before, &wish(&[BUILT_IN], &[OTHER], true)));
    assert!(store.is_ours(None, BUILT_IN) && store.is_ours(Some("any"), BUILT_IN));
    assert!(!store.is_ours(None, OTHER) && !store.is_ours(Some("any"), OTHER));
    // The same where a Space says something for all displays.
    let before = root(vec![("SystemDefault", own()), ("Spaces", entry([("one", space(Some(own()), &[]))]))]);
    let store = read(&chosen(&before, &wish(&[BUILT_IN], &[OTHER], true)));
    assert!(store.is_ours(Some("one"), BUILT_IN) && !store.is_ours(Some("one"), OTHER) && !store.is_ours(None, OTHER));
}

#[test]
fn a_display_that_is_away_finds_its_wallpaper_again() {
    // Shown on all Spaces, and the one that is unplugged has records from before that.
    let mut before = two_displays();
    before.insert("AllSpacesAndDisplays".into(), individual("com.apple.wallpaper.choice.aerials", BEFORE - 100.0));
    let Some(Value::Dict(spaces)) = before.get_mut("Spaces") else { panic!("Spaces") };
    spaces.insert("alone".into(), space(Some(own()), &[(BUILT_IN, own())]));
    let store = read(&chosen(&before, &wish(&[BUILT_IN], &[], true)));
    for space in [None, Some("one"), Some("side"), Some("alone")] {
        assert!(store.is_ours(space, BUILT_IN), "{space:?}");
        assert_eq!(store.chosen(space, OTHER).map(|chosen| chosen.provider).as_deref(), Some(IMAGE), "{space:?}");
    }
}

#[test]
fn what_another_display_keeps_is_set_later_than_freshcoat() {
    let mut before = two_displays();
    before.insert("AllSpacesAndDisplays".into(), own());
    let after = chosen(&before, &wish(&[BUILT_IN], &[OTHER], true));
    let set_at = |path: &[&str]| match at(&after, path) {
        Some(Value::Date(at)) => *at,
        other => panic!("{other:?}"),
    };
    let everywhere = set_at(&["AllSpacesAndDisplays", "Desktop", "LastSet"]);
    assert_eq!(everywhere, NOW);
    for path in [&["Displays", OTHER, "Desktop", "LastSet"][..], &["Spaces", "one", "Displays", OTHER, "Desktop", "LastSet"]] {
        assert!(set_at(path) > everywhere);
    }
}

#[test]
fn another_display_keeps_a_screen_saver_of_its_own() {
    let saver = || part("a screen saver of its own", BEFORE);
    let idle = || entry([("Type", Value::Text("idle".into())), ("Idle", saver())]);
    let before = root(vec![
        ("SystemDefault", linked(IMAGE)),
        ("Displays", entry([(BUILT_IN, own()), (OTHER, idle())])),
        ("Spaces", entry([("one", space(Some(own()), &[(OTHER, idle())]))])),
    ]);
    let after = chosen(&before, &wish(&[BUILT_IN], &[OTHER], true));
    for path in [&["Displays", OTHER][..], &["Spaces", "one", "Displays", OTHER]] {
        let record = at(&after, path).and_then(Value::dict).unwrap();
        assert_eq!(record.get("Idle"), Some(&saver()), "{path:?}");
        assert_eq!(record.get("Type"), Some(&Value::Text("individual".into())));
        assert_eq!(record.keys().collect::<Vec<_>>(), ["Desktop", "Idle", "Type"]);
    }
    assert!(!read(&after).is_ours(None, OTHER) && !read(&after).is_ours(Some("one"), OTHER));
}

#[test]
fn shown_on_all_spaces_it_stays_that_way() {
    let before =
        root(vec![("AllSpacesAndDisplays", own()), ("SystemDefault", own()), ("Displays", entry([(BUILT_IN, own())])), ("Spaces", none())]);
    let store = read(&chosen(&before, &wish(&[BUILT_IN], &[], true)));
    assert!(store.is_ours(Some("any"), BUILT_IN) && store.is_ours(Some("any"), "a display bought tomorrow"));
}

#[test]
fn a_linked_record_is_split_and_the_screen_saver_keeps_the_old_picture() {
    let before = root(vec![("SystemDefault", linked(IMAGE)), ("Displays", entry([(BUILT_IN, linked(IMAGE))])), ("Spaces", none())]);
    let after = chosen(&before, &wish(&[BUILT_IN], &[], true));
    for path in [&["SystemDefault"][..], &["Displays", BUILT_IN]] {
        let record = at(&after, path).and_then(Value::dict).unwrap();
        assert_eq!(record.get("Type"), Some(&Value::Text("individual".into())));
        assert_eq!(record.get("Idle"), Some(&part(IMAGE, BEFORE)));
        assert_eq!(record.keys().collect::<Vec<_>>(), ["Desktop", "Idle", "Type"]);
        assert!(read(&after).is_ours(None, BUILT_IN));
    }
}

#[test]
fn a_record_with_only_a_screen_saver_gets_a_desktop() {
    let before = root(vec![("SystemDefault", own()), ("Displays", entry([(BUILT_IN, idle_only()), (OTHER, own())]))]);
    let after = chosen(&before, &wish(&[BUILT_IN], &[OTHER], false));
    let record = at(&after, &["Displays", BUILT_IN]).and_then(Value::dict).unwrap();
    assert_eq!(record.get("Type"), Some(&Value::Text("individual".into())));
    assert_eq!(record.get("Idle"), idle_only().dict().unwrap().get("Idle"));
    assert!(read(&after).is_ours(None, BUILT_IN));
    assert!(!after.contains_key("Spaces"), "nothing is made that isn't needed");
}

#[test]
fn how_a_desktop_is_written_is_learnt_from_a_linked_record_too() {
    let before = root(vec![("SystemDefault", linked(IMAGE)), ("Displays", entry([(BUILT_IN, idle_only())]))]);
    let after = chosen(&before, &wish(&[BUILT_IN], &[], false));
    assert!(read(&after).is_ours(None, BUILT_IN));
    assert_eq!(at(&after, &["Displays", BUILT_IN, "Idle"]), idle_only().dict().unwrap().get("Idle"));
}

#[test]
fn a_display_macos_has_nothing_for_yet_gets_records() {
    let after = chosen(&two_displays(), &wish(&["new"], &[BUILT_IN, OTHER], false));
    let store = read(&after);
    assert!([None, Some("one"), Some("side")].iter().all(|space| store.is_ours(*space, "new") && !store.is_ours(*space, OTHER)));
}

#[test]
fn a_folder_of_changing_pictures_stops_changing() {
    let mut before = one_display();
    let Some(Value::Dict(displays)) = before.get_mut("Displays") else { panic!("displays") };
    let mut own = individual(IMAGE, BEFORE);
    let desktop = |record: &mut Value| -> *mut Dict {
        let Value::Dict(record) = record else { panic!("a record") };
        let Some(Value::Dict(desktop)) = record.get_mut("Desktop") else { panic!("a desktop") };
        let Some(Value::Dict(content)) = desktop.get_mut("Content") else { panic!("a content") };
        content
    };
    // SAFETY: points into `own`, which nothing else touches here.
    unsafe { (*desktop(&mut own)).insert("Shuffle".into(), entry([("Interval", Value::Int(3600))])) };
    displays.insert(BUILT_IN.into(), own);
    let after = chosen(&before, &wish(&[BUILT_IN], &[], true));
    assert_eq!(at(&after, &["Displays", BUILT_IN, "Desktop", "Content", "Shuffle"]), Some(&Value::Text("$null".into())));
}

#[test]
fn it_is_written_as_it_was_read() {
    for format in [NSPropertyListFormat::XMLFormat_v1_0, NSPropertyListFormat::BinaryFormat_v1_0] {
        let before = store_bytes(&one_display(), format);
        let store = Store::read(&before).unwrap();
        assert_eq!(store.bytes().unwrap().get(..6), before.get(..6));
        let after = store.choose(&wish(&[BUILT_IN], &[], true)).unwrap().unwrap().bytes().unwrap();
        assert_eq!(after.get(..6), before.get(..6));
        assert!(Store::read(&after).unwrap().has_ours() && !store.has_ours());
    }
}

#[test]
fn what_isnt_a_store_is_left_alone() {
    for bytes in [&b""[..], b"no property list", b"{}"] {
        assert_eq!(Store::read(bytes), None);
    }
    let store = |parts| Store::read(&store_bytes(&root(parts), NSPropertyListFormat::BinaryFormat_v1_0));
    assert_eq!(store(vec![("Something", own())]), None);
    assert_eq!(store(vec![("Displays", Value::Text("elsewhere".into()))]), None);
    let wish = wish(&[BUILT_IN], &[], true);
    // Nothing to learn from how a desktop is written.
    assert!(store(vec![("Displays", none())]).unwrap().choose(&wish).is_err());
    assert!(store(vec![("SystemDefault", idle_only())]).unwrap().choose(&wish).is_err());
    assert!(store(vec![("SystemDefault", own()), ("Displays", entry([(BUILT_IN, Value::Int(1))]))]).unwrap().choose(&wish).is_err());
    assert!(store(vec![("SystemDefault", own()), ("Spaces", entry([("one", Value::Int(1))]))]).unwrap().choose(&wish).is_err());
}

#[test]
fn whose_it_is_says_the_closest_record() {
    let ours = || individual(PROVIDER, NOW);
    let store = read(&root(vec![
        ("SystemDefault", ours()),
        ("Displays", entry([(BUILT_IN, ours())])),
        ("Spaces", entry([("one", space(Some(ours()), &[(BUILT_IN, own())])), ("two", space(Some(own()), &[]))])),
    ]));
    assert!(!store.is_ours(Some("one"), BUILT_IN));
    assert!(store.is_ours(Some("two"), BUILT_IN) && store.is_ours(None, BUILT_IN));
    assert!(store.is_ours(Some("one"), OTHER) && !store.is_ours(Some("two"), OTHER));
    assert_eq!(store.chosen(Some("one"), BUILT_IN).map(|chosen| (chosen.provider, chosen.at)), Some((IMAGE.to_owned(), BEFORE)));
}

#[test]
fn what_was_picked_for_all_spaces_later_counts() {
    // macOS keeps the records of single displays from before.
    let mut before = one_display();
    before.insert("AllSpacesAndDisplays".into(), individual("com.apple.wallpaper.choice.aerials", NOW - 100.0));
    let store = read(&before);
    let provider = |store: &Store, display| store.chosen(Some("two"), display).map(|chosen| chosen.provider);
    assert_eq!(provider(&store, BUILT_IN).as_deref(), Some("com.apple.wallpaper.choice.aerials"));
    let after = read(&chosen(&before, &wish(&[BUILT_IN], &[OTHER], true)));
    assert!(after.is_ours(Some("two"), BUILT_IN) && after.is_ours(None, BUILT_IN));
    assert_eq!(provider(&after, OTHER).as_deref(), Some("com.apple.wallpaper.choice.aerials"));
    // Freshcoat's own old records don't hide a pick either.
    let mut before = dict(&after);
    before.insert("AllSpacesAndDisplays".into(), individual(IMAGE, NOW + 100.0));
    assert!(!read(&before).is_ours(Some("two"), BUILT_IN));
    let again = read(&before).choose(&Wish { at: NOW + 200.0, ..wish(&[BUILT_IN], &[], true) }).unwrap().unwrap();
    assert!(again.is_ours(Some("two"), BUILT_IN) && again.is_ours(None, BUILT_IN));
}

#[test]
fn it_says_which_picture_was_set() {
    let file = std::path::Path::new("/Users/me/Bilder/Blaue Stunde \u{fc}ber #3.heic");
    let store = read(&root(vec![("Displays", entry([(BUILT_IN, picture_of(file, NOW)), (OTHER, own())]))]));
    assert_eq!(store.chosen(None, BUILT_IN).and_then(|chosen| chosen.file).as_deref(), Some(file));
    assert_eq!(store.chosen(None, OTHER).map(|chosen| chosen.file), Some(None), "not written as macOS does it");
}

#[test]
fn it_says_which_landscape_moves() {
    let id = "4C108785-A7BA-422E-9C79-B0129F1D5550";
    let displays = entry([(BUILT_IN, moving(id)), (OTHER, own()), ("odd", moving("../../secret"))]);
    let on_a_space = space(None, &[(OTHER, moving(id))]);
    let store = read(&root(vec![("Displays", displays), ("Spaces", entry([("one", on_a_space)]))]));
    assert_eq!(store.landscape(None, BUILT_IN).as_deref(), Some(id));
    assert_eq!(store.landscape(None, OTHER), None, "a picture");
    assert_eq!(store.landscape(Some("one"), OTHER).as_deref(), Some(id), "the Space it is on");
    assert_eq!(store.landscape(None, "odd"), None, "no name of a file");
}

#[test]
fn empty_records_stay_empty_and_dont_stop_anything() {
    let mut before = one_display();
    before.insert("AllSpacesAndDisplays".into(), none());
    let Some(Value::Dict(spaces)) = before.get_mut("Spaces") else { panic!("Spaces") };
    spaces.insert("empty".into(), space(Some(none()), &[(BUILT_IN, none())]));
    let Value::Dict(mut half) = idle_only() else { panic!("a record") };
    half.insert("Desktop".into(), none());
    spaces.insert("half".into(), space(Some(own()), &[(BUILT_IN, Value::Dict(half))]));
    let after = chosen(&before, &wish(&[BUILT_IN], &[], true));
    let store = read(&after);
    for space in ["", "two", "empty", "half"] {
        assert!(store.is_ours(Some(space), BUILT_IN), "{space:?}");
    }
    assert_eq!(at(&after, &["AllSpacesAndDisplays"]), Some(&none()));
    assert_ne!(at(&after, &["Spaces", "empty", "Displays", BUILT_IN]), Some(&none()));
    assert_eq!(at(&after, &["Spaces", "half", "Displays", BUILT_IN, "Type"]).and_then(Value::text), Some("individual"));
}
