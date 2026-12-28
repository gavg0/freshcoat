//! Pictures and collections in the library.

use std::{collections::BTreeSet, time::Duration};

use freshcoat_kit::{Mode, PictureID, PictureSlot, Recipe, Samples, SunLight};
use freshcoat_model::members;
use gpui::AsyncApp;

use crate::{desk::*, tests};

tests![
    deleting_a_picture_can_be_undone_and_never_breaks_a_collection,
    a_page_that_only_sees_what_is_there_never_drops_the_rest,
    deleting_a_collection_from_its_page_and_undo_loses_nothing,
    undo_for_a_taken_out_picture_keeps_what_changed_since,
    a_change_is_newer_than_what_it_changes_even_when_the_other_clock_is_ahead,
    taking_a_picture_out_still_takes_it_out,
    kept_pictures_get_free_names_and_land_in_the_collection,
    undoing_a_photo_keeps_its_focus,
    photos_say_what_is_wrong_with_them,
    photos_that_are_here_already_arent_kept_again,
    your_photos_are_there_once_and_the_newest_first,
    pictures_in_no_collection,
    collections_sort_themselves_until_you_do,
    several_are_deleted_with_one_notice_and_come_back_where_they_were,
    adding_says_where_and_undo_takes_out_only_the_new_ones,
    undo_after_adding_keeps_what_the_picture_was_used_for_before,
    dark_mode_is_only_promised_with_dark_pictures,
    reading_the_library_is_quick,
];

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop(), wide()], false, cx)
}

async fn deleting_a_picture_can_be_undone_and_never_breaks_a_collection(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    desk.delete(HALO);
    assert!(desk.read(|model| model.picture(HALO).is_none()));
    assert!(desk.folder.all_pictures().iter().any(|picture| picture.id == HALO && picture.deleted_at.is_some()));
    assert_eq!(desk.up(), DROPS);
    desk.undo();
    assert!(desk.read(|model| model.picture(HALO).is_some()));
    assert_eq!(desk.read(|model| model.showing(None)).unwrap().slot.light, Some(SunLight::Sunset));
}

async fn a_page_that_only_sees_what_is_there_never_drops_the_rest(cx: AsyncApp) {
    let desk = desk(cx);
    let stored = desk.collection(HALO);
    let drops = desk.read(|model| model.picture(DROPS).cloned()).unwrap();
    let mut with_focus = stored.clone();
    with_focus.focus = vec![sleep(DROPS)];
    desk.save(&with_focus);
    desk.delete(DROPS);
    // What the collection page does: it works on the pictures it can show and saves that.
    let mut shown = desk.read(|model| model.usable(model.collection(HALO).unwrap()));
    assert!(!shown.pictures.contains(&drops.id) && shown.sun.swaps.is_empty());
    shown.mode = Mode::Interval;
    desk.save(&shown);
    desk.go(|model, cx| model.save_picture(&drops, cx));
    let after = desk.collection(HALO);
    assert_eq!(after.pictures, stored.pictures);
    assert_eq!(after.sun.swaps[&SunLight::Night], drops.id);
    assert_eq!(after.focus, [sleep(DROPS)]);
    assert_eq!(after.mode, Mode::Interval);
}

async fn deleting_a_collection_from_its_page_and_undo_loses_nothing(cx: AsyncApp) {
    let desk = desk(cx);
    let stored = desk.collection(HALO);
    desk.delete(DROPS);
    desk.go(|model, cx| model.delete_collection(HALO, cx));
    assert!(desk.read(|model| model.collection(HALO).is_none()));
    desk.undo();
    let after = desk.collection(HALO);
    assert_eq!((after.pictures, after.sun.swaps), (stored.pictures, stored.sun.swaps));
}

async fn undo_for_a_taken_out_picture_keeps_what_changed_since(cx: AsyncApp) {
    let desk = desk(cx);
    let old = desk.collection(HALO);
    desk.go(|model, cx| model.remove(DROPS, HALO, cx));
    let mut changed = desk.collection(HALO);
    assert!(changed.sun.swaps.is_empty());
    changed.interval.minutes = 15;
    desk.save(&changed);
    desk.go(|model, cx| model.restore(DROPS, &old, cx));
    let after = desk.collection(HALO);
    assert_eq!((after.pictures, after.sun.swaps, after.interval.minutes), (old.pictures, old.sun.swaps, 15));
}

async fn a_change_is_newer_than_what_it_changes_even_when_the_other_clock_is_ahead(cx: AsyncApp) {
    let desk = desk(cx);
    let mut ahead = desk.read(|model| model.picture(HALO).cloned()).unwrap();
    ahead.updated_at = freshcoat_kit::now() + Duration::from_secs(300);
    desk.folder.save_picture(&ahead).unwrap();
    desk.go(|model, cx| {
        model.refresh(cx);
        model.rename_picture(HALO, "Mine", cx);
    });
    let mine = desk.folder.all_pictures().into_iter().find(|picture| picture.id == HALO).unwrap();
    assert!(mine.name == "Mine" && mine.updated_at > ahead.updated_at);
}

async fn taking_a_picture_out_still_takes_it_out(cx: AsyncApp) {
    let desk = desk(cx);
    let mut posters = desk.collection(POSTERS).pictures;
    desk.go(|model, cx| model.remove(&posters[1], POSTERS, cx));
    posters.remove(1);
    assert_eq!(desk.collection(POSTERS).pictures, posters);
}

async fn kept_pictures_get_free_names_and_land_in_the_collection(cx: AsyncApp) {
    let desk = desk(cx);
    let recipe = &Samples::pictures()[0].recipe;
    let kept = desk.go(|model, cx| model.keep(recipe, Some("Slow Halo"), Some(POSTERS), cx));
    assert_eq!(kept.name, "Slow Halo 2");
    assert_eq!(desk.collection(POSTERS).pictures.last(), Some(&kept.id));
}

async fn undoing_a_photo_keeps_its_focus(cx: AsyncApp) {
    let desk = desk(cx);
    let file = desk.photo("beach.png");
    desk.go(|model, cx| model.take_in(vec![file.clone()], Some(POSTERS), cx)).await;
    let photo = desk.collection(POSTERS).pictures.last().unwrap().clone();
    let mut focused = desk.collection(GLASS);
    focused.focus = vec![sleep(&photo)];
    desk.save(&focused);
    let before = desk.collection(GLASS);
    desk.go(|model, cx| model.take_in(vec![file], Some(GLASS), cx)).await;
    assert_eq!(desk.collection(GLASS).pictures.last(), Some(&photo));
    desk.undo();
    let after = desk.collection(GLASS);
    assert_eq!((after.pictures, after.focus.len()), (before.pictures, 1));
    assert_eq!(after.focus, before.focus);
}

async fn photos_say_what_is_wrong_with_them(cx: AsyncApp) {
    let desk = desk(cx);
    let count = desk.read(|model| model.pictures().len());
    let words = desk.folder.root.join("words.txt");
    std::fs::write(&words, "not a photo").unwrap();
    assert!(desk.go(|model, cx| model.take_in(vec![words.clone()], None, cx)).await.is_none());
    assert!(desk.read(|model| model.notice().is_some_and(|notice| notice.is_problem)));
    // The good one still comes in.
    let file = desk.photo("beach.png");
    desk.go(|model, cx| model.bring_in(vec![words, file], cx)).await;
    assert!(desk.notice().is_some());
    assert_eq!(desk.read(|model| model.pictures().len()), count);
}

async fn photos_that_are_here_already_arent_kept_again(cx: AsyncApp) {
    let desk = desk(cx);
    let [beach, forest, lake] = ["beach.png", "forest.png", "the lake.png"].map(|name| desk.photo(name));
    let count = || desk.read(|model| model.pictures().len());
    let before = count();
    let take = async |files: &[&std::path::PathBuf], into: Option<&str>| {
        let files = files.iter().map(|file| (*file).clone()).collect();
        desk.go(|model, cx| model.take_in(files, into, cx)).await;
        desk.read(|model| model.notice().map(|notice| (notice.text.to_string(), notice.action.is_some()))).unwrap()
    };
    assert_eq!(take(&[&beach, &forest], None).await, ("Added 2 photos".into(), true));
    assert_eq!(take(&[&beach, &forest], None).await, ("Those are in the library already".into(), false));
    assert_eq!(take(&[&beach, &forest, &lake], None).await, ("Added the lake".into(), true));
    desk.undo();
    assert_eq!(count(), before + 2);
    // The same photo twice is one.
    assert_eq!(take(&[&lake, &lake], None).await, ("Added the lake".into(), true));
    let glass = desk.collection(GLASS).pictures.len();
    assert_eq!(take(&[&beach, &beach], Some(GLASS)).await, ("Added beach to Glass Works".into(), true));
    assert_eq!(take(&[&beach], Some(GLASS)).await, ("beach is already in Glass Works".into(), false));
    assert_eq!(take(&[&beach, &lake], Some(GLASS)).await, ("Added the lake to Glass Works".into(), true));
    assert_eq!(desk.collection(GLASS).pictures.len(), glass + 2);
}

fn loose(desk: &Desk) -> Vec<PictureID> {
    desk.read(|model| model.loose_pictures().iter().map(|picture| picture.id.clone()).collect())
}

async fn your_photos_are_there_once_and_the_newest_first(cx: AsyncApp) {
    let desk = desk(cx);
    assert!(!desk.read(|model| model.has_own_photos()) && desk.read(|model| model.own_photos()).is_empty());
    let names = |desk: &Desk| desk.read(|model| model.own_photos()).into_iter().map(|photo| photo.name).collect::<Vec<_>>();
    let mut kept = Vec::new();
    for file in ["beach.png", "meadows.png"] {
        let photo = desk.go(|model, cx| model.take_in(vec![desk.photo(file)], None, cx)).await.unwrap();
        // First in a finish, then as it is.
        let mut finish = Recipe::plain(photo.photo.clone());
        finish.grain = 0.4;
        desk.go(|model, cx| model.keep(&finish, Some("Dusty"), None, cx));
        kept.push(desk.go(|model, cx| model.keep_photo(&photo, cx)));
    }
    assert_eq!(names(&desk), ["meadows", "beach"]);
    let file = desk.read(|model| {
        let photo = kept[1].recipe.photo().unwrap();
        freshcoat_render::PhotoSource::file(&*model.cache().shelf, &photo.source).unwrap()
    });
    std::fs::remove_file(file).unwrap();
    assert_eq!(names(&desk), ["beach"]);
}

async fn collections_sort_themselves_until_you_do(cx: AsyncApp) {
    let desk = desk(cx);
    let order = |desk: &Desk| desk.read(|model| model.collections_in_order().into_iter().map(|own| own.id.clone()).collect::<Vec<_>>());
    desk.set(shows(POSTERS), None);
    let own = desk.go(|model, cx| model.new_collection("Mine", vec![BLUE.into()], Mode::Interval, cx)).id;
    assert_eq!(order(&desk)[..2], [POSTERS.to_owned(), own.clone()]);
    let first = order(&desk);
    desk.go(|model, cx| model.arrange_collection(POSTERS, None, cx));
    assert_eq!(order(&desk).last().map(String::as_str), Some(POSTERS));
    assert_eq!(desk.read(|model| model.undo_title()).as_deref(), Some("Move Collection"));
    // Where they were put they stay, and a new one comes in front.
    let newer = desk.go(|model, cx| model.new_collection("Newer", vec![DROPS.into()], Mode::Interval, cx)).id;
    assert_eq!(order(&desk)[..2], [newer.clone(), own.clone()]);
    desk.go(|model, cx| model.arrange_collection(&newer, Some(POSTERS), cx));
    let all = order(&desk);
    assert_eq!(all[all.len() - 2..], [newer.clone(), POSTERS.to_owned()]);
    desk.go(|model, cx| (0..3).for_each(|_| _ = model.undo(cx)));
    assert_eq!(order(&desk), first);
}

async fn pictures_in_no_collection(cx: AsyncApp) {
    let desk = desk(cx);
    let free = desk.read(|model| {
        let used: BTreeSet<&PictureID> = model.collections().iter().flat_map(members).collect();
        model.pictures().keys().filter(|id| !used.contains(id)).cloned().collect::<BTreeSet<_>>()
    });
    assert!(!free.is_empty() && loose(&desk).into_iter().collect::<BTreeSet<_>>() == free);
    let one = loose(&desk)[0].clone();
    desk.go(|model, cx| model.add_from_library(std::slice::from_ref(&one), GLASS, cx));
    assert!(!loose(&desk).contains(&one));
    // Night Drops is only in Slow Halo as its night.
    desk.go(|model, cx| model.delete_collection(HALO, cx));
    assert!(loose(&desk).iter().any(|id| id == DROPS));
}

async fn several_are_deleted_with_one_notice_and_come_back_where_they_were(cx: AsyncApp) {
    let desk = desk(cx);
    let before = desk.collection(GLASS).pictures;
    let count = desk.read(|model| model.pictures().len());
    let usable = || desk.read(|model| model.usable(model.collection(GLASS).unwrap())).pictures;
    desk.go(|model, cx| model.delete_from_library(&before[..3], cx));
    assert_eq!(desk.read(|model| model.pictures().len()), count - 3);
    assert_eq!(desk.notice().as_deref(), Some("Deleted 3 pictures"));
    assert_eq!(usable(), before[3..]);
    desk.undo();
    assert_eq!(desk.read(|model| model.pictures().len()), count);
    assert_eq!(usable(), before);
}

async fn adding_says_where_and_undo_takes_out_only_the_new_ones(cx: AsyncApp) {
    let desk = desk(cx);
    let before = desk.collection(GLASS).pictures;
    let new = loose(&desk)[..2].to_vec();
    desk.go(|model, cx| model.add_from_library(&[before[0].clone(), new[0].clone(), new[1].clone()], GLASS, cx));
    assert_eq!(desk.collection(GLASS).pictures, [before.clone(), new].concat());
    assert_eq!(desk.notice().as_deref(), Some("Added 2 pictures to Glass Works"));
    desk.undo();
    assert_eq!(desk.collection(GLASS).pictures, before);
    desk.go(|model, cx| model.add_from_library(&before[..2], GLASS, cx));
    assert_eq!(desk.notice().as_deref(), Some("They are already in Glass Works"));
    assert!(desk.read(|model| model.notice().unwrap().action.is_none()));
}

async fn undo_after_adding_keeps_what_the_picture_was_used_for_before(cx: AsyncApp) {
    let desk = desk(cx);
    let one = loose(&desk)[0].clone();
    let mut focused = desk.collection(GLASS);
    focused.focus = vec![sleep(&one)];
    focused.sun.swaps.insert(SunLight::Night, one.clone());
    desk.save(&focused);
    let add = || desk.go(|model, cx| model.add_from_library(std::slice::from_ref(&one), GLASS, cx));
    add();
    assert_eq!(desk.collection(GLASS).pictures.last(), Some(&one));
    desk.undo();
    let after = desk.collection(GLASS);
    assert_eq!(
        (after.pictures, after.focus, after.sun.swaps),
        (focused.pictures.clone(), focused.focus.clone(), focused.sun.swaps.clone())
    );
    // Chosen to stay up in between: it can't.
    add();
    let mut single = desk.collection(GLASS);
    single.single = Some(one.clone());
    desk.save(&single);
    desk.undo();
    let after = desk.collection(GLASS);
    assert_eq!((after.single, after.pictures), (None, focused.pictures.clone()));
    // It stayed up before, as a Focus picture can: it still does.
    single.pictures = focused.pictures.clone();
    desk.save(&single);
    add();
    desk.undo();
    let after = desk.collection(GLASS);
    assert_eq!((after.single.as_deref(), after.pictures), (Some(one.as_str()), focused.pictures));
}

async fn dark_mode_is_only_promised_with_dark_pictures(cx: AsyncApp) {
    let desk = desk(cx);
    let ids = loose(&desk)[..2].to_vec();
    let made = desk.go(|model, cx| model.new_collection("New", ids.clone(), Mode::Interval, cx));
    let has_dark_ones = |one: &freshcoat_kit::WallpaperCollection| desk.read(|model| model.has_dark_ones(one));
    let counts = |id: &str, dark: bool| desk.go(|model, cx| model.set_counts_as_dark(Some(dark), id, cx));
    assert!(desk.read(|model| model.dark_count(&made).is_none()) && !has_dark_ones(&made));
    ids.iter().for_each(|id| counts(id, false));
    assert!(desk.read(|model| model.dark_count(&made)) == Some(0) && !has_dark_ones(&made));
    counts(&ids[1], true);
    assert!(has_dark_ones(&made));
    // With the sun it is Night that stands in.
    let mut sunny = made.clone();
    sunny.mode = Mode::Sun;
    sunny.sun.swaps = SunLight::ALL.into_iter().map(|light| (light, ids[usize::from(light == SunLight::Dawn)].clone())).collect();
    assert!(desk.read(|model| model.dark_count(&sunny)) == Some(1) && !has_dark_ones(&sunny));
    sunny.sun.swaps.insert(SunLight::Night, ids[1].clone());
    assert!(has_dark_ones(&sunny));
    desk.go(|model, cx| model.set_dark_only(false, &made.id, cx));
    assert!(!has_dark_ones(&desk.collection(&made.id)));
}

/// Every save is read back on the main thread, so it has to fit between two frames.
async fn reading_the_library_is_quick(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until_measured().await;
    let began = std::time::Instant::now();
    for _ in 0..10 {
        desk.go(|model, cx| model.refresh(cx));
    }
    let each = began.elapsed() / 10;
    println!("    reading {} pictures takes {each:.1?}", desk.read(|model| model.pictures().len()));
    assert!(each < Duration::from_millis(40), "{each:?}");
    assert_eq!(desk.read(|model| model.slot_is_dark(&PictureSlot::new(EMBER))), Some(true));
}
