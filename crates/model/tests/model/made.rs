//! New pictures that go into a collection and out again, and what new ones can take after.

use freshcoat_kit::{Mode, PhotoBase, PhotoBaseSource, Recipe, Samples, SunLight};
use freshcoat_model::{Added, Like, Navigator, Route};
use gpui::{AppContext, AsyncApp};

use crate::{desk::*, tests, unsaved::Full};

tests![
    a_collection_that_isnt_there_is_made_anew,
    nothing_to_add_is_no_step,
    a_name_somebody_has_gets_another_one,
    a_full_disk_leaves_nothing_half_made,
    a_full_disk_takes_nothing_out,
    out_of_a_collection_that_is_gone,
    only_a_new_collection_goes_with_its_last_picture,
    one_that_waits_for_its_display_stays,
    one_with_a_picture_that_may_come_back_stays,
    a_name_that_may_come_back_isnt_given_again,
    a_light_that_shows_one_of_them_keeps_its_place,
    a_pull_is_one_step_however_long_it_takes,
    a_pull_that_comes_to_nothing_is_no_step,
    a_pull_ends_with_the_window,
    a_pull_over_nothing_is_no_step,
    what_was_learned_is_forgotten_in_any_order,
    only_what_has_a_look_can_be_taken_after,
    back_goes_out_of_a_page_before_it_leaves_it,
];

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop()], false, cx)
}

fn recipe(at: usize) -> Recipe {
    Samples::pictures().iter().filter(|own| own.recipe.shape().is_some()).nth(at).expect("a sample").recipe.clone()
}

fn made(names: &[&str]) -> Vec<(String, Recipe)> {
    names.iter().enumerate().map(|(at, name)| ((*name).to_owned(), recipe(at).with_seed(33.0))).collect()
}

fn photo() -> Recipe {
    Recipe::plain(PhotoBase::new(PhotoBaseSource::File("0000.heic".into())))
}

fn add(desk: &Desk, names: &[&str], to: Option<&str>, name: &str) -> (String, Vec<Added>) {
    desk.go(|model, cx| model.add_made(&made(names), to, name, cx)).expect("it was saved")
}

fn out(desk: &Desk, all: &[Added], from: &str, is_new: bool) -> bool {
    desk.go(|model, cx| model.take_made_out(all, from, is_new, cx))
}

/// Pictures, collections and what was deleted lately, by name.
fn there(desk: &Desk) -> [Vec<String>; 3] {
    let mut all = desk.read(|model| {
        let pictures = model.pictures().values().map(|own| own.name.clone()).collect::<Vec<_>>();
        let collections = model.collections().iter().map(|own| format!("{} {:?}", own.name, own.pictures)).collect();
        [pictures, collections, model.recently_deleted().iter().map(|gone| gone.name().to_owned()).collect()]
    });
    all.iter_mut().for_each(|names| names.sort());
    all
}

fn title(desk: &Desk) -> Option<String> {
    desk.read(|model| model.undo_title()).map(|title| title.to_string())
}

async fn a_collection_that_isnt_there_is_made_anew(cx: AsyncApp) {
    let desk = desk(cx);
    let before = there(&desk);
    let (id, added) = add(&desk, &["One", "Two"], Some("nobody"), "Evening");
    assert_ne!(id, "nobody");
    let own = desk.collection(&id);
    assert_eq!((own.name.as_str(), own.mode, own.interval.minutes, own.dark_only), ("Evening", Mode::Interval, 60, true));
    assert_eq!(own.pictures, [added[0].id.clone(), added[1].id.clone()]);
    for (added, (name, recipe)) in added.iter().zip(made(&["One", "Two"])) {
        assert_eq!((&added.name, &added.recipe), (&name, &recipe));
        let picture = desk.read(|model| model.picture(&added.id).cloned()).unwrap();
        assert_eq!((picture.name, picture.recipe, picture.counts_as_dark), (name, recipe, None));
    }
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert_eq!(there(&desk), before);
}

async fn nothing_to_add_is_no_step(cx: AsyncApp) {
    let desk = desk(cx);
    let (before, said) = (there(&desk), title(&desk));
    for to in [None, Some(GLASS), Some("nobody")] {
        assert_eq!(desk.go(|model, cx| model.add_made(&[], to, "Evening", cx)), None);
    }
    assert!(out(&desk, &[], GLASS, false), "nothing went wrong");
    assert_eq!((there(&desk), title(&desk), desk.notice()), (before, said, None));
}

async fn a_name_somebody_has_gets_another_one(cx: AsyncApp) {
    let desk = desk(cx);
    let (glass, blue) = (desk.collection(GLASS).name, desk.read(|model| model.picture(BLUE).unwrap().name.clone()));
    let (id, added) = add(&desk, &[&blue, "Own", "Own"], None, &glass);
    assert_eq!(desk.collection(&id).name, format!("{glass} 2"));
    let names: Vec<_> = added.iter().map(|own| own.name.clone()).collect();
    assert_eq!(names, [format!("{blue} 2"), "Own".into(), "Own 2".into()]);
    // Under the names they were given they count as untouched.
    assert!(out(&desk, &added, &id, true));
    assert!(desk.read(|model| added.iter().all(|own| model.picture(&own.id).is_none()) && model.collection(&id).is_none()));
    let (into, _) = add(&desk, &["Own"], Some(GLASS), "Evening");
    assert_eq!((into.as_str(), desk.collection(GLASS).name), (GLASS, glass), "one that is there keeps its name");
}

async fn a_full_disk_leaves_nothing_half_made(cx: AsyncApp) {
    let desk = desk(cx);
    let (before, said) = (there(&desk), title(&desk));
    for folder in [desk.folder.pictures(), desk.folder.collections()] {
        for to in [None, Some(GLASS)] {
            let full = Full::new(folder.clone());
            assert_eq!(desk.go(|model, cx| model.add_made(&made(&["One", "Two"]), to, "Evening", cx)), None);
            let notice = desk.read(|model| model.notice().cloned()).expect("that is said");
            assert!(notice.is_problem && notice.text.contains("couldn't be saved"), "{}", notice.text);
            drop(full);
            desk.go(|model, cx| model.dismiss_notice(cx));
            assert_eq!((there(&desk), title(&desk)), (before.clone(), said.clone()), "{folder:?} {to:?}");
            let stored = desk.folder.all_pictures().into_iter().filter(|own| own.deleted_at.is_none()).count();
            assert_eq!(stored, before[0].len(), "nothing on disk either");
        }
    }
}

async fn a_full_disk_takes_nothing_out(cx: AsyncApp) {
    let desk = desk(cx);
    let (id, added) = add(&desk, &["One", "Two"], None, "Evening");
    let with = there(&desk);
    let full = Full::new(desk.folder.collections());
    assert!(!out(&desk, &added[..1], &id, true) && !out(&desk, &added, &id, true));
    drop(full);
    assert_eq!(there(&desk), with);
    assert!(out(&desk, &added, &id, true), "and then it works");
}

async fn out_of_a_collection_that_is_gone(cx: AsyncApp) {
    let desk = desk(cx);
    let before = there(&desk);
    let (id, added) = add(&desk, &["One", "Two"], None, "Evening");
    desk.go(|model, cx| model.delete_collection(&id, cx));
    assert!(out(&desk, &added, &id, true));
    let [pictures, collections, deleted] = there(&desk);
    assert_eq!((&pictures, &collections), (&before[0], &before[1]));
    assert_eq!(deleted, ["Evening"], "that was deleted by hand, so it can come back");
}

async fn only_a_new_collection_goes_with_its_last_picture(cx: AsyncApp) {
    let desk = desk(cx);
    let (id, added) = add(&desk, &["One", "Two"], None, "Evening");
    assert!(out(&desk, &added[..1], &id, true));
    assert_eq!(desk.collection(&id).pictures, [added[1].id.clone()], "not while there is another one");
    assert!(out(&desk, &added[1..], &id, false));
    assert!(desk.collection(&id).pictures.is_empty(), "nor one that was there before");
    let (_, added) = add(&desk, &["Three"], Some(&id), "");
    desk.set(shows(&id), None);
    assert!(out(&desk, &added, &id, true));
    assert!(desk.collection(&id).pictures.is_empty(), "nor one that is on");
    assert_eq!(desk.read(|model| model.running(None).map(|own| own.showing.clone())), Some(shows(&id)));
    // One of somebody else's in it keeps it too.
    let (id, added) = add(&desk, &["Four"], None, "Night");
    desk.go(|model, cx| model.add(&[BLUE.into()], &id, None, cx));
    assert!(out(&desk, &added, &id, true));
    assert_eq!(desk.collection(&id).pictures, [BLUE]);
}

async fn one_that_waits_for_its_display_stays(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop(), wide()], false, cx);
    let (id, added) = add(&desk, &["One"], None, "Evening");
    desk.set(shows(GLASS), None);
    desk.set(shows(&id), Some("b"));
    desk.displays.borrow_mut().pop();
    desk.go(|model, cx| model.refresh(cx));
    assert!(out(&desk, &added, &id, true));
    assert!(desk.collection(&id).pictures.is_empty());
    desk.displays.borrow_mut().push(wide());
    desk.go(|model, cx| model.refresh(cx));
    assert_eq!(desk.read(|model| model.running(Some("b")).map(|own| own.showing.clone())), Some(shows(&id)));
}

async fn one_with_a_picture_that_may_come_back_stays(cx: AsyncApp) {
    let desk = desk(cx);
    let (id, added) = add(&desk, &["One"], None, "Evening");
    desk.go(|model, cx| model.add(&[BLUE.into()], &id, None, cx));
    desk.delete(BLUE);
    assert!(out(&desk, &added, &id, true));
    desk.go(|model, cx| model.put_back_deleted(&[BLUE.into()], cx));
    assert_eq!(desk.collection(&id).pictures, [BLUE]);
}

async fn a_name_that_may_come_back_isnt_given_again(cx: AsyncApp) {
    let desk = desk(cx);
    let (id, first) = add(&desk, &["Own"], None, "Evening");
    desk.delete(&first[0].id);
    let (_, second) = add(&desk, &["Own"], Some(&id), "");
    assert_eq!(second[0].name, "Own 2");
    // One that was taken out again never comes back.
    assert!(out(&desk, &second, &id, true));
    assert_eq!(add(&desk, &["Own"], Some(&id), "").1[0].name, "Own 2");
}

async fn a_light_that_shows_one_of_them_keeps_its_place(cx: AsyncApp) {
    let desk = desk(cx);
    let (id, added) = add(&desk, &["One", "Two"], None, "Evening");
    desk.go(|model, cx| assert!(model.swap(SunLight::Noon, &added[1].id, &id, cx)));
    let with = desk.collection(&id);
    assert!(out(&desk, &added[1..], &id, true));
    assert!(desk.read(|model| model.picture(&added[1].id).is_none()));
    assert!(desk.go(|model, cx| model.undo(cx)));
    let back = desk.collection(&id);
    assert_eq!((back.pictures, back.sun, back.single), (with.pictures, with.sun, with.single), "all of it is back");
}

async fn a_pull_is_one_step_however_long_it_takes(cx: AsyncApp) {
    let desk = desk(cx);
    let before = there(&desk);
    desk.go(|model, cx| model.begin_pull(cx));
    let (id, first) = add(&desk, &["One"], None, "Evening");
    for name in ["Two", "Three", "Four"] {
        desk.wait(10).await;
        add(&desk, &[name], Some(&id), "");
    }
    // Back over the first one.
    assert!(out(&desk, &first, &id, true));
    desk.go(|model, cx| model.end_pull(cx));
    let with = there(&desk);
    add(&desk, &["Five"], Some(&id), "");
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert_eq!(there(&desk), with, "what comes after it is a step of its own");
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert_eq!(there(&desk), before);
    assert_eq!(title(&desk), None);
    assert!(desk.go(|model, cx| model.redo(cx)));
    assert_eq!(there(&desk), with);
}

async fn a_pull_that_comes_to_nothing_is_no_step(cx: AsyncApp) {
    let desk = desk(cx);
    add(&desk, &["One"], None, "Evening");
    let (with, said) = (there(&desk), title(&desk));
    desk.go(|model, cx| model.begin_pull(cx));
    let (id, added) = add(&desk, &["Two"], None, "Night");
    assert!(out(&desk, &added, &id, true));
    assert_eq!((there(&desk), title(&desk)), (with.clone(), said));
    let (id, added) = add(&desk, &["Three", "Four"], None, "Night");
    assert!(out(&desk, &added[..1], &id, true));
    desk.go(|model, cx| model.end_pull(cx));
    assert_eq!(title(&desk).as_deref(), Some("Add Night"));
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert_eq!(there(&desk)[1].len(), with[1].len());
}

/// The window closes while the mouse is down, and its page stays for a minute.
async fn a_pull_ends_with_the_window(cx: AsyncApp) {
    let desk = desk(cx);
    desk.go(|model, cx| model.begin_pull(cx));
    let (id, _) = add(&desk, &["One"], None, "Evening");
    desk.go(|model, cx| model.page_closed(cx));
    let with = there(&desk);
    desk.go(|model, cx| model.rename_collection(&id, "Night", cx));
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert_eq!(there(&desk), with);
}

async fn a_pull_over_nothing_is_no_step(cx: AsyncApp) {
    let desk = desk(cx);
    let before = there(&desk);
    add(&desk, &["One"], None, "Evening");
    let (with, said) = (there(&desk), title(&desk));
    desk.go(|model, cx| {
        model.begin_pull(cx);
        model.end_pull(cx);
        model.end_pull(cx);
    });
    assert_eq!((there(&desk), title(&desk)), (with, said));
    assert!(desk.go(|model, cx| model.undo(cx)), "the step before it is still there, and not part of it");
    assert_eq!(there(&desk), before);
}

async fn what_was_learned_is_forgotten_in_any_order(cx: AsyncApp) {
    let desk = desk(cx);
    let taste = || desk.read(|model| model.taste().clone());
    let before = taste();
    let (id, added) = add(&desk, &["One", "Two", "Three"], None, "Evening");
    let with = taste();
    assert_ne!(with, before);
    assert!(out(&desk, &added[1..2], &id, true));
    let two = taste();
    assert_ne!(two, with);
    assert!(out(&desk, &[added[2].clone(), added[0].clone()], &id, true));
    assert_eq!(taste(), before);
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert_eq!(taste(), two, "Undo brings it back, too");
    assert!(desk.go(|model, cx| model.undo(cx) && model.undo(cx)));
    assert_eq!(taste(), before);
}

async fn only_what_has_a_look_can_be_taken_after(cx: AsyncApp) {
    let desk = desk(cx);
    let (lost, empty, photos, mixed) = desk.go(|model, cx| {
        let lost = model.keep(&photo(), Some("Harbour"), None, cx).id;
        let mut own = |name: &str, pictures: &[&str]| {
            model.new_collection(name, pictures.iter().map(|id| (*id).to_owned()).collect(), Mode::Interval, cx).id
        };
        let all = (own("Empty", &[]), own("Photos", &[&lost]), own("Both", &[&lost, BLUE]));
        (lost, all.0, all.1, all.2)
    });
    desk.read(|model| {
        assert_eq!(Like::picture(BLUE, model), Some(Like::Picture(BLUE.into())));
        assert_eq!((Like::picture(&lost, model), Like::picture("nobody", model)), (None, None), "a photo has no style");
        for (id, has_look) in [(&empty, false), (&photos, false), (&mixed, true), (&"nobody".to_owned(), false)] {
            assert_eq!(Like::collection(id, model), has_look.then(|| Like::Collection(id.clone())), "{id}");
        }
        assert_eq!(Like::collection(GLASS, model), Some(Like::Collection(GLASS.into())));
    });
    desk.delete(BLUE);
    assert_eq!(desk.read(|model| (Like::picture(BLUE, model), Like::collection(&mixed, model))), (None, None), "it was the only one");
}

async fn back_goes_out_of_a_page_before_it_leaves_it(cx: AsyncApp) {
    let desk = desk(cx.clone());
    let navigator = cx.update(|cx| cx.new(Navigator::new));
    let go = |f: fn(&mut Navigator, &mut gpui::Context<Navigator>)| cx.clone().update_entity(&navigator, f);
    let title = || cx.update(|cx| navigator.read(cx).back_title(&desk.model, cx)).map(|title| title.to_string());
    let at = || cx.clone().update_entity(&navigator, |own, _| own.pages().last().map(|page| (page.id, own.is_inside(page.id)))).unwrap();
    go(|own, cx| own.open(Route::LIBRARY, cx));
    go(|own, cx| own.open(Route::Styles(Like::Nothing), cx));
    let (page, _) = at();
    assert_eq!((title().as_deref(), at()), (Some("Library"), (page, false)));
    go(|own, cx| own.go_inside("Styles", cx));
    go(|own, cx| own.go_inside("Further in", cx));
    assert_eq!((title().as_deref(), at()), (Some("Styles"), (page, true)), "one way back, to where it began");
    // Another page on top has its own way back, and this one stays where it was.
    go(|own, cx| own.open(Route::Settings, cx));
    assert_eq!(title().as_deref(), Some("New pictures"));
    go(|own, cx| own.back(cx));
    assert_eq!(at(), (page, true));
    go(|own, cx| own.back(cx));
    assert_eq!((title().as_deref(), at()), (Some("Library"), (page, false)));
    go(|own, cx| own.back(cx));
    assert_ne!(at().0, page);
}
