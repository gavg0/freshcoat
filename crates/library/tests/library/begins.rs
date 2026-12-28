//! "Empty", on the page and in the menu bar: a collection with nothing in it that waits for its name.

use freshcoat_kit::{Mode, Showing, WallpaperCollection};
use freshcoat_library::{LibraryPage, begin_collection};
use freshcoat_model::{Route, Section};
use gpui::{AppContext, AsyncApp, Entity};

use crate::{
    stand::{Stand, Whole},
    tests,
};

tests!(
    empty_makes_one_that_waits_for_its_name,
    the_library_that_opens_next_begins_one_once,
    the_library_that_is_shown_begins_one_once,
    a_library_further_down_leaves_it_to_the_one_that_opens,
);

fn new(stand: &Stand, before: &Whole) -> Vec<WallpaperCollection> {
    stand.whole().collections.into_values().filter(|own| !before.collections.contains_key(&own.id)).collect()
}

fn waits(page: &Entity<LibraryPage>, cx: &AsyncApp) -> Option<Showing> {
    cx.clone().update_entity(page, |page, cx| page.wall().read(cx).memory.renaming.clone())
}

fn open(stand: &Stand) -> Entity<LibraryPage> {
    stand.cx.update(|cx| cx.new(|cx| LibraryPage::build(stand.model.clone(), stand.navigator.clone(), cx)))
}

fn ask(stand: &Stand, route: Route) {
    stand.cx.clone().update_entity(&stand.navigator, |navigator, cx| navigator.open(route, cx));
}

#[track_caller]
fn assert_empty(own: &[WallpaperCollection]) {
    assert_eq!(own.len(), 1, "exactly one");
    assert_eq!((own[0].name.as_str(), own[0].mode, own[0].pictures.len()), ("New collection", Mode::Interval, 0));
}

async fn empty_makes_one_that_waits_for_its_name(cx: AsyncApp) {
    let stand = Stand::new(1, cx.clone());
    let before = stand.whole();
    assert!(stand.page(|page, cx| page.wall().read(cx).memory.selection.is_empty()));
    stand.page(|page, cx| page.make_collection(cx));
    let made = new(&stand, &before);
    assert_empty(&made);
    assert_eq!(waits(&stand.page, &cx), Some(Showing::Collection(made[0].id.clone())));
    assert_eq!((stand.whole().pictures, stand.whole().state), (before.pictures.clone(), before.state.clone()));
    assert!(stand.go(|model, cx| model.undo(cx)));
    assert_eq!(stand.whole(), before);
    // With names given already it gets another one.
    stand.page(|page, cx| page.make_collection(cx));
    stand.page(|page, cx| page.make_collection(cx));
    let mut names: Vec<_> = new(&stand, &before).into_iter().map(|own| own.name).collect();
    names.sort();
    assert_eq!(names, ["New collection", "New collection 2"]);
}

async fn the_library_that_opens_next_begins_one_once(cx: AsyncApp) {
    let stand = Stand::new(1, cx.clone());
    let before = stand.whole();
    cx.update(begin_collection);
    assert_eq!(stand.whole(), before, "not before it is open");
    let page = open(&stand);
    let made = new(&stand, &before);
    assert_empty(&made);
    assert_eq!(waits(&page, &cx), Some(Showing::Collection(made[0].id.clone())));
    let next = open(&stand);
    assert_eq!((new(&stand, &before).len(), waits(&next, &cx)), (1, None), "only once");
}

/// The menu bar, while the Library is what one looks at.
async fn the_library_that_is_shown_begins_one_once(cx: AsyncApp) {
    let stand = Stand::new(1, cx.clone());
    let before = stand.whole();
    cx.update(begin_collection);
    ask(&stand, Route::Library(Section::Collections));
    let made = new(&stand, &before);
    assert_empty(&made);
    assert_eq!(waits(&stand.page, &cx), Some(Showing::Collection(made[0].id.clone())));
    ask(&stand, Route::Library(Section::Collections));
    assert_eq!(new(&stand, &before).len(), 1);
}

/// Library, Shuffle, and then the menu bar: a second Library opens on top, and the first one is still there.
async fn a_library_further_down_leaves_it_to_the_one_that_opens(cx: AsyncApp) {
    let stand = Stand::new(1, cx.clone());
    let before = stand.whole();
    ask(&stand, Route::Shuffle);
    cx.update(begin_collection);
    ask(&stand, Route::Library(Section::Collections));
    let page = open(&stand);
    let made = new(&stand, &before);
    assert_empty(&made);
    assert_eq!(waits(&page, &cx), Some(Showing::Collection(made[0].id.clone())), "the one that is seen asks for its name");
    assert_eq!(waits(&stand.page, &cx), None);
}
