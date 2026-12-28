//! What is taken stays, whatever happens to the wall around it.

use freshcoat_kit::{Hue, Wish};
use freshcoat_model::Like;
use gpui::AsyncApp;

use crate::{
    stand::{ROUND, Stand},
    tests,
};

tests![
    another_colour_keeps_what_was_taken,
    another_wildness_keeps_what_was_taken,
    a_round_before_the_last_one_never_changes,
    every_window_takes_and_pulls,
];

type Shown = Vec<(String, freshcoat_kit::Recipe, bool)>;

fn shown(stand: &Stand, round: usize) -> Shown {
    stand.page(|page, _| page.round(round))
}

/// With two taken and another wish.
fn wished(stand: &Stand, hue: Option<Hue>, wild: f32) -> (Shown, Shown) {
    [3, 8].into_iter().for_each(|tile| stand.click(0, tile));
    let (before, whole, title) = (shown(stand, 0), stand.whole(), stand.undo_title());
    stand.page(|page, cx| page.wish_for(hue, wild, cx));
    assert_eq!((stand.page(|page, _| page.rounds()), stand.taken(0)), (1, vec![3, 8]));
    assert_eq!((stand.whole(), stand.undo_title()), (whole, title), "the collection doesn't change");
    let after = shown(stand, 0);
    for (at, (was, is)) in before.iter().zip(&after).enumerate() {
        assert_eq!(was == is, [3, 8].contains(&at), "{at}: {} and {}", was.0, is.0);
        assert_eq!(was.1 == is.1, [3, 8].contains(&at), "{at}: {} looks the same", is.0);
    }
    let names: std::collections::HashSet<_> = after.iter().map(|(name, ..)| name).collect();
    assert_eq!(names.len(), ROUND);
    (before, after)
}

async fn another_colour_keeps_what_was_taken(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    stand.pick("Rain");
    let (before, _) = wished(&stand, Some(Hue::Green), Wish::MIDDLE);
    // One that is taken out now follows the next wish.
    stand.click(0, 3);
    stand.page(|page, cx| page.wish_for(Some(Hue::Pink), Wish::MIDDLE, cx));
    assert_ne!(stand.tile(0, 3).1, before[3].1);
    assert_eq!(stand.tile(0, 8), before[8]);
    // It is another picture, so it can be taken too, and Undo brings back the one that was there.
    stand.click(0, 3);
    assert_eq!(stand.taken(0), [3, 8]);
    assert!(stand.undo() && stand.undo());
    let kept = stand.inside(&stand.made().unwrap());
    assert_eq!(kept.iter().map(|(name, _)| name).collect::<Vec<_>>(), [&before[3].0, &before[8].0]);
}

async fn another_wildness_keeps_what_was_taken(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    stand.pick("Rain");
    wished(&stand, None, 0.95);
}

async fn a_round_before_the_last_one_never_changes(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    stand.pick("Rain");
    stand.more();
    let (first, last) = (shown(&stand, 0), shown(&stand, 1));
    stand.page(|page, cx| page.wish_for(Some(Hue::Red), 0.8, cx));
    assert_eq!(shown(&stand, 0), first);
    assert_ne!(shown(&stand, 1), last);
}

/// `fit`, which a window that changes its size calls, needs a window. `roll.rs` tests what it does to the rounds.
async fn every_window_takes_and_pulls(cx: AsyncApp) {
    let stand = Stand::new(cx);
    let before = stand.whole();
    for size in [(900.0, 600.0), (1060.0, 700.0), (1440.0, 900.0), (2560.0, 1080.0), (2560.0, 1440.0)] {
        stand.visit(Like::Nothing, size);
        stand.pick("Rain");
        let count = shown(&stand, 0).len();
        stand.pull(&[(0, 0), (0, 1), (0, 2)]);
        stand.let_go();
        assert_eq!(stand.taken(0), [0, 1, 2], "{size:?}");
        stand.more();
        stand.take_all();
        assert_eq!((stand.taken(0).len(), stand.taken(1).len()), (3, count), "{size:?}");
        assert!(stand.undo() && stand.undo());
        assert_eq!(stand.whole(), before, "{size:?}");
        stand.leave();
    }
}
