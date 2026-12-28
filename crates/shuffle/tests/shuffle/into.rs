//! "Keep into": for what is kept from then on, and what the notice offers for the rest.

use std::fs;

use freshcoat_kit::Mode;
use gpui::AsyncApp;

use crate::{
    desk::{Desk, GLASS, POSTERS},
    tests,
};

tests!(
    only_new_ones_go_to_the_chosen_collection,
    the_ones_before_move_along_and_come_back_where_they_were,
    a_single_one_moves_by_its_name,
    nothing_is_offered_when_nothing_would_move,
    the_offer_leaves_out_what_was_deleted_since,
    another_choice_takes_the_offer_away,
    out_of_a_collection_into_the_library_only,
    taking_one_out_after_a_move_takes_it_out_of_both,
    a_move_that_couldnt_be_saved_changes_nothing,
    a_move_that_couldnt_leave_changes_nothing,
);

fn said(text: &str, action: &str) -> Option<(String, String)> {
    Some((text.into(), action.into()))
}

/// Three kept in Posters, before one it had already, and nothing is said.
fn three_in_posters(cx: AsyncApp) -> (Desk, Vec<String>) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    desk.keep_into(POSTERS);
    (0..3).for_each(|at| _ = desk.keep(at));
    let last = desk.has_already(&desk.tile(9));
    desk.model(|model, cx| {
        model.add(&[last], POSTERS, None, cx);
        model.dismiss_notice(cx);
    });
    let ids = desk.kept_ids();
    (desk, ids)
}

async fn only_new_ones_go_to_the_chosen_collection(cx: AsyncApp) {
    let (desk, ids) = three_in_posters(cx);
    let before = desk.members(POSTERS);
    desk.keep_into(GLASS);
    assert_eq!(desk.said(), said("New ones go to Glass Works", "Move these 3 too"));
    assert_eq!(desk.members(POSTERS), before);
    desk.keep(5);
    let new = desk.kept_ids().last().expect("it was kept").clone();
    assert!(desk.members(GLASS).ends_with(&[new]) && !desk.members(GLASS).contains(&ids[0]));
    assert_eq!(desk.members(POSTERS), before);
}

async fn the_ones_before_move_along_and_come_back_where_they_were(cx: AsyncApp) {
    let (desk, ids) = three_in_posters(cx);
    let before = [POSTERS, GLASS].map(|id| desk.members(id));
    desk.keep_into(GLASS);
    desk.press_notice();
    assert_eq!(desk.said(), said("3 pictures moved to Glass Works", "Undo"));
    assert!(desk.members(GLASS).ends_with(&ids) && !desk.members(POSTERS).iter().any(|id| ids.contains(id)));
    desk.press_notice();
    assert_eq!([POSTERS, GLASS].map(|id| desk.members(id)), before);
    // New ones still go to the place that was chosen, and the offer can be had again.
    desk.keep_into(GLASS);
    assert_eq!(desk.said(), said("New ones go to Glass Works", "Move these 3 too"));
}

async fn a_single_one_moves_by_its_name(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    desk.keep(0);
    let name = desk.kept().remove(0).name;
    desk.keep_into(POSTERS);
    assert_eq!(desk.said(), said("New ones go to Posters", "Move it too"));
    desk.press_notice();
    assert_eq!(desk.said(), said(&format!("{name} moved to Posters"), "Undo"));
    assert!(desk.members(POSTERS).ends_with(&desk.kept_ids()));
}

async fn nothing_is_offered_when_nothing_would_move(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    desk.keep_into(POSTERS);
    assert_eq!(desk.said(), None);
    let there = desk.has_already(&desk.tile(3));
    desk.model(|model, cx| model.add(std::slice::from_ref(&there), GLASS, None, cx));
    desk.keep(3);
    desk.model(|model, cx| model.dismiss_notice(cx));
    let before = [POSTERS, GLASS].map(|id| desk.members(id));
    desk.keep_into(GLASS);
    assert_eq!(desk.said(), None);
    assert_eq!([POSTERS, GLASS].map(|id| desk.members(id)), before);
}

async fn the_offer_leaves_out_what_was_deleted_since(cx: AsyncApp) {
    let (desk, ids) = three_in_posters(cx);
    let delete = |id: &str| {
        desk.model(|model, cx| {
            let picture = model.picture(id).expect("it is there").clone();
            assert!(model.unkeep(&picture, cx));
        });
    };
    delete(&ids[0]);
    desk.keep_into(GLASS);
    assert_eq!(desk.said(), said("New ones go to Glass Works", "Move these 2 too"));
    delete(&ids[1]);
    let name = desk.model(|model, _| model.picture(&ids[2]).expect("it is there").name.clone());
    desk.press_notice();
    assert_eq!(desk.said(), said(&format!("{name} moved to Glass Works"), "Undo"));
    assert!(desk.members(GLASS).ends_with(&ids[2..]) && !desk.members(GLASS).contains(&ids[1]));
}

async fn another_choice_takes_the_offer_away(cx: AsyncApp) {
    let (desk, _) = three_in_posters(cx);
    desk.keep_into(GLASS);
    desk.keep_into(POSTERS);
    assert_eq!(desk.said(), None);
    let made = desk.model(|model, cx| model.new_collection("New", Vec::new(), Mode::Interval, cx).id);
    desk.keep_into(GLASS);
    desk.keep_into(&made);
    assert_eq!(desk.said(), said("New ones go to New", "Move these 3 too"));
}

async fn out_of_a_collection_into_the_library_only(cx: AsyncApp) {
    let (desk, ids) = three_in_posters(cx);
    let before = desk.members(POSTERS);
    desk.keep_nowhere_else();
    assert_eq!(desk.said(), said("New ones go to the library only", "Move these 3 too"));
    desk.press_notice();
    assert_eq!(desk.said(), said("3 pictures are only in the library now", "Undo"));
    assert!(!desk.members(POSTERS).iter().any(|id| ids.contains(id)) && ids.iter().all(|id| desk.has_picture(id)));
    desk.press_notice();
    assert_eq!(desk.members(POSTERS), before);
}

async fn taking_one_out_after_a_move_takes_it_out_of_both(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    let there = desk.has_already(&desk.tile(3));
    desk.keep_into(POSTERS);
    desk.keep(3);
    desk.keep_into(GLASS);
    desk.press_notice();
    assert!(desk.members(GLASS).contains(&there) && !desk.members(POSTERS).contains(&there));
    // Undo brings it back into the first one, and it is still known that it was put there from here.
    desk.press_notice();
    assert!(!desk.members(GLASS).contains(&there) && desk.members(POSTERS).contains(&there));
    desk.take_out(&there);
    assert!(!desk.members(POSTERS).contains(&there) && desk.has_picture(&there));
}

async fn a_move_that_couldnt_be_saved_changes_nothing(cx: AsyncApp) {
    let (desk, ids) = three_in_posters(cx);
    let before = [POSTERS, GLASS].map(|id| desk.members(id));
    desk.keep_into(GLASS);
    let full = desk.full(false);
    desk.press_notice();
    desk.assert_problem();
    assert_eq!([POSTERS, GLASS].map(|id| desk.members(id)), before);
    drop(full);
    desk.keep_into(GLASS);
    desk.press_notice();
    assert!(desk.members(GLASS).ends_with(&ids) && !desk.members(POSTERS).contains(&ids[0]));
}

async fn a_move_that_couldnt_leave_changes_nothing(cx: AsyncApp) {
    let (desk, _) = three_in_posters(cx);
    let before = [POSTERS, GLASS].map(|id| desk.members(id));
    // A folder in its place: only this one can't be written.
    let file = desk.model(|model, _| model.folder.collection_file(POSTERS));
    fs::remove_file(&file).unwrap();
    fs::create_dir_all(&file).unwrap();
    desk.keep_into(GLASS);
    desk.press_notice();
    desk.assert_problem();
    assert_eq!([POSTERS, GLASS].map(|id| desk.members(id)), before);
}
