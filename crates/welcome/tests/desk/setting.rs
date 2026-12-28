use freshcoat_desktop::LoginItemStatus;
use freshcoat_render::Face;
use gpui::AsyncApp;

use crate::stand::{COATS, GLASS, METAL, Stand, collection};

crate::tests![
    set_puts_it_on_every_display,
    undo_leaves_a_new_desktop_alone_again,
    undo_says_that_nobody_knows_what_was_there,
    undo_brings_back_the_collection_from_before,
    undo_brings_back_what_each_display_had,
    what_is_on_already_says_so,
    undo_is_only_for_what_was_set_here,
    what_was_set_elsewhere_since_ends_undo,
    a_collection_that_goes_can_still_be_undone,
    every_collection_is_there_the_smallest_first,
    the_wall_stays_while_one_of_them_floods_the_window,
    undo_does_nothing_while_it_fades_out,
    a_photo_that_is_gone_is_not_offered,
    a_column_floods_with_what_it_puts_on_the_desktop,
    a_column_floods_the_window_and_runs_back_into_its_place,
    the_name_of_what_is_pointed_at_takes_the_place_of_the_title,
    another_one_can_be_picked_after_undo,
    a_place_found_meanwhile_stays,
    a_problem_is_said_once,
    going_on_without_a_pick_changes_nothing,
];

fn on_all(id: &str) -> Vec<Option<String>> {
    vec![Some(id.to_owned()); 3]
}

async fn set_puts_it_on_every_display(cx: AsyncApp) {
    let stand = Stand::new(Some(collection(COATS)), cx).await;
    let changes = stand.driver.changes.get();
    assert_eq!(stand.says(), (false, false));
    stand.choose(METAL);
    assert_eq!(stand.says(), (true, true));
    assert_eq!(stand.shows(), on_all(METAL));
    assert_eq!(stand.state().shared.map(|running| running.showing), Some(collection(METAL)));
    assert!(stand.driver.changes.get() > changes, "the desktop was told");
}

async fn undo_leaves_a_new_desktop_alone_again(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    let before = stand.state();
    stand.choose(METAL);
    // The engine has kept a copy of what was there by now.
    stand.go(|model, cx| model.refresh(cx));
    let changes = stand.driver.changes.get();
    stand.undo();
    assert_eq!((stand.state(), stand.says()), (before, (false, false)));
    assert!(stand.driver.own_wallpapers.borrow().is_empty(), "your own wallpaper was put back");
    assert!(stand.driver.changes.get() > changes);
    assert_eq!(stand.notice(), None);
}

async fn undo_says_that_nobody_knows_what_was_there(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    stand.driver.own_wallpapers.borrow_mut().clear();
    let before = stand.state();
    stand.choose(METAL);
    stand.status(None);
    stand.undo();
    assert_eq!(stand.state(), before);
    assert!(stand.notice().is_some_and(|(text, _)| text.contains("what was there before")), "{:?}", stand.notice());
}

async fn undo_brings_back_the_collection_from_before(cx: AsyncApp) {
    let stand = Stand::new(Some(collection(COATS)), cx).await;
    let before = stand.state();
    stand.choose(METAL);
    let changes = stand.driver.changes.get();
    stand.undo();
    assert_eq!((stand.state(), stand.says()), (before, (false, false)));
    assert_eq!(stand.shows(), on_all(COATS));
    assert!(stand.driver.changes.get() > changes, "the desktop was told");
    assert_eq!(stand.driver.own_wallpapers.borrow().len(), 3, "your own wallpaper isn't touched");
}

async fn undo_brings_back_what_each_display_had(cx: AsyncApp) {
    let stand = Stand::new(Some(collection(COATS)), cx).await;
    stand.go(|model, cx| {
        model.set_separate(true, cx);
        model.set(collection(GLASS), Some("38"), cx);
    });
    let (before, shown) = (stand.state(), stand.shows());
    assert_ne!(shown, on_all(COATS));
    stand.choose(METAL);
    assert_eq!(stand.shows(), [&[Some(METAL.to_owned())], &shown[1..]].concat(), "as Home sets it");
    stand.undo();
    assert_eq!((stand.state(), stand.shows()), (before, shown));
}

async fn what_is_on_already_says_so(cx: AsyncApp) {
    let stand = Stand::new(Some(collection(METAL)), cx).await;
    let (before, changes) = (stand.state(), stand.driver.changes.get());
    assert!(stand.note().is_some_and(|note| note.contains("Liquid Metal is on your desktop")));
    stand.choose(METAL);
    assert_eq!(stand.says(), (true, false));
    stand.undo();
    assert_eq!((stand.state(), stand.driver.changes.get()), (before, changes), "neither of them does anything");
}

async fn undo_is_only_for_what_was_set_here(cx: AsyncApp) {
    let stand = Stand::new(Some(collection(COATS)), cx).await;
    stand.choose(METAL);
    // From the menu bar, while the introduction is open.
    stand.go(|model, cx| model.set_home(collection(GLASS), cx));
    assert_eq!(stand.says(), (false, false));
}

async fn what_was_set_elsewhere_since_ends_undo(cx: AsyncApp) {
    let stand = Stand::new(Some(collection(COATS)), cx).await;
    stand.choose(METAL);
    stand.go(|model, cx| model.set_home(collection(GLASS), cx));
    let before = stand.state();
    // From the menu bar too: before that came another one than before Set.
    stand.go(|model, cx| model.set_home(collection(METAL), cx));
    assert_eq!(stand.says(), (false, false));
    stand.go(|model, cx| model.set_home(collection(GLASS), cx));
    stand.choose(METAL);
    stand.undo();
    assert_eq!(stand.state(), before);
}

fn delete(stand: &Stand, id: &str) {
    stand.go(|model, cx| {
        std::fs::remove_file(model.folder.collection_file(id)).expect("it was there");
        model.refresh(cx);
        assert!(model.collection(id).is_none());
    });
}

async fn a_collection_that_goes_can_still_be_undone(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    let before = stand.state();
    stand.choose(METAL);
    delete(&stand, METAL);
    assert_eq!(stand.says(), (true, true));
    stand.undo();
    assert_eq!((stand.state(), stand.says()), (before, (false, false)));
}

/// The collections of the wall.
fn offers(stand: &Stand) -> Vec<String> {
    stand.desk(|desk, _| desk.offers().into_iter().map(|(id, _)| id).collect())
}

async fn every_collection_is_there_the_smallest_first(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    let before = offers(&stand);
    let count = |id: &String| stand.read(|model| model.collection(id).expect("it is there").shows().len());
    assert_eq!(before.len(), stand.read(|model| model.collections().len()));
    assert!(before.iter().map(count).is_sorted(), "{before:?}");
    delete(&stand, METAL);
    let after = offers(&stand);
    assert!(after.len() == before.len() - 1 && !after.iter().any(|id| id == METAL), "{after:?}");
    stand.go(|model, cx| {
        for collection in model.collections().to_vec() {
            std::fs::remove_file(model.folder.collection_file(&collection.id)).expect("it was there");
        }
        model.refresh(cx);
    });
    assert!(offers(&stand).is_empty());
    let said = stand.frames(1.0, 0.0);
    assert!(said.button.is_some() && matches!(said.face, Face::Picture(_)), "nothing to pick, and still a picture and a way out");
    stand.choose(METAL);
    assert_eq!(stand.says(), (false, false), "one that is gone can't be set");
}

async fn the_wall_stays_while_one_of_them_floods_the_window(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    let before = offers(&stand);
    stand.choose(METAL);
    delete(&stand, GLASS);
    assert_eq!(offers(&stand), before);
    stand.undo();
    assert!(!offers(&stand).iter().any(|id| id == GLASS));
}

async fn a_column_floods_the_window_and_runs_back_into_its_place(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    stand.frames(1.0, 0.0);
    let [left, right, _] = stand.desk(|desk, _| desk.column(METAL)).expect("it has a column");
    let strips = |face: Face| match face {
        Face::Strips(under, strips) if *under == Face::Black => strips.iter().map(|strip| (strip.left, strip.right)).collect(),
        _ => Vec::new(),
    };
    assert_eq!(stand.frames(0.0, 0.0).face, Face::Black);
    stand.choose(METAL);
    let first = strips(stand.frames(0.0, 0.0).face);
    assert!((first[0].0 - left).abs() < 0.02 && (first[0].1 - right).abs() < 0.02, "{first:?} out of {left}..{right}");
    assert!(matches!(stand.frames(1.0, 0.0).face, Face::Picture(_)));
    stand.undo();
    assert_eq!(strips(stand.frames(0.2, 0.0).face).len(), 1);
    assert_eq!(stand.frames(1.0, 0.0).face, Face::Black);
}

async fn the_name_of_what_is_pointed_at_takes_the_place_of_the_title(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    stand.frames(0.3, 0.0);
    assert_eq!(stand.frames(0.0, 0.0).title[0], "Pick one");
    let at = stand.middle(METAL);
    stand.moves(at);
    stand.frames(0.1, 0.0);
    assert_eq!(stand.desk(|desk, _| desk.pointed()).as_deref(), Some("Liquid Metal"));
    assert!(stand.frames(0.0, 0.0).title.is_empty() && stand.note().is_none());
    stand.moves([0.5, 0.2]);
    stand.frames(0.1, 0.0);
    assert_eq!((stand.desk(|desk, _| desk.pointed()), stand.frames(0.0, 0.0).title.len()), (None, 2));
}

async fn undo_does_nothing_while_it_fades_out(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    stand.choose(METAL);
    stand.frames(2.0, 0.0);
    let set = stand.state();
    // On the way back to the scene before, or after "Open Freshcoat".
    stand.frames(0.05, -0.1);
    stand.desk(|desk, cx| desk.undo(cx));
    assert_eq!((stand.state(), stand.says()), (set, (true, true)));
    stand.undo();
    assert!(!stand.state().has_something_set());
}

async fn a_photo_that_is_gone_is_not_offered(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    stand.loses_photos(METAL);
    assert!(offers(&stand).len() > 4 && !offers(&stand).iter().any(|id| id == METAL));
}

async fn a_column_floods_with_what_it_puts_on_the_desktop(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    for (id, recipe) in stand.desk(|desk, _| desk.offers()) {
        stand.choose(&id);
        let shown = stand.read(|model| model.recipe(&model.showing(None).expect("something is on").slot));
        assert_eq!(shown.as_ref(), Some(&*recipe), "{id}");
        stand.undo();
    }
}

async fn another_one_can_be_picked_after_undo(cx: AsyncApp) {
    let stand = Stand::new(Some(collection(COATS)), cx).await;
    let before = stand.state();
    stand.choose(METAL);
    stand.undo();
    stand.choose(GLASS);
    assert_eq!((stand.says(), stand.shows()), ((true, true), on_all(GLASS)));
    stand.undo();
    assert_eq!((stand.says(), stand.state()), ((false, false), before));
}

async fn a_place_found_meanwhile_stays(cx: AsyncApp) {
    let stand = Stand::new(Some(collection(COATS)), cx).await;
    stand.choose(METAL);
    let place = freshcoat_kit::Place::new("Lisbon", 38.72, -9.14);
    stand.go(|model, cx| model.set_place(Some(place.clone()), cx));
    stand.undo();
    assert_eq!((stand.state().place, stand.shows()), (Some(place), on_all(COATS)));
}

async fn a_problem_is_said_once(cx: AsyncApp) {
    let stand = Stand::new(Some(collection(COATS)), cx).await;
    stand.status(Some("macOS didn't take the picture"));
    assert_eq!(stand.notice(), None, "that isn't about this one");
    stand.status(None);
    stand.choose(METAL);
    stand.status(Some("macOS didn't take the picture"));
    assert_eq!(stand.notice(), Some(("macOS didn't take the picture".to_owned(), true)));
    stand.go(|model, cx| model.dismiss_notice(cx));
    stand.status(Some("macOS didn't take the picture"));
    assert_eq!(stand.notice(), None);
}

async fn going_on_without_a_pick_changes_nothing(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    let (before, changes) = (stand.state(), stand.driver.changes.get());
    assert_eq!(stand.note(), None);
    for shown in [true, false, true] {
        stand.desk(|desk, cx| desk.switches().clone().update(cx, |switches, cx| switches.show(shown, cx)));
    }
    stand.undo();
    assert_eq!((stand.state(), stand.driver.changes.get(), stand.says()), (before, changes, (false, false)));
    assert_eq!((stand.login.status.get(), stand.driver.moves_on_lock_screen.get()), (LoginItemStatus::Off, None));
}
