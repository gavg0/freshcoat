//! Your own videos when something gets in the way: nothing of yours is lost, and nothing is left behind.

use std::{fs, process::Command, sync::atomic::Ordering::SeqCst, time::Duration};

use freshcoat_kit::{Bundle, IncomingNote, Mode, Picture, Recipe, folder::sha256};
use freshcoat_model::{LockScreenNow, LockScreenPicture, LockScreenState, LoopState, PhotoInHand};
use freshcoat_motion::FilmError;
use gpui::AsyncApp;

use crate::{
    desk::*,
    film::{Film, film},
    tests,
    unsaved::Full,
    videos::{Bag, photo_of},
};

tests![
    the_original_may_go_while_it_is_prepared,
    a_locked_original_is_no_trouble,
    a_freshcoat_that_ended_in_the_middle_goes_on,
    a_freshcoat_that_quit_begins_again,
    a_video_freshcoat_ends_over_isnt_tried_forever,
    a_film_that_was_done_but_not_said_isnt_made_again,
    without_room_it_waits,
    what_fails_three_times_stays_a_photo,
    another_try_doesnt_go_back_to_nothing,
    one_that_fails_doesnt_hold_up_the_others,
    undo_while_it_is_prepared_takes_all_of_it,
    undo_after_it_was_prepared_takes_all_of_it,
    a_deleted_picture_waits_and_goes_on_when_it_is_back,
    a_week_after_it_cant_come_back_the_video_is_gone,
    what_is_up_on_the_lock_screen_is_kept,
    one_that_couldnt_be_kept_leaves_nothing,
    no_photo_can_be_written,
    the_photo_goes_while_it_is_prepared,
    videos_travel_and_undo_takes_them_out_again,
    a_picture_that_stood_still_gets_its_video,
    an_import_brings_the_video_that_is_being_prepared,
    undo_of_an_import_goes_on_with_the_video_that_was_prepared,
    undo_of_an_import_spares_the_video_on_the_wall,
    undo_of_a_drop_spares_the_video_on_the_wall,
    undo_of_a_drop_after_an_import_leaves_nothing,
    news_of_what_was_undone_isnt_said,
    half_an_import_that_brought_a_video_can_be_undone,
    one_that_waits_without_a_job_gets_one,
    freed_room_is_used_at_once,
    what_a_page_doesnt_want_isnt_prepared,
    what_was_undone_isnt_counted,
    the_last_one_goes_and_the_others_are_said,
    their_collection_went_meanwhile,
    stopped_progress_doesnt_come_back_at_once,
    what_has_its_loop_didnt_fail,
    a_bundle_with_a_broken_or_a_wrong_video_adds_nothing,
    one_that_isnt_ready_travels_as_a_photo,
];

async fn the_original_may_go_while_it_is_prepared(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let file = bag.video("Rain.mov", "drops");
    let rain = bag.keep(&file).await;
    bag.until_begun(1).await;
    fs::remove_file(file).unwrap();
    bag.hold(false);
    bag.until_said("Rain moves now").await;
    assert!(bag.moves(&rain.recipe));
    assert!(bag.maker.made.lock().unwrap()[0].contains("drops"));
}

async fn a_locked_original_is_no_trouble(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let file = bag.video("Rain.mov", "drops");
    assert!(Command::new("/usr/bin/chflags").arg("uchg").arg(&file).status().unwrap().success());
    let rain = bag.keep(&file).await;
    bag.desk.until(|model| model.video_seconds(&rain.recipe).is_some()).await;
    bag.assert_empty();
    assert!(Command::new("/usr/bin/chflags").arg("nouchg").arg(&file).status().unwrap().success());
    assert!(fs::read_to_string(file).unwrap().contains("drops"));
}

/// As after a crash: the first one never says goodbye.
async fn a_freshcoat_that_ended_in_the_middle_goes_on(cx: AsyncApp) {
    let first = Bag::new(cx.clone());
    first.hold(true);
    let rain = first.keep(&first.video("Rain.mov", "drops")).await;
    first.until_begun(1).await;
    let folder = &first.desk.folder;
    for left in [".Rain.mov.12-3.tmp", "loop-12.mov", "loop-12.trial"] {
        fs::write(folder.incoming().join(left), "half").unwrap();
    }
    assert_eq!(folder.all_incoming()[0].note.tries, 1);
    let next = Bag::at(Some(folder.clone()), now(), cx);
    assert!(!folder.incoming().join("loop-12.mov").exists());
    next.until_said("Rain moves now").await;
    assert!(next.moves(&rain.recipe));
    next.assert_empty();
}

async fn a_freshcoat_that_quit_begins_again(cx: AsyncApp) {
    let first = Bag::new(cx.clone());
    first.hold(true);
    let rain = first.keep(&first.video("Rain.mov", "drops")).await;
    first.until_begun(1).await;
    first.desk.go(|model, _| model.quit());
    assert_eq!(first.desk.folder.all_incoming()[0].note.tries, 0, "quitting isn't a failure");
    // Whatever still happens on the way out starts nothing.
    first.desk.go(|model, cx| model.photos_changed(cx));
    first.desk.wait(30).await;
    assert_eq!(first.maker.begun.load(SeqCst), 1);
    let next = Bag::at(Some(first.desk.folder.clone()), now(), cx);
    next.desk.until(|model| model.video_seconds(&rain.recipe).is_some()).await;
}

async fn a_video_freshcoat_ends_over_isnt_tried_forever(cx: AsyncApp) {
    let first = Bag::new(cx.clone());
    first.hold(true);
    let rain = first.keep(&first.video("Rain.mov", "drops")).await;
    let mut all = vec![first];
    for _ in 0..2 {
        let next = Bag::at(Some(all[0].desk.folder.clone()), now(), cx.clone());
        next.hold(true);
        next.until_begun(1).await;
        all.push(next);
    }
    let last = Bag::at(Some(all[0].desk.folder.clone()), now(), cx);
    last.until_said("Rain stays a photo. Freshcoat couldn't make it move").await;
    assert_eq!((last.waiting(), last.maker.begun.load(SeqCst)), (0, 0));
    assert!(last.desk.read(|model| model.picture(&rain.id).is_some() && model.notice().is_some_and(|notice| notice.is_problem)));
}

async fn a_film_that_was_done_but_not_said_isnt_made_again(cx: AsyncApp) {
    let first = Bag::new(cx.clone());
    first.hold(true);
    let rain = first.keep(&first.video("Rain.mov", "drops")).await;
    fs::write(first.desk.folder.video_place(&photo_of(&rain)).unwrap(), film(b"drops")).unwrap();
    let next = Bag::at(Some(first.desk.folder.clone()), now(), cx);
    assert!(next.moves(&rain.recipe));
    assert_eq!((next.waiting(), next.maker.begun.load(SeqCst)), (0, 0));
}

async fn without_room_it_waits(cx: AsyncApp) {
    let bag = Bag::new(cx.clone());
    bag.maker.fails.lock().unwrap().extend([FilmError::DiskFull, FilmError::DiskFull]);
    let rain = bag.keep(&bag.video("Rain.mov", "drops")).await;
    bag.until_said("Rain can't move yet: this Mac needs 3 GB of free space for it").await;
    assert_eq!((bag.waiting(), bag.desk.folder.all_incoming()[0].note.tries), (1, 0));
    assert!(bag.desk.read(|model| model.is_preparing(&rain.recipe) && model.is_out_of_room(&rain.recipe)));
    // Others don't try it either for now, and it isn't said twice.
    bag.keep(&bag.video("Snow.mov", "flakes")).await;
    bag.desk.go(|model, cx| model.dismiss_notice(cx));
    bag.desk.wait(100).await;
    assert_eq!((bag.maker.begun.load(SeqCst), bag.waiting(), bag.desk.notice()), (1, 2, None));
    let next = Bag::at(Some(bag.desk.folder.clone()), now(), cx);
    next.until_said("2 videos move now").await;
    assert!(next.moves(&rain.recipe) && !next.desk.read(|model| model.is_out_of_room(&rain.recipe)));
}

async fn what_fails_three_times_stays_a_photo(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let error = || FilmError::Failed("The encoder is busy.".into());
    bag.maker.fails.lock().unwrap().extend([error(), FilmError::Unreadable]);
    let rain = bag.keep(&bag.video("Rain.mov", "drops")).await;
    bag.until_said("Rain moves now").await;
    assert_eq!((bag.maker.begun.load(SeqCst), bag.moves(&rain.recipe)), (3, true));

    bag.maker.fails.lock().unwrap().extend([error(), error(), error()]);
    let snow = bag.keep(&bag.video("Snow.mov", "flakes")).await;
    bag.until_said("Snow stays a photo. The encoder is busy").await;
    assert!(!bag.moves(&snow.recipe) && bag.desk.read(|model| model.picture(&snow.id).is_some()));
    assert_eq!(bag.maker.begun.load(SeqCst), 6);
    bag.assert_empty();
}

async fn another_try_doesnt_go_back_to_nothing(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.maker.fails.lock().unwrap().push_back(FilmError::Unreadable);
    bag.maker.stuck.store(2, SeqCst);
    bag.keep(&bag.video("Rain.mov", "drops")).await;
    bag.until_begun(2).await;
    bag.until_said("Preparing Rain, 40 %").await;
    bag.desk.wait(50).await;
    assert_eq!(bag.desk.notice().as_deref(), Some("Preparing Rain, 40 %"));
    bag.maker.stuck.store(0, SeqCst);
    bag.until_said("Rain moves now").await;
}

async fn one_that_fails_doesnt_hold_up_the_others(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.maker.fails.lock().unwrap().push_back(FilmError::TooShort);
    let files = ["Rain", "Snow", "Hail"].map(|name| bag.video(&format!("{name}.mov"), name));
    bag.keep_all(&files).await;
    bag.desk.go(|model, cx| model.dismiss_notice(cx));
    bag.until_said("Rain stays a photo. This video is too short to loop").await;
    bag.desk.until(|_| bag.waiting() == 0).await;
    bag.desk.go(|model, cx| model.dismiss_notice(cx));
    bag.until_said("2 videos move now").await;
}

async fn undo_while_it_is_prepared_takes_all_of_it(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let count = bag.desk.read(|model| model.pictures().len());
    for is_drop in [true, false] {
        bag.hold(true);
        let begun = bag.maker.begun.load(SeqCst);
        let files = ["Rain", "Snow"].map(|name| bag.video(&format!("{name}.mov"), name));
        if is_drop {
            bag.desk.go(|model, cx| {
                model.dismiss_notice(cx);
                model.bring_photos(files.to_vec(), GLASS, cx, |model, ids, cx| ids.iter().all(|id| model.place_picture(id, GLASS, 0, cx)));
            });
            bag.desk.until(|model| model.notice().is_some()).await;
        } else {
            bag.keep_all(&files).await;
        }
        bag.until_begun(begun + 1).await;
        assert_eq!(bag.waiting(), 2);
        bag.desk.undo();
        bag.hold(false);
        assert_eq!((bag.waiting(), bag.desk.read(|model| model.pictures().len())), (0, count));
        bag.desk.wait(100).await;
        assert!(bag.maker.made.lock().unwrap().is_empty() && bag.maker.begun.load(SeqCst) == begun + 1);
        bag.assert_empty();
        assert!(files.iter().all(|file| file.is_file()));
    }
}

async fn undo_after_it_was_prepared_takes_all_of_it(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.keep_all(&[bag.video("Rain.mov", "drops")]).await;
    let rain = bag.desk.read(|model| model.pictures().values().find(|own| own.name == "Rain").cloned()).unwrap();
    bag.desk.until(|model| model.video_seconds(&rain.recipe).is_some()).await;
    let changes = bag.desk.driver.changes.get();
    bag.desk.undo();
    assert!(bag.desk.folder.video_of(&photo_of(&rain)).is_none() && !bag.moves(&rain.recipe));
    assert!(bag.desk.driver.changes.get() > changes, "the lock screen lets go of it");
}

async fn a_deleted_picture_waits_and_goes_on_when_it_is_back(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let rain = bag.keep(&bag.video("Rain.mov", "drops")).await;
    bag.until_begun(1).await;
    bag.desk.delete(&rain.id);
    bag.hold(false);
    bag.desk.wait(100).await;
    assert_eq!((bag.waiting(), bag.maker.made.lock().unwrap().len()), (1, 0));
    assert_eq!(bag.desk.folder.all_incoming()[0].note.tries, 0);
    bag.desk.undo();
    bag.desk.until(|model| model.video_seconds(&rain.recipe).is_some()).await;
}

async fn a_week_after_it_cant_come_back_the_video_is_gone(cx: AsyncApp) {
    let first = Bag::new(cx.clone());
    first.hold(true);
    let rain = first.keep(&first.video("Rain.mov", "drops")).await;
    let snow = first.keep(&first.video("Snow.mov", "flakes")).await;
    fs::write(first.desk.folder.video_place(&photo_of(&snow)).unwrap(), film(b"flakes")).unwrap();
    for picture in [&rain, &snow] {
        first.desk.delete(&picture.id);
    }
    first.desk.go(|model, _| model.quit());
    let photos = || fs::read_dir(first.desk.folder.photos()).unwrap().flatten().filter(|file| file.file_name() != ".DS_Store").count();
    for (days, gone) in [(0, 0), (8, 0), (29, 0), (31, 0), (37, 0), (39, 2)] {
        let at = freshcoat_kit::now() + Duration::from_secs(days * 86_400);
        let next = Bag::at(Some(first.desk.folder.clone()), at, cx.clone());
        assert_eq!(next.desk.go(|model, cx| model.tidy(cx)).await.len(), gone);
        assert_eq!(next.maker.begun.load(SeqCst), 0, "nobody needs it");
    }
    assert_eq!((photos(), first.waiting()), (0, 0));
}

async fn what_is_up_on_the_lock_screen_is_kept(cx: AsyncApp) {
    let first = Bag::new(cx.clone());
    let rain = first.keep(&first.video("Rain.mov", "drops")).await;
    first.desk.until(|model| model.video_seconds(&rain.recipe).is_some()).await;
    first.desk.delete(&rain.id);
    for days in [0, 8, 16] {
        let at = now() + Duration::from_secs(days * 86_400);
        let next = Bag::at(Some(first.desk.folder.clone()), at, cx.clone());
        let picture = LockScreenPicture {
            display: "a".into(),
            still: "/up.heic".into(),
            recipe: Some(rain.recipe.clone()),
            movement: LoopState::Still,
            is_declined: false,
            other_app: None,
        };
        next.desk.driver.say_lock_screen(LockScreenNow { state: LockScreenState::Starting, pictures: vec![picture], ..Default::default() });
        next.desk.until(|model| !model.lock_screen().pictures.is_empty()).await;
        assert!(next.desk.go(|model, cx| model.tidy(cx)).await.is_empty() && next.moves(&rain.recipe));
    }
}

async fn one_that_couldnt_be_kept_leaves_nothing(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let _full = Full::new(bag.desk.folder.collections());
    bag.keep_all(&[bag.video("Rain.mov", "drops")]).await;
    assert!(bag.desk.notice().unwrap().contains("couldn't be saved"));
    assert!(bag.desk.read(|model| model.pictures().values().all(|own| own.name != "Rain")));
    bag.hold(false);
    bag.desk.wait(50).await;
    assert!(bag.maker.made.lock().unwrap().is_empty());
    bag.assert_empty();
}

async fn no_photo_can_be_written(cx: AsyncApp) {
    let bag = Bag::new(cx);
    fs::create_dir_all(bag.desk.folder.photos()).unwrap();
    let _full = Full::new(bag.desk.folder.photos());
    let file = bag.video("Rain.mov", "drops");
    assert!(bag.desk.go(|model, cx| model.take_in(vec![file.clone()], None, cx)).await.is_none());
    assert!(bag.desk.notice().unwrap().starts_with("Rain.mov couldn't be copied: "));
    bag.assert_empty();
    assert!(file.is_file());
}

async fn the_photo_goes_while_it_is_prepared(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let rain = bag.keep(&bag.video("Rain.mov", "drops")).await;
    bag.until_begun(1).await;
    fs::remove_file(bag.desk.folder.video_place(&photo_of(&rain)).unwrap().with_extension("heic")).unwrap();
    bag.desk.go(|model, cx| model.photos_changed(cx));
    bag.hold(false);
    bag.desk.wait(50).await;
    assert!(!bag.moves(&rain.recipe));
    bag.assert_empty();
}

/// One collection with a video, written into a file.
async fn exported(bag: &Bag) -> (Picture, std::path::PathBuf) {
    let rain = bag.keep(&bag.video("Rain.mov", "drops")).await;
    bag.until_said("Rain moves now").await;
    let mine = bag.desk.go(|model, cx| model.new_collection("Weather", vec![rain.id.clone(), BLUE.into()], Mode::Interval, cx));
    let file = bag.desk.folder.root.join("Weather.freshcoat");
    assert!(bag.desk.go(|model, cx| model.export_to(file.clone(), Vec::new(), vec![mine.id], cx)).await);
    (rain, file)
}

async fn videos_travel_and_undo_takes_them_out_again(cx: AsyncApp) {
    let (here, there) = (Bag::new(cx.clone()), Bag::new(cx));
    let (rain, file) = exported(&here).await;
    assert_eq!(here.desk.notice().as_deref(), Some("Exported Weather.freshcoat, less than 1 MB with 1 video"));
    let changes = there.desk.driver.changes.get();
    let came = there.desk.go(|model, cx| model.import(file, cx)).await.unwrap();
    assert_eq!(came.new_videos.len(), 1);
    assert!(there.moves(&rain.recipe) && there.desk.driver.changes.get() > changes);
    assert_eq!(there.desk.notice().as_deref(), Some("Added Weather with 1 picture"));
    there.desk.undo();
    assert!(there.desk.folder.video_of(&photo_of(&rain)).is_none() && !there.moves(&rain.recipe));
    assert_eq!(there.desk.notice().as_deref(), Some("Took it out again"));
}

async fn a_picture_that_stood_still_gets_its_video(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let (rain, file) = exported(&bag).await;
    let video = bag.desk.folder.video_of(&photo_of(&rain)).unwrap();
    fs::remove_file(&video).unwrap();
    bag.desk.go(|model, cx| model.photos_changed(cx));
    assert!(!bag.moves(&rain.recipe));
    bag.desk.go(|model, cx| model.import(file.clone(), cx)).await;
    assert!(bag.moves(&rain.recipe));
    assert_eq!(bag.desk.notice().as_deref(), Some("Rain moves now"));
    bag.desk.undo();
    assert!(!bag.moves(&rain.recipe) && bag.desk.read(|model| model.picture(&rain.id).is_some()));
    bag.desk.go(|model, cx| model.import(file.clone(), cx)).await;
    bag.desk.go(|model, cx| model.import(file, cx)).await;
    assert_eq!(bag.desk.notice().as_deref(), Some("Everything in this file is here already."));
}

async fn an_import_brings_the_video_that_is_being_prepared(cx: AsyncApp) {
    let (here, there) = (Bag::new(cx.clone()), Bag::new(cx));
    let (rain, file) = exported(&here).await;
    there.hold(true);
    let mine = there.keep(&there.video("Rain.mov", "drops")).await;
    assert_eq!(photo_of(&mine), photo_of(&rain));
    there.until_begun(1).await;
    there.desk.go(|model, cx| model.import(file, cx)).await;
    assert!(there.moves(&mine.recipe));
    there.hold(false);
    there.desk.wait(50).await;
    assert!(there.maker.made.lock().unwrap().is_empty());
    // The original stays for the Undo, and not longer than Freshcoat runs.
    assert_eq!(there.waiting(), 1);
    let next = Bag::at(Some(there.desk.folder.clone()), now(), there.desk.cx.clone());
    assert!(next.moves(&mine.recipe));
    next.assert_empty();
}

async fn undo_of_an_import_goes_on_with_the_video_that_was_prepared(cx: AsyncApp) {
    for is_done_meanwhile in [false, true] {
        let (here, there) = (Bag::new(cx.clone()), Bag::new(cx.clone()));
        let (_, file) = exported(&here).await;
        there.hold(true);
        let original = there.video("Rain.mov", "drops");
        let mine = there.keep(&original).await;
        fs::remove_file(original).unwrap();
        there.until_begun(1).await;
        there.desk.go(|model, cx| model.import(file, cx)).await;
        if is_done_meanwhile {
            there.desk.go(|model, cx| model.photos_changed(cx));
        }
        assert!(there.moves(&mine.recipe));
        there.desk.undo();
        assert!(!there.moves(&mine.recipe) && there.desk.folder.video_of(&photo_of(&mine)).is_none());
        assert_eq!((there.waiting(), there.desk.notice().as_deref()), (1, Some("Took it out again")));
        there.hold(false);
        there.until_said("Rain moves now").await;
        assert!(there.moves(&mine.recipe) && there.maker.made.lock().unwrap()[0].contains("drops"));
    }
}

/// It is up, and not in the library yet.
async fn undo_of_an_import_spares_the_video_on_the_wall(cx: AsyncApp) {
    let (here, there) = (Bag::new(cx.clone()), Bag::new(cx));
    let (_, file) = exported(&here).await;
    there.hold(true);
    let original = there.video("Rain.mov", "drops");
    let wall = there.take(&original).await;
    fs::remove_file(original).unwrap();
    there.until_begun(1).await;
    let came = there.desk.go(|model, cx| model.import(file, cx)).await.unwrap();
    assert_eq!((came.new_pictures.len(), came.new_videos.len()), (1, 1));
    there.desk.undo();
    assert_eq!((there.waiting(), there.desk.notice().as_deref()), (1, Some("Took it out again")));
    there.hold(false);
    let rain = there.desk.go(|model, cx| model.keep_photo(&wall, cx));
    there.until_said("Rain moves now").await;
    assert!(there.moves(&rain.recipe));
}

async fn undo_of_a_drop_spares_the_video_on_the_wall(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let files = ["Rain", "Snow"].map(|name| bag.video(&format!("{name}.mov"), name));
    let wall = bag.take(&files[0]).await;
    bag.until_begun(1).await;
    bag.keep_all(&files).await;
    assert_eq!(bag.waiting(), 2);
    bag.desk.undo();
    assert_eq!(bag.waiting(), 1);
    bag.hold(false);
    let rain = bag.desk.go(|model, cx| model.keep_photo(&wall, cx));
    bag.until_said("Rain moves now").await;
    assert!(bag.moves(&rain.recipe));
}

/// Only the Undo of the import itself needs the original again.
async fn undo_of_a_drop_after_an_import_leaves_nothing(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let (_, file) = exported(&bag).await;
    bag.desk.go(|model, cx| model.import(file, cx)).await;
    bag.keep_all(&[bag.video("Snow.mov", "flakes")]).await;
    let snow = bag.desk.read(|model| model.pictures().values().find(|own| own.name == "Snow").cloned()).unwrap();
    bag.desk.until(|model| model.video_seconds(&snow.recipe).is_some()).await;
    assert_eq!(bag.waiting(), 1);
    bag.desk.undo();
    assert!(!bag.moves(&snow.recipe));
    bag.assert_empty();
}

async fn news_of_what_was_undone_isnt_said(cx: AsyncApp) {
    let bag = Bag::new(cx);
    for fails in [false, true] {
        if fails {
            bag.maker.fails.lock().unwrap().push_back(FilmError::DiskFull);
        }
        let begun = bag.maker.begun.load(SeqCst);
        bag.keep_all(&[bag.video("Rain.mov", "drops")]).await;
        bag.until_begun(begun + 1).await;
        bag.desk.wait(100).await;
        assert!(bag.desk.notice().unwrap().starts_with("Added Rain to "));
        bag.desk.undo();
        assert_eq!(bag.desk.notice().as_deref(), Some("Took Rain out again"));
        bag.desk.go(|model, cx| model.dismiss_notice(cx));
        assert_eq!(bag.desk.notice(), None);
    }
}

async fn half_an_import_that_brought_a_video_can_be_undone(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let (rain, file) = exported(&bag).await;
    let weather = bag.desk.read(|model| model.collections().iter().find(|own| own.name == "Weather").cloned()).unwrap();
    bag.desk.go(|model, cx| model.delete_collection(&weather.id, cx));
    fs::remove_file(bag.desk.folder.video_of(&photo_of(&rain)).unwrap()).unwrap();
    bag.desk.go(|model, cx| model.photos_changed(cx));
    let _full = Full::new(bag.desk.folder.collections());
    assert!(bag.desk.go(|model, cx| model.import(file, cx)).await.is_none());
    assert!(bag.moves(&rain.recipe));
    assert!(bag.desk.notice().unwrap().starts_with("Added 1 video. The rest couldn't be imported: "), "{:?}", bag.desk.notice());
    bag.desk.undo();
    assert!(!bag.moves(&rain.recipe) && bag.desk.read(|model| model.picture(&rain.id).is_some()));
    assert_eq!(bag.desk.notice().as_deref(), Some("Took it out again"));
}

/// The drop that brought it was given up between its photo and its place in the queue.
async fn one_that_waits_without_a_job_gets_one(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let file = bag.video("Rain.mov", "drops");
    let rain = bag.keep(&file).await;
    let folder = &bag.desk.folder;
    let hash = folder.all_incoming()[0].hash.clone();
    bag.until_said("Preparing Rain, 40 %").await;
    bag.desk.undo();
    let draft = folder.incoming().join(".draft.mov");
    fs::copy(&file, &draft).unwrap();
    folder.await_loop(&hash, &draft, "Rain").unwrap();
    bag.hold(false);
    bag.keep(&file).await;
    bag.desk.until(|model| model.video_seconds(&rain.recipe).is_some()).await;
    bag.assert_empty();
}

async fn freed_room_is_used_at_once(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.maker.fails.lock().unwrap().extend([FilmError::DiskFull, FilmError::DiskFull]);
    for (name, is_there) in [("Rain", true), ("Snow", true), ("Hail", false)] {
        let picture = bag.keep(&bag.video(&format!("{name}.mov"), name)).await;
        if !is_there {
            bag.desk.go(|model, cx| model.dismiss_notice(cx));
            bag.desk.until(|model| model.video_seconds(&picture.recipe).is_some()).await;
            continue;
        }
        bag.until_said(&format!("{name} can't move yet: this Mac needs 3 GB of free space for it")).await;
        bag.desk.delete(&picture.id);
    }
}

async fn what_a_page_doesnt_want_isnt_prepared(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let files = ["Rain", "Snow", "Hail", "Fog", "Dew"].map(|name| bag.video(&format!("{name}.mov"), name));
    // Its page went while it was copied.
    drop(bag.desk.go(|model, cx| model.take_in(vec![files[0].clone()], None, cx)));
    bag.desk.until(|_| bag.waiting() == 1).await;
    // Another one took its place.
    bag.take(&files[1]).await;
    let begun = bag.maker.begun.load(SeqCst);
    bag.take(&files[2]).await;
    bag.until_begun(begun + 1).await;
    bag.hold(false);
    bag.until_said("Hail moves now").await;
    // Only one of several was wanted.
    let photos = bag.desk.go(|model, cx| model.bring_in(files[3..].to_vec(), cx)).await;
    bag.desk.go(|model, cx| {
        model.keep_photo(&photos[0], cx);
        model.put_photos_down(&photos, cx);
        model.dismiss_notice(cx);
    });
    bag.until_said("Fog moves now").await;
    bag.desk.wait(50).await;
    let made = bag.maker.made.lock().unwrap().join(", ");
    assert!(["Rain", "Snow", "Dew"].iter().all(|name| !made.contains(name)), "{made}");
}

async fn what_was_undone_isnt_counted(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.maker.stuck.store(2, SeqCst);
    bag.keep_all(&["Rain", "Snow"].map(|name| bag.video(&format!("{name}.mov"), name))).await;
    bag.until_begun(2).await;
    bag.desk.undo();
    bag.desk.go(|model, cx| model.dismiss_notice(cx));
    assert_eq!(bag.desk.notice(), None);
    bag.maker.stuck.store(3, SeqCst);
    bag.keep(&bag.video("Hail.mov", "Hail")).await;
    bag.desk.go(|model, cx| model.dismiss_notice(cx));
    bag.until_said("Preparing Hail, 10 %").await;
    bag.maker.stuck.store(0, SeqCst);
    bag.until_said("Hail moves now").await;
}

async fn the_last_one_goes_and_the_others_are_said(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.maker.stuck.store(2, SeqCst);
    bag.keep_all(&["Rain", "Snow"].map(|name| bag.video(&format!("{name}.mov"), name))).await;
    bag.until_begun(2).await;
    let snow = bag.desk.read(|model| model.pictures().values().find(|own| own.name == "Snow").cloned()).unwrap();
    bag.desk.delete(&snow.id);
    assert_eq!(bag.desk.notice().as_deref(), Some("Deleted Snow"));
    bag.desk.go(|model, cx| model.dismiss_notice(cx));
    assert_eq!(bag.desk.notice().as_deref(), Some("Rain moves now"));
}

async fn their_collection_went_meanwhile(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let count = bag.desk.read(|model| model.pictures().len());
    let taken = bag.desk.go(|model, cx| {
        let taken = model.take_in(vec![bag.video("Rain.mov", "drops")], Some(GLASS), cx);
        model.delete_collection(GLASS, cx);
        taken
    });
    assert!(taken.await.is_none());
    bag.hold(false);
    bag.desk.wait(50).await;
    assert_eq!(bag.desk.read(|model| model.pictures().len()), count);
    assert!(bag.maker.made.lock().unwrap().is_empty());
}

async fn stopped_progress_doesnt_come_back_at_once(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    bag.keep(&bag.video("Rain.mov", "drops")).await;
    bag.until_said("Preparing Rain, 40 %").await;
    bag.desk.undo();
    assert_eq!(bag.desk.notice().as_deref(), Some("Rain stays a photo"));
    bag.keep(&bag.video("Snow.mov", "flakes")).await;
    bag.until_begun(2).await;
    bag.desk.go(|model, cx| model.dismiss_notice(cx));
    assert_eq!(bag.desk.notice(), None, "it may be done in a moment");
    bag.until_said("Preparing Snow, 40 %").await;
    bag.hold(false);
}

async fn what_has_its_loop_didnt_fail(cx: AsyncApp) {
    let first = Bag::new(cx.clone());
    first.hold(true);
    let rain = first.keep(&first.video("Rain.mov", "drops")).await;
    first.until_begun(1).await;
    let (folder, photo) = (&first.desk.folder, photo_of(&rain));
    let (hash, place) = (folder.all_incoming()[0].hash.clone(), folder.video_place(&photo).unwrap());
    for is_deleted in [false, true] {
        // The third try got through, or its picture was deleted after it.
        let original = folder.incoming().join(format!("{hash}.mov"));
        fs::write(original, "drops").unwrap();
        folder.note_incoming(&hash, &IncomingNote { name: "Rain".into(), tries: 3 }).unwrap();
        if is_deleted {
            first.desk.delete(&rain.id);
            fs::remove_file(&place).unwrap();
        } else {
            fs::write(&place, film(b"drops")).unwrap();
        }
        let next = Bag::at(Some(folder.clone()), now(), cx.clone());
        assert_eq!((next.desk.notice(), next.waiting()), (None, 0));
    }
}

async fn a_bundle_with_a_broken_or_a_wrong_video_adds_nothing(cx: AsyncApp) {
    let (here, there) = (Bag::new(cx.clone()), Bag::new(cx));
    let (_, file) = exported(&here).await;
    let whole = fs::read(&file).unwrap();
    let count = there.desk.read(|model| (model.pictures().len(), model.collections().len()));
    let good = &whole[whole.len() - film(here.maker.made.lock().unwrap()[0].as_bytes()).len()..];
    let mut broken = whole.clone();
    *broken.last_mut().unwrap() ^= 1;
    // Its hash is right, but it isn't what Freshcoat makes.
    let wrong = Film { codec: b"avc1", ..Film::default() }.bytes(here.maker.made.lock().unwrap()[0].as_bytes());
    let header = String::from_utf8_lossy(&whole[..whole.len() - good.len()]).contains(&sha256(good));
    assert!(header && wrong.len() == good.len());
    let mut swapped = [&whole[..whole.len() - good.len()], &wrong].concat();
    let at = swapped.windows(64).position(|part| part == sha256(good).as_bytes()).unwrap();
    swapped[at..at + 64].copy_from_slice(sha256(&wrong).as_bytes());
    for bytes in [broken, swapped, whole[..whole.len() - 1].to_vec()] {
        fs::write(&file, bytes).unwrap();
        assert!(there.desk.go(|model, cx| model.import(file.clone(), cx)).await.is_none());
        assert!(there.desk.notice().unwrap().contains("This file is damaged. Nothing was added."));
        assert_eq!(there.desk.read(|model| (model.pictures().len(), model.collections().len())), count);
        assert_eq!(fs::read_dir(there.desk.folder.photos()).map_or(0, |files| files.count()), 0);
    }
}

async fn one_that_isnt_ready_travels_as_a_photo(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.hold(true);
    let rain = bag.keep(&bag.video("Rain.mov", "drops")).await;
    let file = bag.desk.folder.root.join("Rain.freshcoat");
    assert!(bag.desk.go(|model, cx| model.export_to(file.clone(), vec![rain.id.clone()], Vec::new(), cx)).await);
    assert_eq!(bag.desk.notice().as_deref(), Some("Exported Rain.freshcoat. 1 video isn't ready yet and went as a photo"));
    assert_eq!(Bundle::read(&file).unwrap().video_count(), 0);
    let hand = PhotoInHand::new(rain.recipe.photo().unwrap().clone(), "Rain");
    assert_eq!(Recipe::plain(hand.photo), rain.recipe);
}
