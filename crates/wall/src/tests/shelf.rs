use std::rc::Rc;

use freshcoat_kit::{Base, Mode, PhotoBase, PhotoBaseSource, PictureKind};
use freshcoat_render::MacAccent::{Blue, Graphite, Green, Red};

use super::{cover, hues, item};
use crate::shelf::{Cover, Filter, HUES, Item, Only, Shelf};

/// a and b are Freshcoat's, m is from macOS, f is a photo. a and m are dark, only a is in a collection.
fn shelf() -> Shelf {
    let photo = |id: &str, source: PhotoBaseSource| {
        let mut item = item(id);
        item.picture.recipe.base = Base::Photo(PhotoBase::new(source));
        item
    };
    let items = [
        Item { is_dark: Some(true), homes: vec!["First".into()], hues: hues(&[Red]), ..item("a") },
        Item { is_dark: Some(false), hues: hues(&[Red, Blue]), ..item("b") },
        Item { is_dark: Some(true), hues: hues(&[Graphite]), ..photo("m", PhotoBaseSource::Mac("Tree".into())) },
        photo("f", PhotoBaseSource::File("one.heic".into())),
    ];
    let painted = |id: &str, of: &[Option<freshcoat_render::Hues>]| Cover { hues: of.to_vec(), ..cover(id, Mode::Interval, of.len()) };
    let covers = [painted("reds", &[hues(&[Red]), hues(&[Red]), hues(&[Blue])]), painted("mixed", &[hues(&[Green]), None, None, None])];
    Shelf { covers: covers.map(Rc::new).into(), items: items.map(Rc::new).into(), is_measured: true }
}

fn ids(filter: Filter) -> Vec<String> {
    let shelf = shelf();
    let covers = shelf.covers(&filter).into_iter().map(|cover| cover.collection.id.clone());
    covers.chain(shelf.items(&filter).into_iter().map(|item| item.id().clone())).collect()
}

fn filter() -> Filter {
    Filter::default()
}

#[test]
fn one_kind_alone() {
    assert_eq!(ids(filter()), ["reds", "mixed", "a", "b", "m", "f"]);
    assert_eq!(ids(Filter { only: Only::Collections, ..filter() }), ["reds", "mixed"]);
    assert_eq!(ids(Filter { only: Only::Pictures, ..filter() }), ["a", "b", "m", "f"]);
}

#[test]
fn a_colour_finds_pictures_and_collections_that_have_a_third_of_it() {
    assert_eq!(ids(Filter { hue: Some(Red), ..filter() }), ["reds", "a", "b"]);
    assert_eq!(ids(Filter { hue: Some(Blue), ..filter() }), ["reds", "b"]);
    assert!(ids(Filter { hue: Some(Green), ..filter() }).is_empty());
    assert_eq!(ids(Filter { hue: Some(Graphite), only: Only::Pictures, ..filter() }), ["m"]);
    assert_eq!(HUES.len(), freshcoat_ui::theme::hues().len());
}

#[test]
fn filters_combine() {
    let pictures = Filter { only: Only::Pictures, ..filter() };
    assert_eq!(ids(Filter { kind: Some(PictureKind::Drawn), is_dark: Some(false), ..pictures.clone() }), ["b"]);
    assert_eq!(ids(Filter { is_loose: true, is_dark: Some(true), ..pictures.clone() }), ["m"]);
    // What isn't measured yet is neither dark nor bright.
    assert!(ids(Filter { kind: Some(PictureKind::Photo), is_dark: Some(false), ..pictures }).is_empty());
}

#[test]
fn a_count_is_what_a_click_would_show() {
    let filter = Filter { kind: Some(PictureKind::Drawn), is_dark: Some(false), ..filter() };
    let shelf = shelf();
    assert_eq!(shelf.count(&filter, |next| next.kind = None), 1);
    assert_eq!(shelf.count(&filter, |next| next.is_dark = Some(true)), 1);
    assert_eq!(shelf.count(&filter, |next| next.is_dark = None), 2);
    assert!(shelf.kinds(&filter) == PictureKind::ALL && shelf.has_tones(&filter) && shelf.has_loose(&filter));
    let one = Shelf { items: shelf.items[..1].to_vec(), ..Shelf::default() };
    assert!(one.kinds(&self::filter()).is_empty() && !one.has_tones(&self::filter()) && !one.has_loose(&self::filter()));
    // What is set can always be taken back.
    assert!(one.has_tones(&filter) && one.kinds(&filter) == [PictureKind::Drawn]);
}

#[test]
fn no_result_says_what_there_is_not() {
    let says = |filter: Filter, text: &str| assert_eq!(filter.nothing(), text);
    let of = |kind| Filter { kind: Some(kind), ..filter() };
    says(
        Filter { is_dark: Some(true), is_loose: true, ..of(PictureKind::Mac) },
        "There is no dark picture from macOS that is in no collection.",
    );
    says(Filter { is_dark: Some(false), ..of(PictureKind::Photo) }, "There is no bright photo of your own.");
    says(Filter { hue: Some(Green), ..filter() }, "There is no green picture.");
    says(Filter { hue: Some(Graphite), only: Only::Collections, ..filter() }, "There is no white, grey or black collection.");
}
