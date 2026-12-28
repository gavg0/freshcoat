//! Rules: nothing set means nothing touched, every display gets its own pixels once, changes come on time, the status says
//! only what is new, and nothing goes in circles.

use freshcoat_kit::{Place, Samples, SunLight};
use freshcoat_render::{Bitmap, PhotoShelf, WallpaperRenderer};

use super::{fake_mac::*, *};
use crate::{live::LiveWorld, spaces::file_name};

const EVENTS: [DesktopEvent; 6] =
    [DesktopEvent::Space, DesktopEvent::Displays, DesktopEvent::Woke, DesktopEvent::Clock, DesktopEvent::Appearance, DesktopEvent::Changed];

#[test]
fn nothing_set_means_nothing_touched() {
    let mac = Bench::new();
    mac.start();
    EVENTS.into_iter().for_each(|event| mac.happens(event));
    mac.pass(86_400.0);
    assert!(mac.set_count() == 0 && mac.draw_count() == 0 && !mac.has_alarm());
    assert!(mac.on_engine(DesktopEngine::own_wallpapers).is_empty());
}

#[test]
fn a_state_it_cant_read_touches_nothing() {
    let mac = Bench::new();
    std::fs::write(mac.folder.state(), b"{ half").unwrap();
    mac.start();
    assert_eq!(mac.set_count(), 0);
}

#[test]
fn every_display_gets_its_own_pixels_once() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    assert!(mac.both_show("blue-sheets"));
    assert_eq!(mac.set_count(), 2);
    for event in [DesktopEvent::Displays, DesktopEvent::Woke, DesktopEvent::Clock, DesktopEvent::Changed] {
        mac.happens(event);
    }
    assert_eq!(mac.set_count(), 2);
}

#[test]
fn a_space_gets_the_picture_when_it_comes_to_the_front_and_is_checked_again() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.goes_to(MBP, 1);
    mac.happens(DesktopEvent::Space);
    assert!(mac.shows(MBP, "blue-sheets") && mac.set_count() == 3);
    assert_eq!(mac.rings_in(), Some(0.5));
    // macOS reported the old Space the first time.
    mac.puts(MBP, 1, mine());
    mac.pass(1.0);
    assert!(mac.shows(MBP, "blue-sheets") && mac.set_count() == 4);
    assert!(!mac.has_alarm());
}

#[test]
fn a_new_display_gets_its_picture() {
    let mac = Bench::new();
    let memory = mac.memory(WIDE, picture("ice-halo"));
    let wide = mac.displays.borrow_mut().pop().unwrap();
    mac.start();
    mac.save(|state| {
        state.separate = true;
        state.shared = mac.running(picture("blue-sheets"));
        state.displays.extend([memory]);
    });
    mac.displays.borrow_mut().push(wide);
    mac.happens(DesktopEvent::Displays);
    assert!(mac.shows(MBP, "blue-sheets") && mac.shows(WIDE, "ice-halo"));
}

#[test]
fn a_full_screen_app_is_left_alone_until_you_leave_it() {
    let mac = Bench::new();
    mac.full_screen.borrow_mut().insert(MBP.into());
    mac.start();
    mac.set_to(picture("blue-sheets"));
    assert_eq!(mac.set_displays(), [WIDE]);
    mac.full_screen.borrow_mut().clear();
    mac.happens(DesktopEvent::Space);
    assert!(mac.shows(MBP, "blue-sheets"));
}

#[test]
fn the_next_picture_is_drawn_two_minutes_early_and_set_on_time() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(collection("glass-works"));
    assert!(mac.shows(MBP, "ember-pour"));
    assert_eq!(mac.rings_in(), Some(7200.0 - 120.0));
    mac.pass(7200.0 - 120.0);
    assert_eq!(mac.draws.borrow().last().map(|(recipe, _)| recipe.clone()), Some(recipe("golden-pour")));
    assert!(mac.shows(MBP, "ember-pour") && mac.set_count() == 2);
    mac.pass(121.0);
    assert!(mac.both_show("golden-pour") && mac.set_count() == 4);
}

#[test]
fn the_sun_moves_on_through_a_whole_day() {
    let mac = Bench::new();
    mac.start();
    mac.save(|state| state.place = Some(Place::new("Frankfurt", 50.11, 8.68)));
    mac.set_to(collection("paper-weather"));
    assert!(mac.shows_lit(MBP, "paper-sheets", SunLight::Sunset));
    mac.pass(3600.0 * 3.0);
    assert!(mac.shows_lit(MBP, "paper-sheets", SunLight::Night));
    let (sets, draws) = (mac.set_count(), mac.draw_count());
    mac.pass(86_400.0);
    assert!(mac.shows_lit(MBP, "paper-sheets", SunLight::Night));
    assert_eq!(mac.set_count() - sets, 12);
    assert!(mac.draw_count() - draws < 60);
}

#[test]
fn the_status_is_written_only_when_it_says_something_new() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(collection("glass-works"));
    let first = mac.folder.read_status().unwrap();
    assert_eq!((mac.slot(MBP).as_deref(), mac.problem(MBP)), (Some("starter-ember-pour"), None));
    assert_eq!(first.displays[MBP].next, Some(adding(mac.now.get(), 7200.0)));
    mac.moves_clock(60.0);
    mac.happens(DesktopEvent::Woke);
    assert_eq!(mac.folder.read_status().unwrap().at, first.at);
    mac.pass(7200.0);
    assert_eq!(mac.slot(MBP).as_deref(), Some("starter-golden-pour"));
}

#[test]
fn a_failure_is_tried_once_more_and_then_waits() {
    let mac = Bench::new();
    mac.start();
    mac.refuses.set(true);
    mac.set_to(picture("blue-sheets"));
    assert!(mac.problem(MBP).unwrap().starts_with("macOS didn't take the picture"));
    assert_eq!(mac.rings_in(), Some(30.0));
    let draws = mac.draw_count();
    mac.pass(3600.0);
    assert!(!mac.has_alarm() && mac.draw_count() == draws + 2);
    mac.refuses.set(false);
    mac.happens(DesktopEvent::Space);
    assert!(mac.shows(MBP, "blue-sheets") && mac.problem(MBP).is_none());
}

#[test]
fn a_clock_set_back_does_not_put_off_the_retry() {
    let mac = Bench::new();
    mac.start();
    mac.refuses.set(true);
    mac.set_to(picture("blue-sheets"));
    mac.happens(DesktopEvent::Space);
    assert_eq!(mac.rings_in(), Some(0.5));
    mac.moves_clock(-86_400.0);
    mac.happens(DesktopEvent::Clock);
    assert_eq!(mac.rings_in(), Some(30.0));
    mac.refuses.set(false);
    mac.pass(31.0);
    assert!(mac.shows(MBP, "blue-sheets") && !mac.has_alarm());
}

/// Documents can hold Focus pictures. They stay in the document and never come up.
#[test]
fn a_focus_picture_in_a_document_changes_nothing() {
    let mac = Bench::new();
    let mut glass = starter_collection("glass-works");
    let rule = |focus: &str| freshcoat_kit::FocusRule { focus: focus.into(), name: "Sleep".into(), picture: "starter-night-drops".into() };
    glass.focus = vec![rule("sleep"), rule("")];
    mac.folder.save_collection(&glass).unwrap();
    mac.start();
    mac.set_to(collection("glass-works"));
    assert!(mac.both_show("ember-pour"));
    let status = mac.folder.read_status().unwrap();
    assert!(!status.can_read_focus && status.focus.is_none() && status.focus_modes.is_empty());
}

#[test]
fn trimming_is_told_what_is_on_the_displays() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.try_on("ice-halo");
    let kept = mac.trims.borrow().last().cloned().unwrap();
    assert!(kept.contains(&file_name(&mac.on(MBP).file)) && kept.contains(&file_name(&mac.on(WIDE).file)));
    assert!(kept.contains(&drawing(&recipe("blue-sheets"), mac.size(MBP))));
}

#[test]
fn a_stopped_engine_does_nothing() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(collection("glass-works"));
    mac.on_engine(DesktopEngine::stop);
    assert!(!mac.has_alarm());
    let count = mac.set_count();
    mac.set_to(picture("blue-sheets"));
    mac.on_engine(DesktopEngine::put_back_now);
    assert_eq!(mac.set_count(), count);
    mac.on_engine(DesktopEngine::start);
    mac.on_engine(DesktopEngine::stop);
    mac.start();
    assert!(mac.shows(MBP, "blue-sheets"));
}

#[test]
fn stopping_in_the_middle_of_a_drawing_sets_nothing() {
    let mac = Bench::new();
    mac.start();
    *mac.while_drawing.borrow_mut() = Some(Box::new(|mac| mac.on_engine(DesktopEngine::stop)));
    mac.set_to(picture("blue-sheets"));
    assert_eq!(mac.set_count(), 0);
    mac.start();
    assert!(mac.both_show("blue-sheets") && mac.set_count() == 2);
}

#[test]
fn news_during_a_drawing_wins() {
    let mac = Bench::new();
    mac.start();
    *mac.while_drawing.borrow_mut() = Some(Box::new(|mac| {
        let mut state = mac.folder.read_state();
        state.shared = mac.running(picture("ice-halo"));
        mac.folder.save_state(&state).unwrap();
        let report = mac.report.borrow().clone().unwrap();
        report(DesktopEvent::Changed);
    }));
    mac.set_to(picture("blue-sheets"));
    assert!(mac.shows(MBP, "ice-halo") && mac.set_count() == 2);
}

#[test]
fn a_mac_that_forgets_the_picture_isnt_asked_forever() {
    let mac = Bench::new();
    mac.displays.borrow_mut().pop();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    for _ in 0..200 {
        mac.spaces.borrow_mut().clear();
        mac.happens(DesktopEvent::Changed);
    }
    assert_eq!(mac.set_count(), DesktopEngine::SETS_PER_MINUTE);
    mac.pass(61.0);
    assert!(mac.shows(MBP, "blue-sheets"));
}

/// A moment that has passed is looked at again later and later.
#[test]
fn a_moment_that_has_passed_doesnt_go_in_circles() {
    let mac = Bench::new();
    mac.start();
    mac.on_engine(|engine| {
        let late = [adding(mac.now.get(), -5.0)];
        let waits: Vec<_> = (0..7)
            .map(|_| {
                engine.0.set_alarm(&late);
                mac.rings_in().unwrap()
            })
            .collect();
        assert_eq!(waits, [1.0, 4.0, 16.0, 64.0, 256.0, 900.0, 900.0]);
        engine.0.set_alarm(&[adding(mac.now.get(), 10.0)]);
        assert_eq!(mac.rings_in(), Some(10.0));
    });
}

fn live(mac: &FakeMac) -> LiveWorld {
    let renderer = WallpaperRenderer::shared();
    let shelf = std::sync::Arc::new(PhotoShelf::new(mac.folder.clone(), std::sync::Arc::new(())));
    let meter = freshcoat_render::ToneMeter::new(mac.folder.clone(), shelf.clone(), renderer.clone());
    let cache = freshcoat_render::PictureCache::new(shelf, renderer, mac.folder.root.join("thumbnails"));
    LiveWorld::new(crate::RealMac::claim(), cache.into(), meter, || false)
}

#[test]
fn the_real_drawing_has_the_displays_pixels() {
    let mac = Bench::new();
    let (world, recipe, size) = (live(&mac), Samples::pictures()[0].recipe.clone(), freshcoat_kit::PixelSize::new(384, 160));
    let draw = || {
        let answer = Rc::new(RefCell::new(None));
        let (tell, drawn) = (answer.clone(), world.draw(&recipe, size));
        let _running = spawn(Box::pin(async move { *tell.borrow_mut() = Some(drawn.await) }));
        run_until(|| answer.borrow().is_some());
        answer.take().unwrap().unwrap()
    };
    let file = draw();
    assert_eq!(file_name(&file), drawing(&recipe, size));
    let image = Bitmap::read(&file).unwrap();
    assert_eq!((image.width, image.height), (384, 160));
    assert_eq!(draw(), file);
}

#[test]
fn a_copy_that_isnt_the_app_changes_nothing() {
    let mac = Bench::new();
    let world = live(&mac);
    let display = mac.displays.borrow()[0].clone();
    assert_eq!(world.set(&mine(), &display), Err("this copy of Freshcoat isn't the installed app.".into()));
    assert!(!world.can_spread());
}
