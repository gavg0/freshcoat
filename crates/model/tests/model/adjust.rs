//! What is changed beside a picture works at once and can be taken back.

use freshcoat_kit::{Mode, PhotoBase, Recipe, Rect, Showing, WallpaperCollection};
use freshcoat_model::{Navigator, Origin, Route, Section, Setting};
use gpui::{AppContext, AsyncApp};

use crate::{desk::*, tests};

tests![
    steps_in_a_row_go_back_to_the_first,
    from_the_sun_to_a_rhythm_is_one_step,
    a_way_back_leaves_other_changes_alone,
    single_keeps_what_is_up_and_goes_back_to_the_round,
    a_lone_picture_gets_a_collection_and_loses_it_again,
    one_that_isnt_on_changes_nothing_on_the_desktop,
    putting_something_on_can_be_taken_back,
    a_way_back_ends_with_something_newer,
    a_display_that_is_away_keeps_its_own,
    displays_and_the_lock_screen_go_back_too,
    a_display_says_what_it_shows,
    the_last_tool_is_remembered,
    the_library_is_one_page_with_four_ways_in,
];

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop(), wide()], false, cx)
}

async fn steps_in_a_row_go_back_to_the_first(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(GLASS), None);
    let step = |by: i64| desk.go(|model, cx| model.adjust(GLASS, Setting::Interval, |one| one.interval = one.interval.stepped(by), cx));
    let minutes = || desk.collection(GLASS).interval.minutes;
    let first = minutes();
    let up = desk.up();
    step(1);
    step(1);
    assert!(minutes() > first && desk.up() == up);
    assert!(desk.notice().unwrap().starts_with("Glass Works changes every"));
    desk.undo();
    assert_eq!((minutes(), desk.notice()), (first, None));
    // There and back again leaves nothing to take back.
    step(1);
    step(-1);
    assert_eq!((minutes(), desk.notice()), (first, None));
    assert_eq!(desk.folder.read::<WallpaperCollection>(&desk.folder.collection_file(GLASS)).unwrap().interval.minutes, first);
}

async fn from_the_sun_to_a_rhythm_is_one_step(cx: AsyncApp) {
    let desk = desk(cx);
    desk.go(|model, cx| model.adjust_mode(&shows(GLASS), Mode::Sun, cx));
    // Something else in between, so what comes next isn't one go with that.
    desk.go(|model, cx| model.rename_collection(HALO, "Halo", cx));
    let how = || (desk.collection(GLASS).mode, desk.collection(GLASS).interval.minutes);
    let before = how();
    let every = |minutes: i64| desk.go(|model, cx| model.adjust_rhythm(GLASS, minutes, cx));
    every(1440);
    assert_eq!((how(), desk.notice().as_deref()), ((Mode::Interval, 1440), Some("Glass Works changes every day")));
    every(30);
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert_eq!(how(), (Mode::Interval, 1440));
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert_eq!(how(), before, "both are back");
    assert!(desk.go(|model, cx| model.redo(cx) && model.redo(cx)));
    assert_eq!(how(), (Mode::Interval, 30));
}

async fn a_way_back_leaves_other_changes_alone(cx: AsyncApp) {
    let desk = desk(cx);
    let was = desk.collection(GLASS);
    desk.go(|model, cx| model.adjust(GLASS, Setting::Random, |one| one.interval.random = !one.interval.random, cx));
    desk.go(|model, cx| _ = model.add(&[BLUE.into()], GLASS, None, cx));
    desk.go(|model, cx| model.rename_collection(GLASS, "Panes", cx));
    desk.undo();
    let now = desk.collection(GLASS);
    assert_eq!(now.interval, was.interval);
    assert!(now.name == "Panes" && now.pictures.contains(&BLUE.to_owned()));
    // Another setting starts its own way back.
    desk.go(|model, cx| model.adjust(GLASS, Setting::Random, |one| one.interval.random = true, cx));
    desk.go(|model, cx| model.adjust(GLASS, Setting::DarkOnly, |one| one.dark_only = !one.dark_only, cx));
    desk.undo();
    let now = desk.collection(GLASS);
    assert!(now.interval.random && now.dark_only == was.dark_only);
}

async fn single_keeps_what_is_up_and_goes_back_to_the_round(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(GLASS), None);
    desk.go(|model, cx| model.skip(None, cx));
    let up = desk.up();
    let was = desk.collection(GLASS);
    desk.go(|model, cx| model.adjust_mode(&shows(GLASS), Mode::Single, cx));
    assert_eq!((desk.collection(GLASS).mode, desk.up()), (Mode::Single, up.clone()));
    desk.undo();
    let now = desk.collection(GLASS);
    assert_eq!((now.mode, now.single, desk.up()), (was.mode, was.single, up));
}

async fn a_lone_picture_gets_a_collection_and_loses_it_again(cx: AsyncApp) {
    let desk = desk(cx);
    let blue = Showing::Picture(BLUE.into());
    let count = desk.read(|model| model.collections().len());
    desk.set(shows(HALO), None);
    desk.set(blue.clone(), Some("b"));
    let next = desk.go(|model, cx| model.adjust_mode(&blue, Mode::Interval, cx));
    let on = |display: &str| desk.read(|model| model.running(Some(display)).map(|running| running.showing.clone())).unwrap();
    assert!(next != blue && on("b") == next && on("a") == shows(HALO));
    desk.undo();
    assert_eq!((on("a"), on("b")), (shows(HALO), blue.clone()));
    assert_eq!(desk.read(|model| model.collections().len()), count);
    // With something in it by then it stays.
    let Showing::Collection(made) = desk.go(|model, cx| model.adjust_mode(&blue, Mode::Sun, cx)) else { panic!("a collection") };
    desk.go(|model, cx| _ = model.add(&[EMBER.into()], &made, None, cx));
    desk.undo();
    assert_eq!((on("b"), desk.collection(&made).pictures.len()), (blue, 2));
}

async fn one_that_isnt_on_changes_nothing_on_the_desktop(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    let state = desk.read(|model| model.state().clone());
    desk.go(|model, cx| model.adjust_mode(&shows(GLASS), Mode::Sun, cx));
    let next = desk.go(|model, cx| model.adjust_mode(&Showing::Picture(BLUE.into()), Mode::Interval, cx));
    assert_eq!(desk.read(|model| model.state().clone()), state);
    desk.undo();
    let Showing::Collection(made) = next else { panic!("a collection") };
    assert!(desk.read(|model| model.collection(&made).is_none() && model.picture(BLUE).is_some()));
}

async fn putting_something_on_can_be_taken_back(cx: AsyncApp) {
    let desk = desk(cx);
    let on = |display: &str| desk.read(|model| model.running(Some(display)).map(|running| running.showing.clone()));
    assert!(desk.go(|model, cx| model.put_on(shows(HALO), None, cx)));
    assert_eq!(desk.notice().as_deref(), Some("Slow Halo is on every display"));
    desk.undo();
    assert_eq!((on("a"), on("b")), (None, None));
    desk.set(shows(HALO), None);
    assert!(desk.go(|model, cx| model.put_on(Showing::Picture(BLUE.into()), Some("b"), cx)));
    assert_eq!(desk.notice().as_deref(), Some("Blue Sheets is on 38-inch"));
    assert_eq!(on("b"), Some(Showing::Picture(BLUE.into())));
    desk.undo();
    assert_eq!((on("a"), on("b")), (Some(shows(HALO)), Some(shows(HALO))));
    assert!(!desk.go(|model, cx| model.put_on(shows("nope"), None, cx)));
}

async fn a_way_back_ends_with_something_newer(cx: AsyncApp) {
    let desk = desk(cx);
    let on = || desk.read(|model| model.running(None).map(|running| running.showing.clone()));
    desk.go(|model, cx| model.put_on(shows(GLASS), None, cx));
    desk.go(|model, cx| model.skip(None, cx));
    assert!(desk.has_way_back(), "still the same one");
    // As the menu bar does it, without a word.
    desk.set(shows(HALO), None);
    assert!(!desk.has_way_back());
    desk.undo();
    assert_eq!(on(), Some(shows(HALO)));

    let change = |desk: &Desk| desk.go(|model, cx| model.adjust(GLASS, Setting::DarkOnly, |one| one.dark_only = !one.dark_only, cx));
    change(&desk);
    let mut now = desk.collection(GLASS);
    now.interval = now.interval.stepped(1);
    desk.save(&now);
    assert!(desk.has_way_back(), "that was another setting");
    now.dark_only = !now.dark_only;
    desk.save(&now);
    assert!(!desk.has_way_back());
    desk.undo();
    assert_eq!(desk.collection(GLASS).dark_only, now.dark_only);
}

async fn a_display_that_is_away_keeps_its_own(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    desk.set(Showing::Picture(BLUE.into()), Some("b"));
    desk.displays.borrow_mut().pop();
    desk.go(|model, cx| model.refresh(cx));
    assert!(desk.read(|model| model.is_used(BLUE, None)), "it waits for its display");
    desk.go(|model, cx| model.put_on(shows(POSTERS), None, cx));
    assert_eq!(desk.notice().as_deref(), Some("Posters is on your desktop. Slow Halo stopped."));
    desk.displays.borrow_mut().push(wide());
    desk.go(|model, cx| model.refresh(cx));
    let on = |display: &str| desk.read(|model| model.running(Some(display)).map(|running| running.showing.clone())).unwrap();
    assert_eq!((on("a"), on("b")), (shows(POSTERS), Showing::Picture(BLUE.into())));
}

async fn displays_and_the_lock_screen_go_back_too(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    desk.set(shows(POSTERS), Some("b"));
    let on = |display: &str| desk.read(|model| model.running(Some(display)).map(|running| running.showing.clone())).unwrap();
    desk.go(|model, cx| model.adjust_separate(false, cx));
    assert_eq!(on("b"), shows(HALO));
    desk.undo();
    assert_eq!((on("a"), on("b")), (shows(HALO), shows(POSTERS)));
    desk.go(|model, cx| model.adjust_lock_screen(true, cx));
    assert!(desk.read(|model| model.moves_on_lock_screen()));
    desk.undo();
    assert!(!desk.read(|model| model.moves_on_lock_screen()));
}

async fn a_display_says_what_it_shows(cx: AsyncApp) {
    let desk = desk(cx);
    assert!(desk.read(|model| model.on_display(None).is_none() && !model.on_now().is_set));
    desk.set(shows(HALO), None);
    desk.set(shows(GLASS), Some("b"));
    let wide = desk.read(|model| model.on_display(Some("b"))).unwrap();
    assert!(wide.is_set && wide.title == "Glass Works");
    assert!(desk.read(|model| model.up_next(&wide)).len() > 2);
    let other = desk.read(|model| model.as_if_on(&shows(POSTERS)));
    assert!(!other.is_set && other.now.is_some());
    assert!(desk.read(|model| model.up_next(&other)).is_empty() && !desk.read(|model| model.coming(&other)).is_empty());
}

async fn the_last_tool_is_remembered(cx: AsyncApp) {
    let first = desk(cx.clone());
    assert_eq!(first.read(|model| model.home_tool().map(str::to_owned)), None);
    first.go(|model, cx| model.set_home_tool("studio", cx));
    first.go(|model, cx| model.set_accent_follows(true, cx));
    let next = Desk::at(now(), vec![laptop()], false, Some(first.folder.clone()), cx);
    assert_eq!(next.read(|model| model.home_tool().map(str::to_owned)).as_deref(), Some("studio"));
}

async fn the_library_is_one_page_with_four_ways_in(cx: AsyncApp) {
    let navigator = cx.clone().update(|cx| cx.new(Navigator::new));
    let mut cx = cx;
    navigator.update(&mut cx, |navigator, cx| {
        let origin = Origin { place: Rect::new(10.0, 20.0, 300.0, 200.0), radius: 12.0, recipe: Recipe::plain(PhotoBase::file("a.png")) };
        navigator.open_out_of(Route::Library(Section::Pictures), Some(origin.clone()), cx);
        let page = navigator.pages()[1].clone();
        assert_eq!(page.out_of, Some(origin));
        let asked = navigator.asked();
        navigator.open(Route::Library(Section::Screens), cx);
        navigator.open(Route::Library(Section::Screens), cx);
        assert_eq!((navigator.pages().len(), navigator.pages()[1].id, navigator.asked()), (2, page.id, asked + 2));
        assert_eq!(*navigator.current(), Route::Library(Section::Screens));
        navigator.open(Route::Studio, cx);
        navigator.open(Route::LIBRARY, cx);
        assert_eq!(navigator.pages().len(), 4);
        navigator.open(Route::Home, cx);
        assert_eq!(navigator.pages().len(), 1);
    });
}
