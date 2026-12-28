//! What is set, and what happens to it.

use std::time::Duration;

use freshcoat_desktop::DesktopProblem;
use freshcoat_kit::{Mode, PictureSlot, PixelSize, Samples, Showing, SunLight};
use freshcoat_model::{Like, Route, Section};
use freshcoat_render::Cancel;
use gpui::AsyncApp;

use crate::{desk::*, tests};

tests![
    starts_with_the_starters_and_nothing_set,
    setting_reaches_every_display_and_the_disk,
    one_display_can_go_its_own_way_and_come_back,
    a_lone_picture_becomes_a_collection_when_it_gets_a_mode,
    switching_modes_keeps_each_setup,
    an_unreadable_state_is_kept_and_said_out_loud,
    the_desktop_keeps_its_picture_when_its_collection_changes,
    stopping_leaves_the_desktop_alone_and_can_be_undone,
    your_own_wallpaper_comes_back_after_stopping,
    behind_a_full_screen_app_your_own_wallpaper_comes_back_later,
    what_cant_come_back_is_said_when_you_stop,
    a_try_on_from_before_a_crash_is_over_at_the_start,
    clearing_the_drawings_keeps_what_the_desktop_needs,
    pictures_leave_memory_after_the_last_page_closes,
    a_try_on_ends_with_freshcoat,
    the_accent_only_follows_when_it_is_switched_on,
    the_menu_bar_item_stays_switched_off,
    sounds_stay_switched_off,
    looking_for_updates_stays_switched_off,
    routes_survive_their_keys,
    the_newest_notice_wins_and_goes_by_itself,
];

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop(), wide()], false, cx)
}

async fn starts_with_the_starters_and_nothing_set(cx: AsyncApp) {
    let desk = desk(cx);
    desk.read(|model| {
        assert_eq!(model.collections().len(), Samples::collections().len());
        assert!(model.state().shared.is_none() && model.showing(None).is_none());
        assert_eq!(model.state().displays.len(), 2);
    });
}

async fn setting_reaches_every_display_and_the_disk(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    for display in ["a", "b"] {
        assert_eq!(desk.read(|model| model.showing(Some(display))).unwrap().slot.light, Some(SunLight::Sunset));
    }
    assert_eq!(desk.folder.read_state().shared.unwrap().showing, shows(HALO));
    assert_eq!(desk.driver.changes.get(), 1);
}

async fn one_display_can_go_its_own_way_and_come_back(cx: AsyncApp) {
    let desk = desk(cx);
    let on = |display: &str| desk.read(|model| model.running(Some(display)).map(|running| running.showing.clone())).unwrap();
    desk.set(shows(HALO), None);
    desk.set(shows(POSTERS), Some("b"));
    assert!(desk.read(|model| model.state().separate));
    assert_eq!((on("a"), on("b")), (shows(HALO), shows(POSTERS)));
    desk.go(|model, cx| model.set_separate(false, cx));
    assert_eq!(on("b"), shows(HALO));
    desk.go(|model, cx| model.set_separate(true, cx));
    assert_eq!(on("b"), shows(POSTERS));
}

async fn a_lone_picture_becomes_a_collection_when_it_gets_a_mode(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(Showing::Picture(BLUE.into()), None);
    assert!(desk.read(|model| model.collection_showing(None).is_none()));
    assert_eq!(desk.read(|model| model.showing(None)).unwrap().slot, PictureSlot::new(BLUE));
    desk.go(|model, cx| model.set_mode(Mode::Sun, None, cx));
    assert_eq!(desk.read(|model| model.collection_showing(None).cloned()).unwrap().name, "Blue Sheets");
    assert_eq!(desk.read(|model| model.showing(None)).unwrap().slot.light, Some(SunLight::Sunset));
}

async fn switching_modes_keeps_each_setup(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    desk.go(|model, cx| model.set_mode(Mode::Interval, None, cx));
    assert_eq!(desk.read(|model| model.showing(None)).unwrap().slot.light, None);
    desk.go(|model, cx| model.set_mode(Mode::Sun, None, cx));
    assert_eq!(desk.collection(HALO).sun.swaps[&SunLight::Night], DROPS);
}

async fn an_unreadable_state_is_kept_and_said_out_loud(cx: AsyncApp) {
    let first = desk(cx.clone());
    std::fs::write(first.folder.state(), br#"{"shared":{"showing":7},"separate":true}"#).unwrap();
    let next = Desk::at(now(), vec![laptop()], false, Some(first.folder.clone()), cx);
    assert!(next.read(|model| model.notice().is_some_and(|notice| notice.is_problem) && model.state().shared.is_none()));
    let aside = std::fs::read_to_string(first.folder.root.join("state-unreadable.json")).unwrap();
    assert!(aside.contains("\"showing\":7"));
}

async fn the_desktop_keeps_its_picture_when_its_collection_changes(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(GLASS), None);
    for _ in 0..3 {
        desk.go(|model, cx| model.skip(None, cx));
    }
    let showing = || desk.read(|model| model.showing(None)).unwrap();
    let shown = showing();
    desk.go(|model, cx| model.add(&[BLUE.into(), "starter-quiet-sun".into()], GLASS, Some(0), cx));
    assert_eq!((&showing().slot, showing().until), (&shown.slot, shown.until));
    let mut slower = desk.collection(GLASS);
    slower.interval.minutes = 240;
    desk.save(&slower);
    assert_eq!(showing().slot, shown.slot);
    assert_eq!(showing().until, Some(now() + Duration::from_secs(4 * 3600)));
    desk.delete(&desk.collection(GLASS).pictures[0]);
    assert_eq!(showing().slot, shown.slot);
    assert_eq!(desk.folder.read_state(), desk.read(|model| model.state().clone()));
}

async fn stopping_leaves_the_desktop_alone_and_can_be_undone(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(POSTERS), Some("b"));
    desk.go(|model, cx| model.stop(cx));
    assert!(desk.read(|model| model.running(Some("a")).is_none() && model.running(Some("b")).is_none()));
    assert!(desk.folder.read_state().shared.is_none());
    desk.undo();
    assert_eq!(desk.read(|model| model.running(Some("b")).cloned()).unwrap().showing, shows(POSTERS));
}

async fn your_own_wallpaper_comes_back_after_stopping(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(POSTERS), None);
    *desk.driver.own_wallpapers.borrow_mut() = vec![("a".into(), None), ("b".into(), None)];
    desk.go(|model, cx| model.refresh(cx));
    assert!(desk.read(|model| model.has_own_wallpaper()));
    desk.go(|model, cx| model.stop(cx));
    let actions = desk.read(|model| model.notice().map(|notice| (notice.action.clone(), notice.other.clone()))).unwrap();
    assert_eq!(actions, (Some("Undo".into()), Some("Put my wallpaper back".into())));
    desk.go(|model, cx| model.perform_other(cx));
    assert!(desk.driver.own_wallpapers.borrow().is_empty() && !desk.read(|model| model.has_own_wallpaper()));
    assert_eq!(desk.notice().as_deref(), Some("Your own wallpaper is back."));
    desk.undo();
    assert_eq!(desk.folder.read_state().shared.unwrap().showing, shows(POSTERS));
    // Asked for at once, one display can't.
    *desk.driver.own_wallpapers.borrow_mut() = vec![("a".into(), None), ("b".into(), Some(DesktopProblem::BeforeIsGone))];
    desk.go(|model, cx| model.put_own_back(cx));
    assert!(desk.folder.read_state().shared.is_none());
    let said = "Your own wallpaper is back, but not on 38-inch. The wallpaper from before was deleted, so it couldn't be put back.";
    assert_eq!(desk.notice().as_deref(), Some(said));
}

async fn behind_a_full_screen_app_your_own_wallpaper_comes_back_later(cx: AsyncApp) {
    let desk = desk(cx);
    let own = &desk.driver.own_wallpapers;
    let both = |a, b| vec![("a".to_owned(), a), ("b".to_owned(), b)];
    let before = desk.read(|model| model.before());
    desk.set(shows(POSTERS), None);
    *own.borrow_mut() = both(Some(DesktopProblem::FullScreen), None);
    desk.go(|model, cx| assert!(model.bring_back(&before, cx)));
    let said = desk.read(|model| model.notice().map(|notice| (notice.text.to_string(), notice.is_problem))).unwrap();
    assert!(said.0.contains("not on MacBook Pro.") && said.0.ends_with("Once you leave it, your wallpaper comes back.") && !said.1);
    // Still in front: it waits without a word.
    desk.go(|model, cx| {
        model.dismiss_notice(cx);
        model.refresh(cx);
    });
    assert!(own.borrow().len() == 1 && desk.notice().is_none());
    own.borrow_mut()[0].1 = None;
    desk.go(|model, cx| model.refresh(cx));
    assert!(own.borrow().is_empty() && desk.notice().is_none());
    // Something was set meanwhile: that stays.
    desk.set(shows(POSTERS), None);
    *own.borrow_mut() = both(Some(DesktopProblem::FullScreen), Some(DesktopProblem::FullScreen));
    desk.go(|model, cx| assert!(model.bring_back(&before, cx)));
    desk.set(shows(HALO), None);
    *own.borrow_mut() = both(None, None);
    desk.go(|model, cx| model.refresh(cx));
    assert_eq!(own.borrow().len(), 2);
}

async fn what_cant_come_back_is_said_when_you_stop(cx: AsyncApp) {
    let desk = desk(cx);
    let stops = |own: Vec<(String, Option<DesktopProblem>)>| {
        desk.set(shows(POSTERS), None);
        *desk.driver.own_wallpapers.borrow_mut() = own;
        desk.go(|model, cx| model.stop(cx));
        assert!(desk.read(|model| model.notice().is_some_and(|notice| notice.action.is_some() && notice.other.is_none())));
        desk.notice().unwrap()
    };
    assert!(stops(vec![("a".into(), Some(DesktopProblem::MovingLandscape))]).ends_with(&DesktopProblem::MovingLandscape.to_string()));
    assert!(stops(Vec::new()).ends_with("until you choose another in System Settings."));
}

async fn a_try_on_from_before_a_crash_is_over_at_the_start(cx: AsyncApp) {
    let first = desk(cx.clone());
    first.set(shows(HALO), None);
    first.go(|model, cx| model.try_on(&Samples::pictures()[3].recipe.clone(), None, cx));
    let next = Desk::at(now(), vec![laptop()], false, Some(first.folder.clone()), cx);
    assert!(next.read(|model| model.state().try_on.is_none()) && first.folder.read_state().try_on.is_none());
    assert_eq!(first.folder.read_state().shared.unwrap().showing, shows(HALO));
}

async fn clearing_the_drawings_keeps_what_the_desktop_needs(cx: AsyncApp) {
    let desk = desk(cx);
    std::fs::create_dir_all(desk.folder.desktop()).unwrap();
    let files = ["up.heic", "old.heic"].map(|name| desk.folder.desktop().join(name));
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(600);
    for file in &files {
        std::fs::write(file, b"drawn").unwrap();
        std::fs::File::options().append(true).open(file).unwrap().set_modified(long_ago).unwrap();
    }
    desk.driver.needed_drawings.borrow_mut().insert("up.heic".into());
    desk.go(|model, cx| model.clear_drawings(cx)).await;
    assert_eq!(files.map(|file| file.exists()), [true, false]);
}

async fn pictures_leave_memory_after_the_last_page_closes(cx: AsyncApp) {
    let desk = desk(cx);
    let (recipe, size) = (Samples::pictures()[0].recipe.clone(), PixelSize::new(48, 30));
    let cache = desk.read(|model| model.cache().clone());
    let is_known = || cache.known(&recipe, size).is_some();
    cache.thumbnail(&recipe, size, false, &Cancel::new()).unwrap();
    desk.go(|model, cx| {
        model.rest = Duration::from_millis(150);
        model.page_opened(cx);
        // Another page opens before the first one is gone.
        model.page_opened(cx);
    });
    desk.go(|model, cx| model.page_closed(cx));
    desk.wait(400).await;
    assert!(is_known());
    desk.go(|model, cx| {
        model.page_closed(cx);
        model.page_opened(cx);
    });
    desk.wait(400).await;
    assert!(is_known());
    desk.go(|model, cx| model.page_closed(cx));
    desk.until(|_| !is_known()).await;
}

async fn a_try_on_ends_with_freshcoat(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    let recipe = Samples::pictures()[3].recipe.clone();
    desk.go(|model, cx| model.try_on(&recipe, Some("b"), cx));
    assert!(desk.folder.read_state().try_on.is_some());
    desk.go(|model, _| model.quit());
    assert!(desk.folder.read_state().try_on.is_none() && desk.driver.put_backs.get() == 1);
    assert_eq!(desk.folder.read_state().shared.unwrap().showing, shows(HALO));
}

async fn the_accent_only_follows_when_it_is_switched_on(cx: AsyncApp) {
    let first = desk(cx.clone());
    assert!(!first.read(|model| model.accent_follows()) && first.driver.accent_follows.get().is_none());
    first.go(|model, cx| model.set_accent_follows(true, cx));
    assert_eq!(first.driver.accent_follows.get(), Some(true));
    let next = Desk::at(now(), vec![laptop()], false, Some(first.folder.clone()), cx);
    assert!(next.read(|model| model.accent_follows()));
    first.go(|model, cx| model.set_accent_follows(false, cx));
    assert_eq!(first.driver.accent_follows.get(), Some(false));
    assert!(first.driver.accents.borrow().is_empty());
}

async fn the_menu_bar_item_stays_switched_off(cx: AsyncApp) {
    let first = desk(cx.clone());
    assert!(first.read(|model| model.has_menu_bar_item()));
    first.go(|model, cx| model.set_menu_bar_item(false, cx));
    first.go(|model, cx| model.set_accent_follows(true, cx));
    let next = Desk::at(now(), vec![laptop()], false, Some(first.folder.clone()), cx);
    assert!(next.read(|model| !model.has_menu_bar_item() && model.accent_follows()));
    next.go(|model, cx| model.set_menu_bar_item(true, cx));
    assert!(next.read(|model| model.has_menu_bar_item()));
}

async fn sounds_stay_switched_off(cx: AsyncApp) {
    let first = desk(cx.clone());
    assert!(first.read(|model| model.has_sounds()), "until you say otherwise");
    first.go(|model, cx| model.set_sounds(false, cx));
    first.go(|model, cx| model.set_menu_bar_item(false, cx));
    let next = Desk::at(now(), vec![laptop()], false, Some(first.folder.clone()), cx);
    assert!(next.read(|model| !model.has_sounds() && !model.has_menu_bar_item()));
}

async fn looking_for_updates_stays_switched_off(cx: AsyncApp) {
    let first = desk(cx.clone());
    assert!(first.read(|model| model.looks_for_updates()), "once a day, until you say otherwise");
    first.go(|model, cx| model.set_looks_for_updates(false, cx));
    first.go(|model, cx| model.set_accent_follows(true, cx));
    let next = Desk::at(now(), vec![laptop()], false, Some(first.folder.clone()), cx);
    assert!(next.read(|model| !model.looks_for_updates() && model.accent_follows()));
}

async fn routes_survive_their_keys(_: AsyncApp) {
    let all = [Route::Home, Route::Collection("x-1".into()), Route::Shuffle, Route::Photo, Route::Studio, Route::Settings];
    let sections = [Section::Top, Section::Collections, Section::Pictures, Section::Screens].map(Route::Library);
    let styles = [Like::Nothing, Like::Collection("x-1".into()), Like::Picture("a/b".into())].map(Route::Styles);
    for route in all.into_iter().chain(sections).chain(styles) {
        assert_eq!(Route::from_key(&route.key()), Some(route));
    }
    for broken in ["styles/", "styles/collection", "styles/collection/", "styles/picture/", "styles/nobody/x-1"] {
        assert_eq!(Route::from_key(broken), None, "{broken}");
    }
    // What older versions called pages of their own.
    assert_eq!(Route::from_key("collections"), Some(Route::Library(Section::Collections)));
    assert_eq!(Route::from_key("screens"), Some(Route::Library(Section::Screens)));
    assert_eq!(Route::from_key("nope"), None);
}

async fn the_newest_notice_wins_and_goes_by_itself(cx: AsyncApp) {
    let desk = desk(cx);
    desk.go(|model, cx| {
        model.show_with("Deleted Ember Pour", "Undo", cx, |model, cx| model.show("Back again", cx));
        assert_eq!(model.notice().and_then(|notice| notice.action.as_deref()), Some("Undo"));
        model.perform_notice(cx);
    });
    assert_eq!(desk.notice().as_deref(), Some("Back again"));
    desk.wait(2000).await;
    assert!(desk.notice().is_some());
    desk.until(|model| model.notice().is_none()).await;
}
