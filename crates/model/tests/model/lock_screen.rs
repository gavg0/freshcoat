//! The switch for the lock screen, in every order one can come to it.

use std::{collections::HashSet, fs, time::Duration, time::SystemTime};

use freshcoat_kit::{Samples, Showing, WallpaperFolder, incoming::bytes_in};
use freshcoat_model::{
    DesktopDriver, FilmSetup, LiveDriver, LockScreenNow, LockScreenPicture, LockScreenRefusal, LockScreenState, LoopState, Movement,
    Moving, Rest, Settings, Stands,
};
use gpui::AsyncApp;

use crate::{desk::*, tests, unsaved::Full};

tests![
    switched_on_with_nothing_set,
    switched_on_with_a_collection_and_off_again,
    switched_on_during_a_try_on,
    what_couldnt_be_saved_changes_nothing,
    the_next_start_remembers_it,
    what_was_chosen_for_its_videos_is_remembered,
    a_film_that_waits_for_the_mac_says_for_what,
    its_news_reach_the_pages_once,
    trying_again_reads_the_answer,
    leaving_the_desktop_alone_leaves_the_switch,
    quitting_leaves_it_on,
    clearing_the_drawings_keeps_the_loops_in_use,
    drawn_pictures_move_and_photos_dont,
    a_development_build_changes_nothing,
    a_film_is_said_until_it_moves,
    what_you_closed_stays_closed,
    a_lock_screen_that_stands_still_says_why,
    the_notice_about_a_picture_goes_on,
];

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop()], false, cx)
}

fn again(folder: &WallpaperFolder, cx: AsyncApp) -> Desk {
    Desk::at(now(), vec![laptop()], false, Some(folder.clone()), cx)
}

fn switch(desk: &Desk, on: bool) {
    desk.go(|model, cx| model.set_moves_on_lock_screen(on, cx));
}

fn up(movement: LoopState) -> LockScreenNow {
    let recipe = Some(Samples::pictures()[0].recipe.clone());
    let picture = LockScreenPicture {
        display: "a".into(),
        still: "/library/desktop/up.heic".into(),
        recipe,
        movement,
        is_declined: false,
        other_app: None,
    };
    LockScreenNow { state: LockScreenState::On { playing: false }, pictures: vec![picture], ..Default::default() }
}

async fn switched_on_with_nothing_set(cx: AsyncApp) {
    let desk = desk(cx);
    assert!(!desk.read(|model| model.moves_on_lock_screen()) && desk.driver.moves_on_lock_screen.get().is_none());
    desk.driver.lock_screen.borrow_mut().state = LockScreenState::Starting;
    switch(&desk, true);
    assert_eq!(desk.driver.moves_on_lock_screen.get(), Some(true));
    // What the driver says right after it is known at once, not a turn later.
    assert_eq!(desk.read(|model| model.lock_screen().state.clone()), LockScreenState::Starting);
    assert!(desk.read(|model| !model.state().has_something_set() && model.notice().is_none()));
}

async fn switched_on_with_a_collection_and_off_again(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    let state = desk.read(|model| model.state().clone());
    switch(&desk, true);
    switch(&desk, true);
    assert!(Settings::read(&desk.folder).moves_on_lock_screen);
    switch(&desk, false);
    assert_eq!(desk.driver.moves_on_lock_screen.get(), Some(false));
    assert!(!Settings::read(&desk.folder).moves_on_lock_screen);
    assert_eq!(desk.read(|model| model.state().clone()), state, "what is set stays set");
    // Asked for what it is already, nothing happens.
    desk.driver.moves_on_lock_screen.set(None);
    switch(&desk, false);
    assert_eq!(desk.driver.moves_on_lock_screen.get(), None);
}

async fn switched_on_during_a_try_on(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    desk.go(|model, cx| model.try_on(&Samples::pictures()[3].recipe.clone(), None, cx));
    switch(&desk, true);
    assert!(desk.read(|model| model.state().try_on.is_some()), "the try-on goes on");
    desk.go(|model, cx| model.end_try_on(cx));
    assert!(desk.read(|model| model.moves_on_lock_screen() && model.up_is(HALO)));
}

trait Up {
    fn up_is(&self, collection: &str) -> bool;
}

impl Up for freshcoat_model::WallpaperModel {
    fn up_is(&self, collection: &str) -> bool {
        self.state().shared.as_ref().is_some_and(|running| running.showing == Showing::Collection(collection.into()))
    }
}

async fn what_couldnt_be_saved_changes_nothing(cx: AsyncApp) {
    for on in [true, false] {
        let desk = desk(cx.clone());
        switch(&desk, !on);
        desk.driver.moves_on_lock_screen.set(None);
        let _full = Full::new(desk.folder.root.clone());
        switch(&desk, on);
        assert_eq!((desk.read(|model| model.moves_on_lock_screen()), desk.driver.moves_on_lock_screen.get()), (!on, None));
        assert!(desk.notice().unwrap().starts_with("That couldn't be saved: "));
    }
}

async fn the_next_start_remembers_it(cx: AsyncApp) {
    let first = desk(cx.clone());
    first.set(shows(HALO), None);
    switch(&first, true);
    // Other settings are written into the same file.
    first.go(|model, cx| model.set_menu_bar_item(false, cx));
    let next = again(&first.folder, cx);
    assert!(next.read(|model| model.moves_on_lock_screen() && !model.has_menu_bar_item()));
    // The driver knew it from the beginning. It isn't switched on a second time.
    assert_eq!(next.driver.moves_on_lock_screen.get(), None);
}

async fn what_was_chosen_for_its_videos_is_remembered(cx: AsyncApp) {
    let first = desk(cx.clone());
    let films = |desk: &Desk| desk.read(|model| model.films());
    assert_eq!(films(&first), FilmSetup::default());
    let setup = FilmSetup { whole_collections: true, room: 3 * FilmSetup::GIGABYTE, only_plugged_in: true };
    first.go(|model, cx| model.set_films(setup, cx));
    assert_eq!((films(&first), first.driver.films.take()), (setup, Some(setup)));
    // Nothing new is nothing to say.
    first.go(|model, cx| model.set_films(setup, cx));
    assert_eq!(first.driver.films.get(), None);
    first.go(|model, cx| model.set_menu_bar_item(false, cx));
    let next = again(&first.folder, cx);
    assert_eq!((films(&next), Settings::read(&first.folder).film_gigabytes), (setup, Some(3)));
    // An older Freshcoat's file has none of it.
    next.go(|model, cx| model.set_films(FilmSetup::default(), cx));
    assert_eq!(Settings::read(&first.folder).film_gigabytes, None);
}

async fn a_film_that_waits_for_the_mac_says_for_what(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    switch(&desk, true);
    let rests = |movement, rest| LockScreenNow { rest, ..up(movement) };
    let waits = |rest| Some(Moving::Waits { name: "Slow Halo".into(), rest });
    says(&desk, rests(LoopState::Waiting, Some(Rest::Battery))).await;
    assert_eq!(desk.read(|model| (model.moving(), model.moving_note())), (waits(Rest::Battery), waits(Rest::Battery)));
    // Closed, and then there is something else to say.
    desk.go(|model, cx| model.dismiss_moving(cx));
    assert_eq!(desk.read(|model| model.moving_note()), None);
    says(&desk, rests(LoopState::Waiting, Some(Rest::LowPower))).await;
    assert_eq!(desk.read(|model| model.moving_note()), waits(Rest::LowPower));
    says(&desk, up(LoopState::Making(0.1))).await;
    assert_eq!(desk.read(|model| model.moving_note()), soon(Some(0.1)));
    // The loops of others wait: this picture moves.
    says(&desk, rests(LoopState::Ready("/a.mov".into()), Some(Rest::Battery))).await;
    assert_eq!(desk.read(|model| model.moving()), None);
}

async fn its_news_reach_the_pages_once(cx: AsyncApp) {
    let desk = desk(cx);
    let heard = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = heard.clone();
    let model = desk.model.clone();
    desk.cx.update(|cx| cx.observe(&model, move |_, _| count.set(count.get() + 1)).detach());
    for movement in [LoopState::Making(0.2), LoopState::Making(0.2), LoopState::Ready("/x.mov".into())] {
        desk.driver.say_lock_screen(up(movement.clone()));
        desk.until(|model| model.lock_screen().pictures.first().is_some_and(|picture| picture.movement == movement)).await;
    }
    desk.wait(20).await;
    assert_eq!(heard.get(), 2, "the same again is no news");
}

async fn trying_again_reads_the_answer(cx: AsyncApp) {
    let desk = desk(cx);
    switch(&desk, true);
    desk.driver.say_lock_screen(LockScreenNow { state: LockScreenState::NotStarted, pictures: Vec::new(), ..Default::default() });
    desk.until(|model| model.lock_screen().state == LockScreenState::NotStarted).await;
    desk.driver.lock_screen.borrow_mut().state = LockScreenState::Starting;
    desk.go(|model, cx| model.try_lock_screen_again(cx));
    assert_eq!(desk.driver.lock_screen_tries.get(), 1);
    assert_eq!(desk.read(|model| model.lock_screen().state.clone()), LockScreenState::Starting);
}

async fn leaving_the_desktop_alone_leaves_the_switch(cx: AsyncApp) {
    for is_own_back in [true, false] {
        let desk = desk(cx.clone());
        desk.set(shows(HALO), None);
        switch(&desk, true);
        desk.driver.own_wallpapers.borrow_mut().push(("a".into(), None));
        let changes = desk.driver.changes.get();
        desk.go(|model, cx| if is_own_back { model.put_own_back(cx) } else { model.stop(cx) });
        assert!(desk.read(|model| !model.state().has_something_set() && model.moves_on_lock_screen()));
        assert!(desk.driver.changes.get() > changes);
        desk.undo();
        assert!(desk.read(|model| model.up_is(HALO) && model.moves_on_lock_screen()));
        assert_eq!(desk.driver.moves_on_lock_screen.get(), Some(true));
    }
}

async fn quitting_leaves_it_on(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    switch(&desk, true);
    desk.go(|model, cx| {
        model.try_on(&Samples::pictures()[3].recipe.clone(), None, cx);
        model.quit();
    });
    assert_eq!((desk.driver.put_backs.get(), desk.driver.moves_on_lock_screen.get()), (1, Some(true)));
    assert!(Settings::read(&desk.folder).moves_on_lock_screen && desk.folder.read_state().try_on.is_none());
}

async fn clearing_the_drawings_keeps_the_loops_in_use(cx: AsyncApp) {
    let desk = desk(cx);
    let (stills, loops) = (desk.folder.desktop(), desk.folder.loops());
    let long_ago = SystemTime::now() - Duration::from_secs(600);
    let write = |file: &std::path::Path, is_old: bool| {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"four").unwrap();
        if is_old {
            fs::File::options().append(true).open(file).unwrap().set_modified(long_ago).unwrap();
        }
    };
    let own = desk.folder.photos().join("mine.mov");
    let all = [
        (stills.join("up.heic"), true),
        (stills.join("old.heic"), false),
        (loops.join("up.mov"), true),
        (loops.join("old.mov"), false),
        (own, true),
    ];
    all.iter().for_each(|(file, _)| write(file, true));
    write(&loops.join("new.mov"), false);
    assert_eq!(bytes_in(&loops), 12);
    desk.driver.needed_drawings.replace(HashSet::from(["up.heic".into(), "up.mov".into()]));
    desk.go(|model, cx| model.clear_drawings(cx)).await;
    for (file, stays) in all {
        assert_eq!(file.exists(), stays, "{}", file.display());
    }
    assert!(loops.join("new.mov").exists(), "the lock screen may be about to play it");
}

async fn drawn_pictures_move_and_photos_dont(cx: AsyncApp) {
    let desk = desk(cx);
    let photo = desk.photo("beach.png");
    let photo = desk.go(|model, cx| model.take_in(vec![photo], None, cx)).await.unwrap();
    let beach = desk.go(|model, cx| model.keep_photo(&photo, cx)).recipe;
    let halo = Samples::pictures().iter().find(|picture| picture.id == HALO).unwrap().recipe.clone();
    assert_eq!(desk.read(|model| [model.movement(&halo), model.movement(&beach)]), [Movement::Drawn, Movement::Still]);
    assert_eq!(desk.read(|model| [model.video_seconds(&halo), model.video_seconds(&beach)]), [None, None]);
}

/// The real driver outside an installed Freshcoat, as in every lab: it says so and touches nothing.
async fn a_development_build_changes_nothing(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    let (cache, meter) = desk.read(|model| (model.cache().clone(), model.meter.clone()));
    let driver = LiveDriver::new(cache.clone(), meter.clone(), &Settings::default());
    assert_eq!(driver.lock_screen().state, LockScreenState::NotInstalled);
    driver.move_on_lock_screen(true);
    driver.try_lock_screen_again();
    desk.wait(50).await;
    assert_eq!(driver.lock_screen().state, LockScreenState::NotInstalled);
    assert_eq!(
        LiveDriver::new(cache, meter, &Settings { moves_on_lock_screen: true, ..Settings::default() }).lock_screen().state,
        LockScreenState::NotInstalled
    );
    assert!(!desk.folder.root.join("live/scene.json").exists() && !desk.folder.root.join("live/macos-before.plist").exists());
}

fn soon(share: Option<f32>) -> Option<Moving> {
    Some(Moving::Soon { name: "Slow Halo".into(), share })
}

async fn says(desk: &Desk, now: LockScreenNow) {
    desk.driver.say_lock_screen(now.clone());
    desk.until(|model| *model.lock_screen() == now).await;
}

fn on_both(first: LoopState, second: LoopState) -> LockScreenNow {
    let mut now = up(first);
    now.pictures.push(LockScreenPicture { display: "b".into(), movement: second, ..now.pictures[0].clone() });
    now
}

async fn a_film_is_said_until_it_moves(cx: AsyncApp) {
    let desk = desk(cx);
    says(&desk, up(LoopState::Making(0.2))).await;
    assert_eq!(desk.read(|model| model.moving()), None, "nothing is set");
    desk.set(shows(HALO), None);
    assert_eq!(desk.read(|model| model.moving()), None, "the switch is off");
    switch(&desk, true);
    assert_eq!(desk.read(|model| (model.moving(), model.moving_note())), (soon(Some(0.2)), soon(Some(0.2))));
    says(&desk, up(LoopState::Waiting)).await;
    assert_eq!(desk.read(|model| model.moving()), soon(None));
    // Two sizes are one film that gets further.
    says(&desk, on_both(LoopState::Ready("/a.mov".into()), LoopState::Making(0.5))).await;
    assert_eq!(desk.read(|model| model.moving()), soon(Some(0.75)));
    let ready = || LoopState::Ready("/a.mov".into());
    says(&desk, on_both(ready(), ready())).await;
    assert_eq!(desk.read(|model| model.moving()), None);
    assert_eq!(desk.read(|model| model.moving_note()), Some(Moving::Now { name: "Slow Halo".into() }));
    // A film that was there from the start is no news.
    desk.go(|model, cx| model.dismiss_moving(cx));
    says(&desk, up(LoopState::Still)).await;
    says(&desk, up(ready())).await;
    assert_eq!(desk.read(|model| model.moving_note()), None);
}

async fn what_you_closed_stays_closed(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    switch(&desk, true);
    says(&desk, up(LoopState::Waiting)).await;
    desk.go(|model, cx| model.dismiss_moving(cx));
    for movement in [LoopState::Making(0.4), LoopState::Ready("/a.mov".into())] {
        says(&desk, up(movement)).await;
        assert_eq!(desk.read(|model| model.moving_note()), None);
    }
    // The menu bar goes on saying it, and the next picture is another thing.
    says(&desk, up(LoopState::Making(0.1))).await;
    assert_eq!(desk.read(|model| (model.moving(), model.moving_note())), (soon(Some(0.1)), soon(Some(0.1))));
    let refused = |app: &str| LockScreenNow {
        state: LockScreenState::Refused(LockScreenRefusal::Picked(Some(app.into()))),
        pictures: Vec::new(),
        ..Default::default()
    };
    says(&desk, refused("Bright Walls")).await;
    desk.go(|model, cx| model.dismiss_moving(cx));
    assert_eq!(desk.read(|model| model.moving_note()), None);
    says(&desk, up(LoopState::Ready("/a.mov".into()))).await;
    says(&desk, refused("Bright Walls")).await;
    assert_eq!(desk.read(|model| model.moving_note()), Some(Moving::Stands(Stands::OtherApp(Some("Bright Walls".into())))));
}

async fn a_lock_screen_that_stands_still_says_why(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    switch(&desk, true);
    let stands = |state: LockScreenState| LockScreenNow { state, ..up(LoopState::Ready("/a.mov".into())) };
    let ways = [
        (LockScreenState::Refused(LockScreenRefusal::Picked(None)), Some(Stands::OtherApp(None))),
        (LockScreenState::Refused(LockScreenRefusal::Full), Some(Stands::Trouble)),
        (LockScreenState::NotStarted, Some(Stands::Trouble)),
        (LockScreenState::NotInstalled, None),
        (LockScreenState::Starting, None),
    ];
    for (state, why) in ways {
        says(&desk, stands(state)).await;
        assert_eq!(desk.read(|model| model.moving()), why.map(Moving::Stands));
    }
    says(&desk, up(LoopState::Failed("No room".into()))).await;
    assert_eq!(desk.read(|model| model.moving()), Some(Moving::Stands(Stands::Film("Slow Halo".into()))));
    // One display went to somebody else: the other one still moves. Both did: then nothing does.
    let mut now = on_both(LoopState::Ready("/a.mov".into()), LoopState::Still);
    now.pictures[1].is_declined = true;
    says(&desk, now.clone()).await;
    assert_eq!(desk.read(|model| model.moving()), None);
    now.pictures[0].is_declined = true;
    says(&desk, now).await;
    assert_eq!(desk.read(|model| model.moving()), Some(Moving::Stands(Stands::OtherApp(None))));
}

async fn the_notice_about_a_picture_goes_on(cx: AsyncApp) {
    let desk = desk(cx);
    switch(&desk, true);
    desk.go(|model, cx| _ = model.put_on(Showing::Picture(HALO.into()), None, cx));
    assert_eq!(desk.notice().unwrap(), "Slow Halo is on your desktop");
    says(&desk, up(LoopState::Waiting)).await;
    assert_eq!(desk.notice().unwrap(), "Slow Halo is on your desktop. It moves on the lock screen in a few minutes");
    // Another notice is about something else.
    desk.go(|model, cx| model.show("Something else", cx));
    says(&desk, up(LoopState::Ready("/a.mov".into()))).await;
    says(&desk, up(LoopState::Waiting)).await;
    assert_eq!(desk.notice().unwrap(), "Something else");
}
