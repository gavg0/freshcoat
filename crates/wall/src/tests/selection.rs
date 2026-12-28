use std::collections::BTreeSet;

use gpui::Keystroke;

use crate::selection::{Key, LibrarySteps, PictureSelection};

fn order() -> Vec<String> {
    named(&["a", "b", "c", "d", "e", "f"])
}

fn named(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

fn chosen(selection: &PictureSelection) -> Vec<&str> {
    selection.ids().iter().map(String::as_str).collect()
}

#[test]
fn a_click_opens_until_something_is_chosen() {
    let mut selection = PictureSelection::default();
    // Whether the click opens the picture, and what is chosen after it.
    let mut click = |id: &str, command: bool, opens: bool, after: &[&str]| {
        assert_eq!(selection.click(id, command, false, &order()), opens);
        assert_eq!(chosen(&selection), after);
        assert_eq!(selection.anchor().is_none(), after.is_empty());
    };
    click("b", false, true, &[]);
    click("b", true, false, &["b"]);
    click("d", false, false, &["b", "d"]);
    click("b", false, false, &["d"]);
    click("d", true, false, &[]);
    click("d", false, true, &[]);
}

#[test]
fn shift_takes_everything_in_between() {
    let mut selection = PictureSelection::default();
    selection.click("b", true, false, &order());
    selection.click("e", false, true, &order());
    assert_eq!(chosen(&selection), ["b", "c", "d", "e"]);
    // From the same start in the other direction.
    selection.click("a", false, true, &order());
    assert_eq!(chosen(&selection), ["a", "b", "c", "d", "e"]);
    let mut fresh = PictureSelection::default();
    fresh.click("c", false, true, &order());
    assert!(chosen(&fresh) == ["c"] && fresh.anchor().is_some_and(|anchor| anchor == "c"));
    fresh.click("x", false, true, &order());
    assert_eq!(chosen(&fresh), ["c"]);
}

#[test]
fn a_rectangle_chooses_what_it_touches() {
    let mut before = PictureSelection::default();
    before.toggle("a");
    let mut selection = before.clone();
    selection.draw(&before, named(&["c", "d"]), false);
    assert_eq!(chosen(&selection), ["c", "d"]);
    // With cmd or shift it adds, and it gives back what it doesn't touch any more.
    selection.draw(&before, named(&["c", "d"]), true);
    selection.draw(&before, named(&["c"]), true);
    assert_eq!(chosen(&selection), ["a", "c"]);
    selection.draw(&before, Vec::new(), false);
    assert_eq!(selection, PictureSelection::default());
}

#[test]
fn what_is_out_of_sight_is_let_go() {
    let mut selection = PictureSelection::default();
    selection.all(&order());
    assert_eq!(selection.len(), 6);
    selection.keep(&named(&["b", "d"]));
    assert_eq!(selection.ids(), &BTreeSet::from(["b".to_owned(), "d".to_owned()]));
    assert_eq!(selection.anchor().map(String::as_str), Some("b"));
    selection.keep(&[]);
    assert_eq!(selection, PictureSelection::default());
}

#[test]
fn steps_go_round_and_deleting_moves_on() {
    let step = |from: &str, by: isize, place: usize| LibrarySteps::step(from, by, &order(), place).unwrap();
    assert_eq!((step("f", 1, 0), step("a", -1, 0), step("gone", 1, 0)), ("a".into(), "f".into(), "a".into()));
    assert_eq!(LibrarySteps::step("a", 1, &[], 0), None);
    let after = |id: &str, place: usize| LibrarySteps::after(id, &order(), place).unwrap();
    assert_eq!((after("c", 0), after("f", 0)), ("d".into(), "e".into()));
    assert_eq!(LibrarySteps::after("a", &named(&["a"]), 0), None);
    // "gone" stood between b and c, then behind the last one.
    assert_eq!((step("gone", 1, 2), step("gone", -1, 2)), ("c".into(), "b".into()));
    assert_eq!((step("gone", 1, 6), step("gone", -1, 6)), ("a".into(), "f".into()));
    assert_eq!((after("gone", 2), after("gone", 6)), ("c".into(), "f".into()));
    assert_eq!(LibrarySteps::after("gone", &[], 2), None);
}

#[test]
fn keys() {
    let key = |stroke: &'static str| Key::of(&Keystroke::parse(stroke).unwrap());
    assert_eq!([key("escape"), key("left"), key("right")], [Some(Key::Escape), Some(Key::Left), Some(Key::Right)]);
    assert_eq!([key("cmd-backspace"), key("cmd-a")], [Some(Key::Delete), Some(Key::All)]);
    assert_eq!([key("backspace"), key("a"), key("cmd-left"), key("shift-cmd-a")], [None; 4]);
}

#[test]
fn the_page_goes_on_only_at_the_edges() {
    use crate::choosing::pull;
    let height = 900.0;
    assert_eq!((pull(450.0, height), pull(124.0, height), pull(852.0, height)), (0.0, 0.0, 0.0));
    assert!(pull(100.0, height) < 0.0 && pull(100.0, height) > pull(60.0, height), "faster the closer it gets");
    assert!(pull(890.0, height) > pull(860.0, height) && pull(860.0, height) > 0.0);
    // Also far outside of the window.
    assert_eq!((pull(-4000.0, height), pull(9000.0, height)), (-16.0, 16.0));
}
