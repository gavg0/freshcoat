//! Clicks as they come from a hand: nothing is set by one that was meant for what lay there before.

use freshcoat_render::Face;
use freshcoat_welcome::scene::Scene;
use gpui::AsyncApp;

use crate::stand::Stand;

crate::tests![
    one_more_click_on_continue_sets_nothing,
    whoever_moves_or_waits_can_pick,
    bringing_the_window_to_the_front_picks_nothing,
    neither_does_a_click_on_the_title_bar,
    a_second_click_on_a_picture_doesnt_meet_the_button,
    a_second_click_on_undo_doesnt_pick_again,
    coming_back_points_at_nothing_the_hand_isnt_over,
    the_words_wait_for_the_picture_they_are_written_on,
];

/// Where Continue was, and a column is now.
const CONTINUE: [f32; 2] = [0.91, 0.91];

async fn arrived(cx: AsyncApp) -> Stand {
    let stand = Stand::new(None, cx).await;
    stand.moves(CONTINUE);
    stand.frames(0.2, -0.2);
    stand.frames(0.05, 0.0);
    stand
}

async fn one_more_click_on_continue_sets_nothing(cx: AsyncApp) {
    let stand = arrived(cx).await;
    for _ in 0..5 {
        stand.clicks(CONTINUE);
        assert_eq!((stand.says(), stand.state().has_something_set()), ((false, false), false));
        stand.frames(0.4, 0.0);
    }
}

async fn whoever_moves_or_waits_can_pick(cx: AsyncApp) {
    let stand = arrived(cx.clone()).await;
    stand.moves([0.88, 0.8]);
    stand.clicks([0.88, 0.8]);
    assert!(stand.says().0, "moved");
    let stand = arrived(cx).await;
    stand.frames(0.7, 0.0);
    stand.clicks(CONTINUE);
    assert!(stand.says().0, "waited");
}

async fn bringing_the_window_to_the_front_picks_nothing(cx: AsyncApp) {
    let stand = arrived(cx).await;
    stand.frames(0.7, 0.0);
    stand.presses(CONTINUE, true);
    assert_eq!((stand.says(), stand.state().has_something_set()), ((false, false), false));
    stand.clicks(CONTINUE);
    assert!(stand.says().0);
}

async fn neither_does_a_click_on_the_title_bar(cx: AsyncApp) {
    let stand = arrived(cx).await;
    stand.frames(0.8, 0.0);
    let bar = [0.9, 0.01];
    stand.moves(bar);
    for _ in 0..2 {
        stand.clicks(bar);
        stand.frames(0.7, 0.0);
    }
    assert_eq!((stand.says(), stand.state().has_something_set()), ((false, false), false));
}

async fn a_second_click_on_a_picture_doesnt_meet_the_button(cx: AsyncApp) {
    let stand = arrived(cx).await;
    stand.frames(0.7, 0.0);
    stand.clicks(CONTINUE);
    assert_eq!(stand.frames(0.5, 0.0).button, None);
    stand.clicks(CONTINUE);
    assert_eq!(stand.frames(0.5, 0.0).button, None, "every click begins the wait anew");
    assert!(stand.frames(0.2, 0.0).button.is_some());
    assert_eq!(stand.says(), (true, true));
}

async fn a_second_click_on_undo_doesnt_pick_again(cx: AsyncApp) {
    let stand = arrived(cx).await;
    stand.frames(0.7, 0.0);
    stand.clicks(CONTINUE);
    stand.frames(1.5, 0.0);
    stand.undo();
    stand.frames(0.5, 0.0);
    stand.clicks(CONTINUE);
    assert_eq!(stand.says(), (false, false));
    // The picture has run back by now.
    stand.frames(1.0, 0.0);
    stand.clicks(CONTINUE);
    assert_eq!(stand.says(), (true, true));
}

async fn coming_back_points_at_nothing_the_hand_isnt_over(cx: AsyncApp) {
    let stand = arrived(cx).await;
    let pointed = |stand: &Stand| stand.desk(|desk, _| desk.pointed());
    stand.moves([0.6, 0.93]);
    stand.frames(0.5, 0.0);
    assert!(pointed(&stand).is_some());
    stand.desk(|desk, cx| desk.leave(cx));
    stand.frames(0.2, -0.2);
    stand.frames(0.5, 0.0);
    assert_eq!(pointed(&stand), None);
}

async fn the_words_wait_for_the_picture_they_are_written_on(cx: AsyncApp) {
    let stand = arrived(cx).await;
    assert_eq!(stand.frames(0.7, 0.0).title[0], "Pick one");
    stand.clicks(CONTINUE);
    let mut last = Vec::new();
    for _ in 0..90 {
        let said = stand.frames(0.016, 0.0);
        last = said.title;
        let is_wide = match said.face {
            Face::Strips(_, strips) => strips.iter().any(|strip| strip.right - strip.left > 0.9 && strip.comes > 0.9),
            face => matches!(face, Face::Picture(_)),
        };
        assert!(last.is_empty() || is_wide);
        assert!(!last.is_empty() || stand.note().is_none(), "the small line has the same ink");
    }
    assert_eq!(last[0], "It\u{2019}s on your");
}
