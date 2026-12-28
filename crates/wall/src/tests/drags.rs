//! Dragging pictures and collections about, and taking what a collection suggests.

use freshcoat_kit::{Mode, PictureID, Showing};
use freshcoat_model::DraggedOut;
use gpui::{ExternalDragPayload, TestAppContext};

use super::page::Desk;
use crate::{Key, hand::Lifts};

const MIDDLE: (f64, f64) = (0.5, 0.5);
const SIDE: (f64, f64) = (0.9, 0.5);

fn collection(id: &str) -> Showing {
    Showing::Collection(id.into())
}

fn pictures(desk: &mut Desk, of: &str) -> Vec<PictureID> {
    desk.go(|model, _| model.collection(of).expect("it is there").pictures.clone())
}

/// Three that aren't in it, chosen.
fn chosen(desk: &mut Desk, not_in: &str) -> Vec<PictureID> {
    let known = pictures(desk, not_in);
    desk.wall(|wall, cx| {
        let ids: Vec<_> = wall.memory.order().iter().filter(|id| !known.contains(id)).take(3).cloned().collect();
        ids.iter().for_each(|id| wall.choose(|selection| selection.toggle(id), cx));
        ids
    })
}

#[gpui::test]
fn one_of_the_chosen_ones_takes_all_of_them_along(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let [a, ..] = desk.collections();
    let ids = chosen(&mut desk, &a);
    let (one, into) = (Showing::Picture(ids[1].clone()), collection(&a));
    desk.holds(&one, &into, MIDDLE);
    let held = desk.wall(|wall, cx| (wall.hand.ids.clone(), ids.iter().all(|id| wall.is_in_hand(id, cx))));
    assert_eq!(held, (vec![ids[1].clone(), ids[0].clone(), ids[2].clone()], true));
    desk.lets_go(&into, MIDDLE);
    assert!(!desk.is_dragging());
    let now = pictures(&mut desk, &a);
    assert!(now.len() == 6 && ids.iter().all(|id| now.contains(id)));
}

#[gpui::test]
fn one_that_isnt_chosen_goes_alone(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let [a, ..] = desk.collections();
    let ids = chosen(&mut desk, &a);
    let other = desk.wall(|wall, _| wall.memory.order().iter().find(|id| !ids.contains(id)).cloned()).expect("another");
    desk.holds(&Showing::Picture(other.clone()), &collection(&a), MIDDLE);
    assert_eq!(desk.wall(|wall, _| wall.hand.ids.clone()), [other]);
}

#[gpui::test]
fn escape_puts_pictures_back(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let [a, ..] = desk.collections();
    let ids = chosen(&mut desk, &a);
    let into = collection(&a);
    desk.holds(&Showing::Picture(ids[0].clone()), &into, MIDDLE);
    assert!(desk.wall(|wall, cx| wall.press(Key::Escape, false, cx)));
    desk.passes(32);
    assert!(!desk.is_dragging() && desk.wall(|wall, _| wall.hand.flight.is_some()), "it flies back");
    desk.lets_go(&into, MIDDLE);
    desk.passes(800);
    assert!(desk.wall(|wall, _| wall.hand.flight.is_none() && wall.memory.chosen().len() == 3), "they are still chosen");
    assert_eq!(pictures(&mut desk, &a).len(), 3);
}

#[gpui::test]
fn a_collection_goes_to_the_place_its_gap_is(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let [a, _, c] = desk.collections();
    assert_eq!(desk.names(), ["A", "B", "C"]);
    desk.holds(&collection(&a), &collection(&c), SIDE);
    desk.lets_go(&collection(&c), SIDE);
    assert_eq!(desk.names(), ["B", "C", "A"]);
    assert_eq!(pictures(&mut desk, &c).len(), 3);
    desk.go(|model, cx| model.undo(cx));
    assert_eq!(desk.names(), ["A", "B", "C"]);
}

#[gpui::test]
fn escape_puts_a_collection_back(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let [a, _, c] = desk.collections();
    desk.holds(&collection(&a), &collection(&c), SIDE);
    assert!(desk.wall(|wall, cx| wall.press(Key::Escape, false, cx)));
    desk.passes(32);
    assert!(!desk.is_dragging() && desk.wall(|wall, _| wall.sorting.is_none()));
    desk.lets_go(&collection(&c), SIDE);
    assert_eq!(desk.names(), ["A", "B", "C"]);
}

#[gpui::test]
fn in_the_middle_of_another_one_its_pictures_go_in(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let [a, b, _] = desk.collections();
    desk.holds(&collection(&a), &collection(&b), MIDDLE);
    assert!(desk.wall(|wall, _| wall.takes_sorted(&b)));
    desk.lets_go(&collection(&b), MIDDLE);
    assert_eq!((pictures(&mut desk, &a).len(), pictures(&mut desk, &b).len()), (3, 6));
    assert_eq!(desk.names(), ["A", "B", "C"]);
}

#[gpui::test]
fn what_leaves_the_window_is_every_picture_as_a_file(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let [a, ..] = desk.collections();
    let ids = chosen(&mut desk, &a);
    let count = |desk: &mut Desk, is_alone: bool| {
        let (id, wall) = (ids[0].clone(), desk.wall.downgrade());
        let recipe = desk.go(|model, _| model.picture(&id).expect("it is there").recipe.clone());
        let lifts = Lifts::new(&id, &recipe, wall);
        let lifts = if is_alone { lifts.alone() } else { lifts };
        assert!(lifts.payload().is_none(), "nothing is dragged yet");
        desk.cx.update(|_, cx| _ = lifts.begin(gpui::Point::default(), cx));
        desk.cx.run_until_parked();
        let Some(ExternalDragPayload::Files(files)) = lifts.payload() else { panic!("files") };
        assert!(files.entries().iter().all(|(file, is_folder)| file.exists() && !is_folder));
        files.entries().len()
    };
    assert_eq!((count(&mut desk, false), count(&mut desk, true)), (3, 1));
    assert!(desk.cx.update(|_, cx| DraggedOut::new(&[], &desk.model, cx)).payload().is_none());
}

#[gpui::test]
fn a_suggested_picture_goes_in_and_out_and_the_others_stay(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let id = desk.go(|model, cx| model.new_collection("Fresh", Vec::new(), Mode::Interval, cx).id);
    desk.passes(100);
    let before = desk.go(|model, _| model.pictures().len());
    let state = |desk: &mut Desk| {
        let known = desk.go(|model, _| model.collection(&id).cloned()).expect("it is there");
        desk.wall(|wall, _| wall.offers_of(&id).iter().map(|offer| (offer.recipe.clone(), offer.is_in(&known))).collect::<Vec<_>>())
    };
    let first = state(&mut desk);
    assert!(first.len() == 5 && first.iter().all(|(_, is_in)| !is_in));
    for index in [1, 3] {
        desk.wall(|wall, cx| wall.take_offer(&id, index, cx));
    }
    desk.passes(100);
    let now = state(&mut desk);
    assert!(now.iter().zip(&first).all(|(now, first)| now.0 == first.0), "they stay where they are");
    assert_eq!(now.iter().map(|(_, is_in)| *is_in).collect::<Vec<_>>(), [false, true, false, true, false]);
    assert_eq!((pictures(&mut desk, &id).len(), desk.go(|model, _| model.pictures().len())), (2, before + 2));

    desk.wall(|wall, cx| wall.take_offer(&id, 1, cx));
    assert_eq!((pictures(&mut desk, &id).len(), desk.go(|model, _| model.pictures().len())), (1, before + 1));
    desk.go(|model, cx| model.undo(cx));
    assert_eq!((pictures(&mut desk, &id).len(), desk.go(|model, _| model.pictures().len())), (2, before + 2));
}
