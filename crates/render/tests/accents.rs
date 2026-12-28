//! Whose accent is it: only the arithmetic. Nothing here asks macOS.

mod common;

use common::Library;
use freshcoat_render::{AccentMatch, AccentSetup, MacAccent};

const YELLOW: &str = "1.000000 0.937255 0.690196 Yellow";
const BLUE: &str = "0.698039 0.843137 1.000000 Blue";

/// Sets the accent for a picture as the engine does.
fn follow(now: &AccentSetup, last: Option<&AccentMatch>, picture: &str, accent: MacAccent) -> (AccentSetup, AccentMatch) {
    (now.with(accent, last), AccentMatch::next(picture, accent, last, now))
}

#[test]
fn yours_comes_back() {
    let mine = AccentSetup::new(Some(2), Some(YELLOW));
    let (now, last) = follow(&mine, None, "a", MacAccent::Blue);
    assert_eq!(now, AccentSetup::new(Some(4), None));
    let (now, last) = follow(&now, Some(&last), "b", MacAccent::Red);
    assert_eq!((now.accent, last.before.clone(), last.back(&now)), (Some(0), mine.clone(), Some(mine)));
    // Multicolour is nothing written at all.
    let (now, last) = follow(&AccentSetup::default(), None, "a", MacAccent::Blue);
    assert_eq!(last.back(&now), Some(AccentSetup::default()));
}

#[test]
fn what_you_pick_meanwhile_stays() {
    let (_, last) = follow(&AccentSetup::new(Some(2), None), None, "a", MacAccent::Blue);
    let picked = AccentSetup::new(Some(6), None);
    assert!(!last.is_up(&picked) && last.back(&picked).is_none());
    let (now, last) = follow(&picked, Some(&last), "b", MacAccent::Red);
    assert_eq!(last.back(&now), Some(picked));
}

#[test]
fn a_highlight_of_your_own_is_never_touched() {
    let own = "0.1 0.2 0.3 Other";
    let mine = AccentSetup::new(Some(2), Some(own));
    assert!(mine.has_own_highlight() && !AccentSetup::new(Some(2), Some(YELLOW)).has_own_highlight());
    let (now, last) = follow(&mine, None, "a", MacAccent::Red);
    assert_eq!(now, AccentSetup::new(Some(0), Some(own)));
    assert_eq!(last.back(&now), Some(mine));

    // The app's accent can be the one your highlight goes with. It is still yours.
    for accent in [None, Some(6)] {
        let mine = AccentSetup::new(accent, Some(BLUE));
        let (now, last) = follow(&mine, None, "a", MacAccent::Blue);
        let (now, last) = follow(&now, Some(&last), "b", MacAccent::Red);
        assert_eq!(now.highlight.as_deref(), Some(BLUE));
        assert_eq!(last.back(&now), Some(mine));
    }

    // One picked while the app's accent was up stays, one taken away too.
    let mine = AccentSetup::new(Some(2), Some(own));
    let (now, last) = follow(&mine, None, "a", MacAccent::Red);
    assert_eq!(last.back(&AccentSetup { highlight: None, ..now }), Some(AccentSetup::new(Some(2), None)));
}

#[test]
fn the_match_is_on_disk() {
    let library = Library::new();
    let folder = &library.0;
    assert!(AccentMatch::read(folder).is_none());
    let mine = AccentSetup::new(None, Some(BLUE));
    let last = AccentMatch::next("abc", MacAccent::Graphite, None, &mine);
    last.write(folder).expect("a file");
    let text = std::fs::read_to_string(folder.desktop().join("accent.json")).expect("a file");
    assert_eq!(text, format!(r#"{{"before":{{"highlight":"{BLUE}"}},"picture":"abc","set":-1}}"#));
    assert_eq!(AccentMatch::read(folder).as_ref(), Some(&last));
    AccentMatch::remove(folder);
    assert!(AccentMatch::read(folder).is_none());
}

#[test]
fn numbers_of_macos() {
    for accent in MacAccent::ALL {
        assert_eq!(MacAccent::from_raw_value(accent.raw_value()), Some(accent));
        assert!(accent.highlight().ends_with(accent.title()));
    }
    assert_eq!(MacAccent::from_raw_value(9), None);
}
