//! What one Undo takes back: a click, a whole round, a pull.

use freshcoat_kit::{Mode, Recipe};
use freshcoat_model::{Like, Route};
use gpui::AsyncApp;

use crate::{
    stand::{ROUND, Stand},
    tests,
};

tests![
    a_whole_round_is_one_step,
    take_all_leaves_out_what_is_taken_already,
    a_pull_across_five_tiles_is_one_step,
    a_pull_that_begins_on_a_taken_one_takes_out,
    a_quick_hand_takes_everything_on_its_way,
    a_slow_pull_is_one_step_too,
    after_a_pull_every_click_is_a_step_of_its_own,
    a_pull_ends_when_another_page_comes,
    a_pull_ends_with_its_page,
];

/// Down the first column, and up the second.
const FIVE: [(usize, usize); 5] = [(0, 0), (0, 1), (0, 2), (0, 5), (0, 4)];
const TILES: [usize; 5] = [0, 1, 2, 4, 5];

fn open(cx: AsyncApp) -> Stand {
    let stand = Stand::open(Like::Nothing, cx);
    stand.pick("Velvet");
    stand
}

async fn a_whole_round_is_one_step(cx: AsyncApp) {
    let stand = open(cx);
    let before = stand.whole();
    stand.take_all();
    let made = stand.made().unwrap();
    let shown: Vec<(String, Recipe)> = stand.page(|page, _| page.round(0)).into_iter().map(|(name, recipe, _)| (name, recipe)).collect();
    assert_eq!((made.pictures.len(), stand.inside(&made)), (ROUND, shown), "in the order of the wall");
    assert_eq!(stand.taken(0).len(), ROUND);
    let with = stand.whole();
    assert!(stand.undo());
    assert_eq!(stand.whole(), before);
    assert!(stand.taken(0).is_empty() && stand.undo_title().is_none());
    assert!(stand.redo());
    assert_eq!(stand.whole(), with);
    assert_eq!(stand.taken(0).len(), ROUND);
}

async fn take_all_leaves_out_what_is_taken_already(cx: AsyncApp) {
    let stand = open(cx);
    [3, 9].into_iter().for_each(|tile| stand.click(0, tile));
    stand.take_all();
    assert_eq!(stand.made().unwrap().pictures.len(), ROUND, "none of them twice");
    let title = stand.undo_title();
    stand.take_all();
    assert_eq!((stand.made().unwrap().pictures.len(), stand.undo_title()), (ROUND, title), "nothing is left to take");
    assert!(stand.undo());
    assert_eq!(stand.taken(0), [3, 9]);
    stand.more();
    stand.take_all();
    assert_eq!((stand.taken(0), stand.taken(1).len()), (vec![3, 9], ROUND), "only the last round");
}

async fn a_pull_across_five_tiles_is_one_step(cx: AsyncApp) {
    let stand = open(cx);
    let before = stand.whole();
    stand.pull(&FIVE);
    stand.let_go();
    assert_eq!(stand.taken(0), TILES);
    let made = stand.made().unwrap();
    let shown: Vec<_> = FIVE.iter().map(|(_, tile)| stand.tile(0, *tile)).map(|(name, recipe, _)| (name, recipe)).collect();
    assert_eq!(stand.inside(&made), shown, "in the order of the pull");
    let with = stand.whole();
    assert!(stand.undo());
    assert_eq!(stand.whole(), before);
    assert!(stand.redo());
    assert_eq!(stand.whole(), with);
}

async fn a_pull_that_begins_on_a_taken_one_takes_out(cx: AsyncApp) {
    let stand = open(cx);
    [0, 1, 5, 9].into_iter().for_each(|tile| stand.click(0, tile));
    let before = stand.whole();
    stand.pull(&FIVE);
    stand.let_go();
    assert_eq!(stand.taken(0), [9], "the ones between them that weren't taken stay out");
    assert_eq!(stand.made().unwrap().pictures.len(), 1);
    assert!(stand.undo());
    assert_eq!(stand.whole(), before, "one step");
    assert_eq!(stand.taken(0), [0, 1, 5, 9]);
    // The other way round what is taken stays in.
    stand.pull(&[(0, 2), (0, 1), (0, 4)]);
    stand.let_go();
    assert_eq!(stand.taken(0), [0, 1, 2, 4, 5, 9]);
}

async fn a_quick_hand_takes_everything_on_its_way(cx: AsyncApp) {
    let stand = open(cx);
    stand.pull(&[(0, 1), (0, 13)]);
    stand.let_go();
    assert_eq!(stand.taken(0), [1, 4, 7, 10, 13], "the whole row in the middle");
    stand.more();
    let before = stand.taken(1);
    stand.pull(&[(0, 0)]);
    stand.let_go();
    assert_eq!((stand.taken(0), stand.taken(1)), (vec![0, 1, 4, 7, 10, 13], before));
}

/// As a mouse does it, each tile some frames after the one before. The steps are the page's own.
async fn a_slow_pull_is_one_step_too(cx: AsyncApp) {
    let stand = open(cx);
    let before = stand.whole();
    stand.go(|model, cx| model.begin_pull(cx));
    for tile in TILES {
        stand.click(0, tile);
        stand.wait(20).await;
    }
    stand.go(|model, cx| model.end_pull(cx));
    let with = stand.whole();
    assert_eq!(stand.taken(0), TILES);
    assert!(stand.undo());
    assert_eq!(stand.whole(), before);
    assert!(!stand.undo(), "there was only one");
    assert!(stand.redo());
    assert_eq!(stand.whole(), with);
}

async fn after_a_pull_every_click_is_a_step_of_its_own(cx: AsyncApp) {
    let stand = open(cx);
    stand.click(0, 14);
    stand.pull(&FIVE);
    stand.let_go();
    stand.click(0, 11);
    stand.click(0, 12);
    assert!(stand.undo());
    assert_eq!(stand.taken(0), [0, 1, 2, 4, 5, 11, 14]);
    assert!(stand.undo());
    assert_eq!(stand.taken(0), [0, 1, 2, 4, 5, 14]);
    assert!(stand.undo());
    assert_eq!(stand.taken(0), [14], "the click before the pull isn't part of it");
    // A second pull is another step.
    stand.pull(&[(0, 6), (0, 7)]);
    stand.let_go();
    stand.pull(&[(0, 9), (0, 10)]);
    stand.let_go();
    assert!(stand.undo());
    assert_eq!(stand.taken(0), [6, 7, 14]);
}

async fn a_pull_ends_when_another_page_comes(cx: AsyncApp) {
    let stand = open(cx);
    stand.pull(&FIVE);
    stand.open_over(Route::Settings);
    stand.go(|model, cx| model.new_collection("One", Vec::new(), Mode::Interval, cx));
    let with = stand.whole();
    stand.go(|model, cx| model.new_collection("Two", Vec::new(), Mode::Interval, cx));
    assert!(stand.undo());
    assert_eq!(stand.whole(), with, "two steps, not one");
    assert!(stand.undo());
    assert_eq!(stand.taken(0), [0, 1, 2, 4, 5]);
}

async fn a_pull_ends_with_its_page(cx: AsyncApp) {
    let stand = open(cx);
    stand.pull(&FIVE);
    stand.drop_page();
    let with = stand.whole();
    stand.go(|model, cx| model.new_collection("One", Vec::new(), Mode::Interval, cx));
    stand.go(|model, cx| model.new_collection("Two", Vec::new(), Mode::Interval, cx));
    assert!(stand.undo());
    assert!(stand.read(|model| model.collections().iter().any(|own| own.name == "One")), "two steps, not one");
    assert!(stand.undo());
    assert_eq!(stand.whole(), with);
}
