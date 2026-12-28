//! Videos on another disk, which the tests in `tests/model` don't have.

use std::{thread::sleep, time::Duration};

use freshcoat_kit::folder::sha256;
use gpui::{Entity, TestAppContext};

use super::{undo::UNDO, *};
use crate::{PhotoInHand, fixtures::Fixture};

/// Brought in and in hand, with its job in the queue. Nothing it says is heard before the test lets the executor run.
fn copying(cx: &mut TestAppContext) -> (Entity<WallpaperModel>, Job, PhotoInHand) {
    let model = cx.update(|cx| Fixture { has_mac_wallpapers: false, ..Default::default() }.fresh(cx));
    let (job, photo) = model.update(cx, |model, cx| {
        let source = model.folder.store_photo(b"a photo", "heic").unwrap();
        let video = model.folder.root.join("Rain.mov");
        fs::write(&video, vec![7; 1 << 20]).unwrap();
        let job = Job { hash: sha256(b"a photo"), name: "Rain".into(), tries: 0, reached: 0.0, source: Source::Elsewhere(video) };
        model.prepare(vec![job.clone()], cx);
        assert!(model.videos.running.is_some());
        (job, PhotoInHand::new(freshcoat_kit::PhotoBase::new(source), "Rain"))
    });
    (model, job, photo)
}

fn left(model: &WallpaperModel) -> usize {
    fs::read_dir(model.folder.incoming()).map_or(0, |files| files.count())
}

#[gpui::test]
fn a_copy_that_was_just_done_when_it_was_stopped_goes(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (model, ..) = copying(cx);
    // All of it is there, and nobody has heard so yet.
    sleep(Duration::from_millis(300));
    model.update(cx, WallpaperModel::stop_videos);
    cx.run_until_parked();
    model.update(cx, |model, _| {
        assert_eq!((left(model), model.videos.queue.len()), (0, 0));
        fs::remove_dir_all(&model.folder.root).ok();
    });
}

#[gpui::test]
fn a_copy_that_got_stuck_isnt_begun_forever(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (model, job, _) = copying(cx);
    model.update(cx, |model, cx| {
        model.interrupt_video();
        model.video_went_on(&job, Step::stuck(&job), cx);
        assert!(model.videos.queue.is_empty() && model.videos.running.is_none());
        assert_eq!(model.notice().unwrap().text, "Rain stays a photo. It couldn't be copied: Freshcoat got stuck on it");
        fs::remove_dir_all(&model.folder.root).ok();
    });
}

#[gpui::test]
fn one_that_was_stopped_since_it_was_looked_for_isnt_begun(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (model, job, photo) = copying(cx);
    model.update(cx, |model, cx| {
        model.put_photos_down(std::slice::from_ref(&photo), cx);
        assert!(model.videos.running.is_none() && model.videos.in_hand.is_empty());
        let gone = Job { hash: "b".repeat(64), source: Source::Waiting(model.folder.root.join("gone.mov")), ..job };
        model.prepare(vec![gone], cx);
        assert_eq!((model.videos.queue.len(), model.videos.in_hand.len()), (1, 0));
        fs::remove_dir_all(&model.folder.root).ok();
    });
}

/// The original of a video whose loop came with an import stays for as long as the import can be undone.
#[gpui::test]
fn after_the_undo_the_original_goes(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (model, job, photo) = copying(cx);
    model.update(cx, |model, cx| {
        model.interrupt_video();
        let draft = model.folder.root.join("draft.mov");
        fs::write(&draft, "drops").unwrap();
        let waiting = model.folder.await_loop(&job.hash, &draft, "Rain").unwrap();
        model.videos.queue[0].source = Source::Waiting(waiting.file);
        model.import_began();
        fs::write(model.folder.video_place(&photo.photo.source).unwrap(), "a loop").unwrap();
        model.go_on_with_videos(cx);
        model.import_ended(cx);
        model.go_on_with_videos(cx);
        assert_eq!((model.videos.queue.len(), model.videos.aside.len(), model.folder.all_incoming().len()), (0, 1, 1));
    });
    cx.executor().advance_clock(UNDO + Duration::from_secs(1));
    cx.run_until_parked();
    model.update(cx, |model, _| {
        assert_eq!((model.videos.aside.len(), model.folder.all_incoming().len()), (0, 0));
        assert!(model.folder.video_of(&photo.photo.source).is_some());
        fs::remove_dir_all(&model.folder.root).ok();
    });
}
