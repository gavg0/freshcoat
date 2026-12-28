use freshcoat_kit::{PixelSize, Samples, Showing};
use freshcoat_model::{ScreenText, TryThis};
use freshcoat_render::PictureCache;
use freshcoat_screens::{
    TryOnSession,
    try_on::{End, Progress},
};
use gpui::AsyncApp;
use jiff::{SignedDuration, tz::TimeZone};

use crate::{
    desk::{Desk, HALO, POSTERS, fresh, starter},
    tests,
};

tests!(
    times_name_the_day_when_it_is_far,
    putting_back_leaves_everything_as_it_was,
    leaving_it_on_keeps_a_new_picture_and_sets_it,
    leaving_it_on_can_be_undone,
    with_one_display_it_is_your_desktop,
    a_library_picture_is_not_kept_twice,
    flipping_stops_at_the_ends_and_shows_where_you_stop,
    a_collection_gets_it_and_you_keep_looking,
    says_when_the_picture_is_up_and_when_it_failed,
    different_screens_come_back_together,
    another_wallpaper_ends_it_and_stays,
    the_engine_ends_it_when_its_time_is_up,
    an_unplugged_display_ends_it,
    another_display_may_go,
    a_picture_brings_its_collection_along,
);

async fn times_name_the_day_when_it_is_far(cx: AsyncApp) {
    let (desk, zone) = (Desk::new(cx), TimeZone::get("Europe/Berlin").expect("a zone"));
    let now = desk.read(|model| model.now());
    assert!(ScreenText::time(now + SignedDuration::from_hours(3), now, &zone).starts_with("at "));
    assert!(ScreenText::time(now + SignedDuration::from_hours(80), now, &zone).starts_with("on "));
}

async fn putting_back_leaves_everything_as_it_was(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let (before, count) = (desk.read(|model| model.state().clone()), desk.count());
    let session = desk.session(fresh(), &[]);
    session.go(TryOnSession::begin);
    assert_eq!(desk.tried(), Some(fresh()));
    assert_eq!(session.read(|session| session.before().map(str::to_owned)).as_deref(), Some("Slow Halo"));
    session.go(TryOnSession::escape);
    session.go(TryOnSession::put_back);
    session.go(TryOnSession::leave_it_on);
    assert_eq!((session.ends.get(), session.end()), (1, Some(End::PutBack)));
    assert!(desk.read(|model| *model.state() == before) && desk.tried().is_none());
    assert_eq!(desk.count(), count);
}

async fn leaving_it_on_keeps_a_new_picture_and_sets_it(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let session = desk.session(fresh(), &[]);
    session.go(TryOnSession::begin);
    session.go(TryOnSession::confirm);
    let made = desk.read(|model| model.picture_like(&fresh()).cloned()).expect("the new picture");
    assert_eq!(made.name, "Fresh");
    assert_eq!(desk.shows(), Some(Showing::Picture(made.id)));
    assert_eq!((desk.tried(), session.end(), session.ends.get()), (None, Some(End::Kept), 1));
    assert_eq!(desk.notice().as_deref(), Some("Fresh is on every display. Slow Halo stopped."));
}

async fn leaving_it_on_can_be_undone(cx: AsyncApp) {
    let desk = Desk::new(cx);
    // Each display has its own, and it was tried on both.
    desk.go(|model, cx| model.set(Showing::Collection(POSTERS.into()), Some("b"), cx));
    let on = |id: &'static str| desk.read(|model| model.running(Some(id)).map(|running| running.showing.clone()));
    let before = (on("a"), on("b"));
    let session = desk.session(fresh(), &[]);
    session.go(TryOnSession::begin);
    session.go(TryOnSession::leave_it_on);
    let made = desk.read(|model| model.picture_like(&fresh()).cloned()).expect("the new picture");
    let made = Some(Showing::Picture(made.id));
    assert_eq!((on("a"), on("b")), (made.clone(), made));
    desk.go(|model, cx| model.perform_notice(cx));
    assert!((on("a"), on("b")) == before && desk.tried().is_none());
    // It stays in the library.
    assert!(desk.read(|model| model.picture_like(&fresh()).is_some()));
}

async fn with_one_display_it_is_your_desktop(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.unplug("b");
    desk.go(|model, cx| model.refresh(cx));
    let session = desk.session(fresh(), &[]);
    session.go(TryOnSession::begin);
    session.go(TryOnSession::leave_it_on);
    assert_eq!(desk.notice().as_deref(), Some("Fresh is on your desktop. Slow Halo stopped."));
}

async fn a_library_picture_is_not_kept_twice(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let (halo, count) = (starter("starter-ice-halo"), desk.count());
    let session = desk.session(fresh(), std::slice::from_ref(&halo));
    let names = session.read(|session| session.looks().iter().map(|look| look.name.clone()).collect::<Vec<_>>());
    assert_eq!((names, session.read(TryOnSession::index)), (vec!["Fresh".to_owned(), "Ice Halo".to_owned()], 0));
    session.go(|session, cx| session.go(1, cx));
    session.go(TryOnSession::leave_it_on);
    assert_eq!((desk.count(), desk.shows()), (count, Some(Showing::Picture(halo.id))));
}

async fn flipping_stops_at_the_ends_and_shows_where_you_stop(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let halo = starter("starter-ice-halo");
    let first = Samples::pictures()[0].recipe.clone();
    let session = desk.session(halo.recipe.clone(), &[&Samples::pictures()[..3], &[halo]].concat());
    let index = || session.read(TryOnSession::index);
    assert_eq!(index(), 3);
    session.go(TryOnSession::begin);
    session.go(|session, cx| session.step(1, cx));
    assert_eq!(index(), 3);
    let asked = desk.driver.changes.get();
    for _ in 0..9 {
        session.go(|session, cx| session.step(-1, cx));
    }
    assert_eq!(index(), 0);
    desk.until(|| desk.tried().as_ref() == Some(&first)).await;
    assert_eq!(desk.driver.changes.get(), asked + 1);
    session.go(TryOnSession::put_back);
    session.go(|session, cx| session.step(1, cx));
    assert_eq!(index(), 0);
}

async fn a_collection_gets_it_and_you_keep_looking(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let count = desk.count();
    let session = desk.session(fresh(), &[]);
    session.go(TryOnSession::begin);
    session.go(TryOnSession::choose);
    session.go(TryOnSession::escape);
    assert!(!session.read(TryOnSession::is_choosing) && session.end().is_none());
    session.go(TryOnSession::choose);
    session.go(|session, cx| session.step(1, cx));
    let second = desk.read(|model| model.collections()[1].clone());
    session.go(TryOnSession::confirm);
    assert_eq!(session.read(|session| session.added().cloned()).expect("words"), format!("Added to {}", second.name));
    assert!(session.end().is_none() && desk.tried().is_some());
    let picture = session.read(|session| session.look().picture.clone()).expect("it is kept");
    assert_eq!(desk.read(|model| model.collection(&second.id)?.pictures.last().cloned()).as_ref(), Some(&picture));
    session.go(TryOnSession::choose);
    for _ in 0..20 {
        session.go(|session, cx| session.step(1, cx));
    }
    session.go(TryOnSession::confirm);
    assert!(desk.read(|model| model.collections().iter().any(|one| one.name == "New collection" && one.pictures == [picture.clone()])));
    assert_eq!(desk.count(), count + 1);
}

async fn says_when_the_picture_is_up_and_when_it_failed(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let session = desk.session(fresh(), &[]);
    let line = || session.go(|session, cx| session.line(session.model().read(cx)).1.to_string());
    assert_eq!((session.progress(), line().as_str()), (Progress::Drawing, "drawing it for both displays"));
    desk.status(Some(format!("/x/{}.heic", PictureCache::key(&fresh(), PixelSize::new(3456, 2234)))), None);
    assert_eq!((session.progress(), line().as_str()), (Progress::Up, "on both displays while you look"));
    desk.status(None, Some("The photo isn't on this Mac."));
    assert_eq!(session.progress(), Progress::Failed("The photo isn't on this Mac.".into()));
    assert_eq!(line(), "The photo isn't on this Mac.");
}

async fn different_screens_come_back_together(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.go(|model, cx| model.set(Showing::Collection(POSTERS.into()), Some("b"), cx));
    let session = desk.session(fresh(), &[]);
    assert_eq!(session.read(|session| session.before().map(str::to_owned)).as_deref(), Some("the old ones"));
}

async fn another_wallpaper_ends_it_and_stays(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let session = desk.session(fresh(), &[]);
    session.go(TryOnSession::begin);
    desk.go(|model, cx| model.set(Showing::Collection(POSTERS.into()), None, cx));
    assert_eq!((session.end(), session.ends.get()), (Some(End::Overtaken), 1));
    session.go(TryOnSession::put_back);
    assert_eq!(desk.shows(), Some(Showing::Collection(POSTERS.into())));
}

async fn the_engine_ends_it_when_its_time_is_up(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let session = desk.session(fresh(), &[]);
    session.go(TryOnSession::begin);
    desk.go(|model, cx| {
        let mut state = model.folder.read_state();
        state.try_on = None;
        model.folder.save_state(&state).expect("a state");
        model.refresh(cx);
    });
    assert_eq!(session.end(), Some(End::Overtaken));
    assert_eq!(desk.shows(), Some(Showing::Collection(HALO.into())));
}

async fn an_unplugged_display_ends_it(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let session = desk.session(fresh(), &[]);
    session.go(TryOnSession::begin);
    desk.unplug("a");
    desk.go(|model, cx| model.refresh(cx));
    assert_eq!((session.end(), desk.tried()), (Some(End::PutBack), None));
}

async fn another_display_may_go(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let session = desk.session(fresh(), &[]);
    session.go(TryOnSession::begin);
    desk.unplug("b");
    desk.go(|model, cx| model.refresh(cx));
    assert_eq!((session.end(), desk.tried()), (None, Some(fresh())));
}

async fn a_picture_brings_its_collection_along(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let picture = desk.read(|model| model.picture(&model.collection(POSTERS)?.pictures[1]).cloned()).expect("a poster");
    let this = desk.read(|model| TryThis::recipe(&picture.recipe, model));
    assert_eq!((this.name.as_str(), this.picture.as_ref()), (picture.name.as_str(), Some(&picture.id)));
    assert!(this.others.len() > 1 && this.others.iter().any(|(_, recipe)| *recipe == picture.recipe));
    let this = desk.read(|model| TryThis::recipe(&fresh(), model));
    assert!(this.others.is_empty() && this.picture.is_none() && !this.name.is_empty());
    let this = desk.read(|model| TryThis::collection(POSTERS, Some(&picture.id), model)).expect("a collection");
    assert_eq!(
        (this.picture.as_ref(), this.others.len()),
        (Some(&picture.id), desk.read(|model| model.collection(POSTERS).map_or(0, |one| one.pictures.len())))
    );
}
