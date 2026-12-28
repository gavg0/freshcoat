//! What the top shows, and what happens to the desktop when.

use freshcoat_kit::{Mode, Showing};
use freshcoat_library::What;
use freshcoat_model::WallpaperDrag;
use gpui::AsyncApp;

use crate::{stand::Stand, tests};

tests!(
    picking_never_changes_the_desktop,
    what_is_on_is_never_picked,
    putting_on_and_undo,
    a_deleted_pick_is_gone_from_the_top,
    deleting_what_is_on_and_undo,
    one_each_reaches_only_the_chosen_display,
    a_display_that_is_unplugged_gives_its_place_to_the_main_one,
    dropped_on_a_display_it_is_on_there,
    one_of_the_next_ones,
    nothing_on_and_nothing_there,
    an_empty_collection_cannot_be_put_on,
);

async fn picking_never_changes_the_desktop(cx: AsyncApp) {
    let stand = Stand::new(3, cx);
    let (before, asked) = (stand.whole(), stand.driver.changes.get());
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
    let collections = stand.read(|model| model.collections().iter().map(|one| Showing::Collection(one.id.clone())).collect::<Vec<_>>());
    for showing in collections.into_iter().chain((0..8).map(|at| stand.picture(at))) {
        stand.pick(&showing);
        let expected = if showing == stand.desk() { What::On } else { What::Picked };
        assert_eq!(stand.what(), (expected, Some(showing)));
    }
    stand.page(|page, cx| page.pick(None, cx));
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
    assert_eq!(stand.whole(), before);
    assert_eq!(stand.driver.changes.get(), asked, "macOS wasn't asked for anything");
    assert_eq!(stand.notice(), None);
}

async fn what_is_on_is_never_picked(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    stand.pick(&stand.desk());
    assert_eq!(stand.what().0, What::On);
    let picked = stand.page(|page, cx| page.wall().read(cx).picked.clone());
    assert_eq!(picked, None);
    // Put on somewhere else, from the menu bar for example.
    stand.pick(&stand.picture(6));
    stand.go(|model, cx| model.set(stand.picture(6), None, cx));
    assert_eq!(stand.what(), (What::On, Some(stand.picture(6))));
}

async fn putting_on_and_undo(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    stand.page(|page, cx| page.put_on(cx));
    assert_eq!(stand.whole(), before, "with nothing picked there is nothing to put on");
    stand.pick(&stand.picture(6));
    stand.page(|page, cx| page.put_on(cx));
    assert_eq!(stand.on(None), Some(stand.picture(6)));
    assert_eq!(stand.what(), (What::On, Some(stand.picture(6))));
    stand.undo();
    assert_eq!(stand.whole(), before, "Undo brings back everything");
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
}

async fn a_deleted_pick_is_gone_from_the_top(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    stand.pick(&stand.picture(6));
    stand.go(|model, cx| model.delete_from_library(&stand.ids[6..7], cx));
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
    stand.undo();
    assert_eq!(stand.whole(), before);
    let made = stand.go(|model, cx| model.new_collection("Late", stand.ids[4..6].to_vec(), Mode::Sun, cx));
    let with_it = stand.whole();
    stand.pick(&Showing::Collection(made.id.clone()));
    stand.go(|model, cx| model.delete_collection(&made.id, cx));
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
    stand.undo();
    assert_eq!(stand.whole(), with_it);
}

async fn deleting_what_is_on_and_undo(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    stand.go(|model, cx| model.delete_collection(&stand.desk, cx));
    assert_ne!(stand.what(), (What::On, Some(stand.desk())), "it isn't shown as if it were still there");
    let title = stand.page(|page, _| page.shown().title.clone());
    assert!(!title.is_empty());
    stand.undo();
    assert_eq!(stand.whole(), before);
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
}

async fn one_each_reaches_only_the_chosen_display(cx: AsyncApp) {
    let stand = Stand::new(3, cx);
    stand.page(|page, cx| page.set_each(true, cx));
    let before = stand.whole();
    stand.page(|page, cx| page.choose_display(Some("studio"), cx));
    assert_eq!(stand.whole(), before, "looking at a display changes nothing");
    stand.pick(&stand.picture(5));
    assert_eq!(stand.page(|page, _| page.shown().display.clone()).as_deref(), Some("studio"));
    stand.page(|page, cx| page.put_on(cx));
    assert_eq!(stand.on(Some("studio")), Some(stand.picture(5)));
    assert_eq!((stand.on(Some("mbp")), stand.on(Some("38"))), (Some(stand.desk()), Some(stand.desk())));
    assert_eq!(stand.what(), (What::On, Some(stand.picture(5))), "the top goes on showing that display");
    // Another display shows what is on there, and picking what is on elsewhere is a pick here.
    stand.page(|page, cx| page.choose_display(Some("38"), cx));
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
    stand.pick(&stand.picture(5));
    assert_eq!(stand.what(), (What::Picked, Some(stand.picture(5))));
    stand.undo();
    assert_eq!(stand.whole(), before);
    // The same on all again, and back.
    stand.page(|page, cx| page.set_each(false, cx));
    assert!(!stand.read(|model| model.state().separate));
    stand.undo();
    assert_eq!(stand.whole(), before);
}

async fn a_display_that_is_unplugged_gives_its_place_to_the_main_one(cx: AsyncApp) {
    let stand = Stand::new(3, cx);
    stand.page(|page, cx| page.set_each(true, cx));
    stand.go(|model, cx| model.set(stand.picture(5), Some("studio"), cx));
    stand.page(|page, cx| page.choose_display(Some("studio"), cx));
    assert_eq!(stand.what(), (What::On, Some(stand.picture(5))));
    stand.plug(2);
    assert_eq!(stand.page(|page, _| page.shown().display.clone()).as_deref(), Some("mbp"));
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
    let kept = stand.read(|model| model.state().displays["studio"].running.as_ref().map(|running| running.showing.clone()));
    assert_eq!(kept, Some(stand.picture(5)), "it comes back with its own");
    stand.plug(3);
    assert_eq!(stand.on(Some("studio")), Some(stand.picture(5)));
    stand.plug(0);
    let line = stand.page(|page, _| page.shown().state.line.clone());
    assert_eq!(line, "No display is connected");
}

async fn dropped_on_a_display_it_is_on_there(cx: AsyncApp) {
    let stand = Stand::new(3, cx);
    stand.page(|page, cx| page.set_each(true, cx));
    let before = stand.whole();
    let drag = WallpaperDrag::Picture(stand.ids[7].clone());
    stand.page(|page, cx| page.drop_on_display(&drag, Some("38"), cx));
    assert_eq!(stand.on(Some("38")), Some(stand.picture(7)));
    assert_eq!(stand.on(Some("mbp")), Some(stand.desk()));
    assert_eq!(stand.on(Some("studio")), Some(stand.desk()));
    assert_eq!(stand.page(|page, _| page.shown().display.clone()).as_deref(), Some("38"));
    stand.undo();
    assert_eq!(stand.whole(), before);
}

async fn one_of_the_next_ones(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    let next = stand.page(|page, _| page.shown().next.clone());
    assert_eq!(next.len(), 3, "four pictures take turns");
    assert!(next.iter().all(|tile| tile.time.is_some()));
    stand.page(|page, cx| page.go_to(&next[1], cx));
    assert_eq!(stand.page(|page, _| page.shown().picture().cloned()), Some(next[1].slot.picture.clone()));
    assert_eq!(stand.on(None), Some(stand.desk()), "the collection stays on");
    stand.undo();
    assert_eq!(stand.whole(), before);
    stand.page(|page, cx| page.skip(cx));
    assert_eq!(stand.page(|page, _| page.shown().picture().cloned()), Some(next[0].slot.picture.clone()));
    // What is only picked has no times: nothing of it comes.
    let blue =
        stand.read(|model| model.collections().iter().find(|one| one.id != stand.desk && one.pictures.len() > 2).unwrap().id.clone());
    stand.pick(&Showing::Collection(blue));
    assert!(stand.page(|page, _| page.shown().next.iter().all(|tile| tile.time.is_none())));
}

async fn nothing_on_and_nothing_there(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    stand.go(|model, cx| {
        model.folder.save_state(&Default::default()).unwrap();
        model.refresh(cx);
    });
    assert_eq!(stand.what(), (What::Nothing, None));
    let first = stand.page(|page, _| page.shown().first.clone());
    assert_eq!(first.map(|(id, _)| id), Some(stand.desk.clone()), "your own comes before what Freshcoat brought");
    stand.page(|page, cx| page.put_on_first(cx));
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
    stand.undo();
    assert_eq!(stand.what().0, What::Nothing);
    stand.go(|model, cx| {
        let all: Vec<_> = model.collections().iter().map(|one| one.id.clone()).collect();
        all.iter().for_each(|id| model.delete_collection(id, cx));
        let all: Vec<_> = model.pictures().keys().cloned().collect();
        model.delete_from_library(&all, cx);
    });
    assert_eq!(stand.page(|page, _| (page.shown().what, page.shown().first.clone())), (What::Nothing, None));
    stand.page(|page, cx| {
        page.put_on(cx);
        page.put_on_first(cx);
        page.skip(cx);
    });
    assert_eq!(stand.on(None), None);
}

async fn an_empty_collection_cannot_be_put_on(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let empty = stand.go(|model, cx| model.new_collection("Empty", Vec::new(), Mode::Interval, cx));
    stand.pick(&Showing::Collection(empty.id));
    assert_eq!(stand.page(|page, _| page.shown().state.line.clone()), "There is no picture in it yet");
    stand.page(|page, cx| page.put_on(cx));
    assert_eq!(stand.on(None), Some(stand.desk()));
}
