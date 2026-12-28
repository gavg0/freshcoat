//! A picture whose photo is gone, and what the large view says about a video.

use std::fs;

use freshcoat_kit::{Picture, PixelSize, Samples, Showing};
use freshcoat_model::{LockScreenNow, LockScreenPicture, LockScreenRefusal, LockScreenState, LoopState};
use freshcoat_render::{Cancel, Quality, WallpaperRenderer};
use gpui::TestAppContext;

use super::page::Desk;
use crate::{Face, photo_again, plays::Said};

const POUR: &str = "starter-golden-pour";
const EMBER: &str = "starter-ember-pour";

impl Desk<'_> {
    fn is_gone(&mut self, id: &str) -> bool {
        self.go(|model, _| model.is_missing(&model.picture(id).expect("it is there").recipe))
    }

    fn loses(&mut self, file: &std::path::Path) {
        fs::remove_file(file).expect("it was there");
        self.go(|model, cx| model.photos_changed(cx));
    }

    fn chooses(&mut self, id: &str, file: std::path::PathBuf) {
        let model = self.model.clone();
        let again = self.cx.update(|_, cx| photo_again(id, vec![file], &model, cx));
        self.waits(again);
        self.passes(32);
    }

    fn notice(&mut self) -> Option<String> {
        self.go(|model, _| model.notice().map(|notice| notice.text.to_string()))
    }
}

#[gpui::test]
fn another_photo_takes_the_place_of_the_lost_one(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let (id, file) = desk.photo(POUR);
    desk.go(|model, cx| model.rename_picture(&id, "Salt Marsh", cx));
    desk.loses(&file);
    assert!(desk.is_gone(&id));
    let other = desk.file(EMBER);
    desk.chooses(&id, other);
    assert!(!desk.is_gone(&id));
    assert_eq!(desk.notice().as_deref(), Some("Salt Marsh has its photo again"));
    let count = desk.go(|model, _| model.pictures().len());
    desk.go(|model, cx| model.undo(cx));
    assert!(desk.is_gone(&id) && desk.go(|model, _| model.pictures().len()) == count);
}

#[gpui::test]
fn the_same_photo_changes_nothing_about_the_picture(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let (id, file) = desk.photo(POUR);
    let before = desk.go(|model, _| model.picture(&id).cloned());
    desk.loses(&file);
    let same = desk.file(POUR);
    desk.chooses(&id, same);
    assert!(!desk.is_gone(&id));
    assert_eq!(desk.go(|model, _| model.picture(&id).cloned()), before);
}

#[gpui::test]
fn what_cant_work_isnt_offered(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let (id, file) = desk.photo(POUR);
    let rows = |desk: &mut Desk| {
        desk.wall(|wall, cx| {
            let own = wall.desk(cx);
            (own.picture(&id, &[], Face::Home, cx).len(), own.look(&id, cx).len(), own.there(std::slice::from_ref(&id), cx).len())
        })
    };
    let before = rows(&mut desk);
    desk.loses(&file);
    let after = rows(&mut desk);
    assert!(after.0 < before.0 && after.1 < before.1 && (before.2, after.2) == (1, 0), "{before:?} {after:?}");
    desk.wall(|wall, cx| wall.open_look(&id, false, cx));
    desk.passes(700);
    assert!(desk.wall(|wall, _| wall.is_covered()));
}

/// A photo that is known as a video, in the library.
fn video(desk: &mut Desk) -> Picture {
    let (id, file) = desk.photo(POUR);
    let place = desk.go(|model, _| {
        let source = &model.picture(&id).expect("it is there").recipe.photo().expect("a photo").source.clone();
        model.folder.video_place(source).expect("a place")
    });
    assert!(file.exists());
    let size = PixelSize::new(320, 200);
    let moves = Samples::pictures().iter().find(|one| freshcoat_motion::moves(&one.recipe)).expect("one that moves");
    let shelf = desk.go(|model, _| model.cache().shelf.clone());
    let (renderer, stop) = (WallpaperRenderer::shared(), Cancel::new());
    let frame = &mut |_| freshcoat_motion::frame(&renderer, &moves.recipe, 0.0, size, Quality::Draft, &*shelf, &stop);
    freshcoat_motion::write(&place, size, 60, &stop, &|_| {}, frame).expect("a film");
    desk.go(|model, cx| model.photos_changed(cx));
    desk.go(|model, _| model.picture(&id).cloned()).expect("it is there")
}

#[gpui::test]
fn a_video_says_where_it_moves(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let film = video(&mut desk);
    let said = |desk: &mut Desk| desk.go(|model, _| Said::of(&film, model)).expect("it is a video");
    let says = |desk: &mut Desk, state: LockScreenState, movement: LoopState| {
        let up = LockScreenPicture {
            display: desk.go(|model, _| model.main_display().id),
            still: "/up.heic".into(),
            recipe: Some(film.recipe.clone()),
            movement,
            is_declined: false,
            other_app: None,
        };
        desk.driver.say_lock_screen(LockScreenNow { state, pictures: vec![up], ..Default::default() });
        desk.cx.run_until_parked();
    };
    let on = LockScreenState::On { playing: false };
    let ready = || LoopState::Ready("/film.mov".into());

    says(&mut desk, on.clone(), ready());
    desk.go(|model, cx| model.set_moves_on_lock_screen(false, cx));
    let off = said(&mut desk);
    assert!(!off.is_on && off.can && !off.in_vain);
    assert_eq!(off.words[0], "Still on the desktop and on the lock screen");
    desk.go(|model, cx| model.set_moves_on_lock_screen(true, cx));
    let moves = said(&mut desk);
    assert!(moves.is_on && !moves.in_vain);
    assert_eq!(moves.words[0], "Still on the desktop, moves on the lock screen");

    says(&mut desk, LockScreenState::NotInstalled, ready());
    let not = said(&mut desk);
    assert!(!not.can && !not.is_on);

    // Each reason in the model's own words.
    desk.go(|model, cx| model.put_on(Showing::Picture(film.id.clone()), None, cx));
    says(&mut desk, LockScreenState::Refused(LockScreenRefusal::Picked(None)), ready());
    let taken = said(&mut desk);
    let words = desk.go(|model, _| model.moving().expect("it has something to say").words());
    assert!(taken.in_vain && taken.takes_back && taken.words == words, "{taken:?}");
    says(&mut desk, LockScreenState::Refused(LockScreenRefusal::Picked(Some("Other".into()))), ready());
    let taken = said(&mut desk);
    assert!(taken.in_vain && !taken.takes_back && taken.words[0].contains("Other"), "{taken:?}");

    let still = desk.go(|model, _| model.picture(POUR).cloned()).expect("a starter");
    assert_eq!(desk.go(|model, _| Said::of(&still, model)), None);
}
