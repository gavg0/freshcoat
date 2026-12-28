//! Every setting changes only what is meant, at once, and Undo brings back exactly what was.

use freshcoat_kit::{Mode, Showing};
use freshcoat_library::{LibraryPage, What};
use freshcoat_render::MacAccent;
use gpui::{AsyncApp, Context};

use crate::{stand::Stand, tests};

tests!(
    each_setting_changes_only_its_own,
    several_steps_have_one_way_back,
    settings_of_a_pick_leave_the_desktop_alone,
    a_picked_picture_becomes_a_collection_and_is_the_picture_again,
    the_picture_that_is_on_becomes_a_collection_that_is_on,
    what_was_changed_since_then_stays,
    the_accent_and_the_lock_screen,
);

type Step = fn(&mut LibraryPage, &mut Context<LibraryPage>);

async fn each_setting_changes_only_its_own(cx: AsyncApp) {
    let steps: [(&str, Step); 6] = [
        ("single", |page, cx| page.set_mode(Mode::Single, cx)),
        ("sun", |page, cx| page.set_mode(Mode::Sun, cx)),
        ("longer", |page, cx| page.step_interval(1, cx)),
        ("shorter", |page, cx| page.step_interval(-1, cx)),
        ("random", |page, cx| page.set_random(true, cx)),
        ("dark", |page, cx| {
            let is_on = page.shown().on.collection.as_ref().is_some_and(|one| one.dark_only);
            page.set_dark_only(!is_on, cx);
        }),
    ];
    for is_on in [true, false] {
        for (name, step) in steps {
            let stand = Stand::new(1, cx.clone());
            let other = stand.go(|model, cx| model.new_collection("Other", stand.ids[2..6].to_vec(), Mode::Interval, cx).id);
            let meant = if is_on { stand.desk.clone() } else { other };
            stand.pick(&Showing::Collection(meant.clone()));
            let before = stand.whole();
            stand.page(step);
            let after = stand.whole();
            assert_eq!(after.pictures, before.pictures, "{name}");
            for (id, one) in &after.collections {
                assert_eq!(*id == meant, *one != before.collections[id], "{name}: {}", one.name);
            }
            let (mut now, was) = (after.collections[&meant].clone(), &before.collections[&meant]);
            match name {
                "single" => (now.mode, now.single) = (was.mode, was.single.clone()),
                // Each light gets one of its pictures.
                "sun" => (now.mode, now.sun) = (was.mode, was.sun.clone()),
                "longer" | "shorter" => now.interval.minutes = was.interval.minutes,
                "random" => now.interval.random = was.interval.random,
                _ => now.dark_only = was.dark_only,
            }
            assert_eq!(now, *was, "{name} changed something else");
            let showing = |state: &freshcoat_kit::DesktopState| state.shared.as_ref().map(|running| running.showing.clone());
            assert_eq!(showing(&after.state), showing(&before.state), "{name}: the same is on");
            stand.undo();
            assert_eq!(stand.whole().collections, before.collections, "{name} comes back");
            assert_eq!(showing(&stand.whole().state), showing(&before.state));
        }
    }
}

async fn several_steps_have_one_way_back(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    for _ in 0..4 {
        stand.page(|page, cx| page.step_interval(1, cx));
    }
    assert!(stand.own(&stand.desk).interval.minutes > before.collections[&stand.desk].interval.minutes);
    stand.undo();
    assert_eq!(stand.whole().collections, before.collections);
    // Up to the end and further: it stops there, and nothing breaks.
    for _ in 0..60 {
        stand.page(|page, cx| page.step_interval(1, cx));
    }
    let most = stand.own(&stand.desk).interval.minutes;
    stand.page(|page, cx| page.step_interval(1, cx));
    assert_eq!(stand.own(&stand.desk).interval.minutes, most);
}

async fn settings_of_a_pick_leave_the_desktop_alone(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let other = stand.go(|model, cx| model.new_collection("Other", stand.ids[2..6].to_vec(), Mode::Interval, cx).id);
    let (state, up) = (stand.whole().state, stand.read(|model| model.showing(None).map(|now| now.slot.clone())));
    stand.pick(&Showing::Collection(other.clone()));
    stand.page(|page, cx| {
        page.set_mode(Mode::Sun, cx);
        page.set_mode(Mode::Interval, cx);
        page.step_interval(2, cx);
        page.set_random(true, cx);
        page.set_dark_only(true, cx);
    });
    assert_eq!(stand.whole().state, state);
    assert_eq!(stand.read(|model| model.showing(None).map(|now| now.slot.clone())), up);
    assert_eq!(stand.what(), (What::Picked, Some(Showing::Collection(other))), "it stays on top");
}

async fn a_picked_picture_becomes_a_collection_and_is_the_picture_again(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    stand.pick(&stand.picture(6));
    stand.page(|page, cx| page.set_mode(Mode::Single, cx));
    assert_eq!(stand.whole(), before, "it is Single already");
    stand.page(|page, cx| page.set_mode(Mode::Sun, cx));
    let (what, Some(Showing::Collection(made))) = stand.what() else { panic!("{:?}", stand.what()) };
    assert_eq!(what, What::Picked);
    assert_eq!((stand.own(&made).pictures, stand.own(&made).mode), (vec![stand.ids[6].clone()], Mode::Sun));
    assert_eq!(stand.whole().state, before.state, "the desktop stays as it is");
    stand.undo();
    assert_eq!(stand.what(), (What::Picked, Some(stand.picture(6))));
    assert_eq!(stand.whole(), before);
}

async fn the_picture_that_is_on_becomes_a_collection_that_is_on(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    stand.go(|model, cx| model.set(stand.picture(6), None, cx));
    let before = stand.whole();
    stand.page(|page, cx| page.set_mode(Mode::Interval, cx));
    let (what, Some(Showing::Collection(made))) = stand.what() else { panic!("{:?}", stand.what()) };
    assert_eq!((what, stand.on(None)), (What::On, Some(Showing::Collection(made))));
    assert_eq!(stand.page(|page, _| page.shown().picture().cloned()), Some(stand.ids[6].clone()), "the same picture is up");
    stand.undo();
    assert_eq!(stand.whole(), before);
    assert_eq!(stand.what(), (What::On, Some(stand.picture(6))));
}

async fn what_was_changed_since_then_stays(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    stand.page(|page, cx| page.set_random(true, cx));
    assert!(stand.go(|model, cx| model.add(&stand.ids[6..7], &stand.desk, None, cx)));
    stand.undo();
    let own = stand.own(&stand.desk);
    assert_eq!((own.pictures.len(), own.interval.random), (5, false), "only the order comes back");
}

async fn the_accent_and_the_lock_screen(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    stand.page(|page, cx| page.use_accent(MacAccent::Red, cx));
    assert_eq!(stand.driver.accents.borrow().last(), Some(&MacAccent::Red));
    stand.undo();
    assert_eq!(stand.driver.accent.get(), Some(MacAccent::Blue), "the one from before");
    stand.driver.accent.set(None);
    stand.page(|page, cx| page.use_accent(MacAccent::Red, cx));
    assert_eq!(stand.driver.accent.get(), Some(MacAccent::Red));
    stand.undo();
    assert_eq!(stand.driver.accent.get(), None, "Multicolour is no accent, and comes back all the same");
    stand.go(|model, cx| model.adjust_lock_screen(true, cx));
    assert!(stand.read(|model| model.moves_on_lock_screen()));
    stand.undo();
    assert!(!stand.read(|model| model.moves_on_lock_screen()));
    assert_eq!(stand.whole(), before);
}
