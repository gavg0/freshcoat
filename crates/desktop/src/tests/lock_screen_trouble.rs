//! What goes wrong on a real Mac: races, an extension that doesn't start or doesn't answer, and what the user sees of it.

use std::sync::atomic::{AtomicBool, Ordering};

use objc2_foundation::NSPropertyListFormat;

use super::{
    choose::{Choose, Ending, Place},
    desk::*,
    fake::*,
    store::Wish,
    *,
};
use crate::{
    engine::{DesktopEngine, fake_mac::*},
    plist::Value,
    world::DesktopEvent,
};

const ON: LockScreenState = LockScreenState::On { playing: false };

// Races

#[test]
fn an_agent_that_writes_over_the_choice_when_it_ends_is_ended_once_more() {
    let desk = Desk::new(true);
    desk.agent.change(|rules| rules.writes_at_end = true);
    desk.start();
    desk.set_to("blue-sheets");
    // Something was set a moment ago and isn't in the file yet.
    *desk.agent.while_registering.lock().unwrap() = Some(Box::new(|agent| agent.gives(WIDE, &space_id(WIDE, 0), IMAGE)));
    desk.pass(10.0);
    assert!(desk.agent.is_up_everywhere(MBP) && desk.agent.is_up_everywhere(WIDE), "{}", desk.log());
    assert_eq!((desk.ends(), desk.lock().state()), (2, ON));
}

#[test]
fn an_agent_that_never_keeps_the_choice_is_left_alone_soon() {
    let desk = Desk::new(true);
    desk.agent.change(|rules| rules.refuses_the_choice = true);
    desk.start();
    desk.set_to("blue-sheets");
    desk.pass(300.0);
    assert_eq!(desk.ends(), 2);
    assert!(matches!(desk.lock().state(), LockScreenState::Refused(_)));
    assert!(desk.mac.both_show("blue-sheets") && desk.agent.is_up_nowhere());
}

#[test]
fn an_agent_that_tidies_up_has_kept_the_choice() {
    let desk = Desk::new(true);
    desk.agent.change(|rules| rules.tidies_up = true);
    desk.start();
    desk.set_to("blue-sheets");
    desk.pass(60.0);
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON), "{}", desk.log());
    let before = std::fs::read(desk.mac.folder.root.join("live/macos-before.plist")).unwrap();
    assert_ne!(Store::read(&before).unwrap().spaces().count(), desk.agent.store().spaces().count());
}

#[test]
fn switched_off_while_it_is_being_chosen() {
    let desk = Desk::new(false);
    desk.start();
    desk.set_to("blue-sheets");
    desk.pass(5.0);
    let lock = desk.lock();
    lock.switch(true);
    crate::later::run_until(|| lock.0.choosing.borrow().is_some());
    desk.switch(false);
    desk.pass(20.0);
    assert_eq!(lock.state(), LockScreenState::Off);
    assert!(!desk.agent.is_up(MBP) && !desk.agent.is_up(WIDE) && desk.mac.both_show("blue-sheets"));
    assert!(lock.0.memo.borrow().displays.is_empty());
}

#[test]
fn a_choice_nobody_wants_any_more_ends_nothing() {
    let desk = Desk::on_with("blue-sheets");
    let stop = Arc::new(AtomicBool::new(false));
    let choose = || Choose {
        agent: desk.agent.clone(),
        log: Arc::new(Log::none()),
        folder: desk.mac.folder.clone(),
        wish: Wish { displays: vec![MBP.into(), WIDE.into()], others: Vec::new(), has_main: true, at: BEFORE },
        places: vec![Place { space: None, display: MBP.into(), since: BEFORE }],
        ends_anyway: true,
        extension_too: false,
        is_fresh: false,
        stop: stop.clone(),
    };
    let stops = stop.clone();
    *desk.agent.while_registering.lock().unwrap() = Some(Box::new(move |_| stops.store(true, Ordering::Release)));
    assert_eq!((choose().run(), desk.ends()), (Ending::Stopped, 1));
    // Everything is chosen already, and it is ended all the same when somebody still wants it.
    stop.store(false, Ordering::Release);
    assert_eq!((choose().run(), desk.ends()), (Ending::Chosen(true), 2));
}

#[test]
fn nothing_goes_on_after_the_engine_ended() {
    let desk = Desk::new(true);
    desk.start();
    desk.set_to("blue-sheets");
    desk.mac.on_engine(DesktopEngine::stop);
    desk.pass(100.0);
    assert_eq!((desk.ends(), desk.agent.rules().store_writes), (0, 0));
}

// Leaving and coming back

#[test]
fn every_space_is_healed_however_many_there_are() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.change(|rules| rules.names_the_last = true);
    let shown = desk.mac.on(MBP);
    for space in 3..7 {
        desk.mac.puts(MBP, space, shown.clone());
        desk.agent.adds_space(MBP, space_id(MBP, space));
        desk.agent.gives(MBP, &space_id(MBP, space), PROVIDER);
    }
    desk.pass(1.0);
    desk.switch(false);
    desk.pass(5.0);
    for space in 1..7 {
        assert!(desk.agent.provider(MBP, &space_id(MBP, space)) == PROVIDER);
        desk.goes_to(MBP, space);
        assert!(!desk.agent.is_up(MBP) && desk.mac.shows(MBP, "blue-sheets"), "{space}");
        desk.pass(5.0);
    }
}

#[test]
fn a_display_that_is_away_keeps_its_still_after_switching_off() {
    let desk = Desk::on_with("blue-sheets");
    let still = desk.scene().displays[WIDE].name();
    desk.mac.displays.borrow_mut().pop();
    desk.happens(DesktopEvent::Displays);
    desk.switch(false);
    for space in 0..3 {
        desk.goes_to(MBP, space);
        desk.pass(5.0);
    }
    assert!([0, 1, 2].iter().all(|space| desk.agent.provider(MBP, &space_id(MBP, *space)) == IMAGE));
    desk.set_to("ice-halo");
    assert!(desk.mac.trims.borrow().last().is_some_and(|kept| kept.contains(&still)));
}

#[test]
fn what_was_there_before_freshcoat_is_kept_once() {
    let desk = Desk::on_with("blue-sheets");
    let file = desk.mac.folder.root.join("live/macos-before.plist");
    let before = std::fs::read(&file).unwrap();
    desk.switch(false);
    desk.pass(5.0);
    // Every record is another one, as after months.
    let Some(Value::Dict(mut root)) = crate::plist::parse(&before) else { panic!("a store") };
    root.insert("SystemDefault".into(), individual("com.apple.wallpaper.choice.aerials", BEFORE + 1.0));
    desk.agent.puts_store(store_bytes(&root, NSPropertyListFormat::BinaryFormat_v1_0));
    desk.switch(true);
    desk.pass(8.0);
    assert_eq!((desk.lock().state(), desk.ends()), (ON, 2));
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

// What the user sees when it can't be

#[test]
fn a_strange_store_is_left_alone_and_said() {
    for bytes in [b"no property list".to_vec(), Vec::new()] {
        let desk = Desk::new(true);
        desk.start();
        desk.set_to("blue-sheets");
        desk.pass(1.0);
        desk.agent.puts_store(bytes);
        desk.pass(100.0);
        assert!(matches!(desk.lock().state(), LockScreenState::Refused(_)), "{:?}", desk.lock().state());
        assert_eq!((desk.ends(), desk.agent.rules().store_writes), (0, 0));
        assert!(desk.mac.both_show("blue-sheets"));
    }
}

#[test]
fn an_extension_macos_doesnt_take_is_said_and_can_be_tried_again() {
    let desk = Desk::new(true);
    desk.agent.change(|rules| rules.registers = Err("macOS didn't accept it.".into()));
    desk.start();
    desk.set_to("blue-sheets");
    desk.pass(100.0);
    assert_eq!(desk.lock().state(), LockScreenState::Refused("macOS didn't accept it.".into()));
    assert_eq!((desk.agent.rules().registrations, desk.ends()), (1, 0));
    desk.agent.change(|rules| rules.registers = Ok(()));
    desk.try_again();
    desk.pass(8.0);
    assert_eq!((desk.lock().state(), desk.ends()), (ON, 1));
}

#[test]
fn an_extension_that_never_starts_gives_the_plain_picture_back() {
    let desk = Desk::new(true);
    desk.agent.change(|rules| rules.starts = false);
    desk.start();
    desk.set_to("blue-sheets");
    desk.pass(31.0);
    assert_eq!(desk.lock().state(), LockScreenState::NotStarted);
    desk.pass(100.0);
    // Chosen, and two more tries.
    assert_eq!((desk.lock().state(), desk.ends()), (LockScreenState::NotStarted, 3), "{}", desk.log());
    assert!(desk.mac.both_show("blue-sheets") && !desk.agent.is_up(MBP) && !desk.agent.is_up(WIDE));
    // Not again unasked: not after a night, not after a restart.
    desk.agent.sleeps(true);
    desk.pass(70.0);
    desk.agent.sleeps(false);
    desk.happens(DesktopEvent::Woke);
    desk.pass(70.0);
    desk.set_to("ice-halo");
    desk.restart(true);
    desk.pass(100.0);
    assert_eq!((desk.lock().state(), desk.ends()), (LockScreenState::NotStarted, 3));
    assert!(desk.mac.both_show("ice-halo"));

    desk.agent.change(|rules| rules.starts = true);
    desk.try_again();
    desk.pass(8.0);
    assert_eq!((desk.lock().state(), desk.ends()), (ON, 4), "{}", desk.log());
    assert!(desk.shows(MBP, "ice-halo") && desk.agent.is_up_everywhere(MBP));
}

#[test]
fn an_extension_that_died_is_started_again() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.dies();
    desk.pass(40.0);
    assert_eq!((desk.ends(), desk.lock().state(), desk.agent.rules().store_writes), (2, ON, 1), "{}", desk.log());
    // What macOS knows of the extension is good enough for that.
    assert_eq!((desk.agent.rules().registrations, desk.agent.rules().fresh), (2, 1));
    // Again and again: less and less often, and in the end plain pictures.
    desk.agent.change(|rules| rules.starts = false);
    desk.agent.dies();
    desk.pass(1200.0);
    assert_eq!((desk.ends(), desk.lock().state()), (5, LockScreenState::NotStarted), "{}", desk.log());
    assert!(desk.mac.both_show("blue-sheets") && !desk.agent.is_up(MBP));
    // It has worked here, so the next day it may try again.
    desk.agent.change(|rules| rules.starts = true);
    desk.agent.sleeps(true);
    desk.pass(120.0);
    assert_eq!(desk.ends(), 5);
    desk.agent.naps(30_000.0);
    desk.agent.sleeps(false);
    desk.happens(DesktopEvent::Woke);
    desk.pass(70.0);
    assert_eq!((desk.ends(), desk.lock().state()), (6, ON), "{}", desk.log());
}

#[test]
fn nothing_is_ended_while_the_displays_sleep() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.sleeps(true);
    desk.pass(61.0);
    desk.agent.dies();
    desk.pass(600.0);
    assert_eq!(desk.ends(), 1);
    desk.agent.sleeps(false);
    desk.happens(DesktopEvent::Woke);
    desk.pass(20.0);
    assert_eq!((desk.ends(), desk.lock().state()), (2, ON));
}

#[test]
fn a_closed_lid_is_a_night_too() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.dies();
    desk.pass(6.0);
    desk.agent.naps(30_000.0);
    desk.settle();
    desk.pass(6.0);
    assert_eq!(desk.ends(), 1, "macOS gets its time to start it: {}", desk.log());
    desk.agent.comes_back();
    desk.pass(10.0);
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON), "{}", desk.log());

    desk.agent.change(|rules| rules.starts = false);
    desk.agent.dies();
    desk.pass(1200.0);
    let ends = desk.ends();
    assert_eq!(desk.lock().state(), LockScreenState::NotStarted);
    desk.agent.change(|rules| rules.starts = true);
    desk.pass(600.0);
    assert_eq!((desk.ends(), desk.lock().state()), (ends, LockScreenState::NotStarted));
    desk.agent.naps(30_000.0);
    desk.settle();
    desk.pass(10.0);
    assert_eq!((desk.ends(), desk.lock().state()), (ends + 1, ON), "{}", desk.log());
}

#[test]
fn an_extension_that_can_no_longer_isnt_on_for_ever() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.change(|rules| (rules.surfaces, rules.problem) = (0, 5));
    desk.agent.reads_scene(0, 5);
    desk.pass(100.0);
    assert_eq!((desk.lock().state(), desk.ends()), (LockScreenState::NotStarted, 2), "{}", desk.log());
    assert!(desk.mac.both_show("blue-sheets") && !desk.agent.is_up(MBP));
}

#[test]
fn a_scene_that_isnt_taken_is_said_again_and_then_the_agent_ends() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.change(|rules| rules.hears = false);
    desk.set_to("ice-halo");
    let posts = desk.agent.rules().posts;
    desk.pass(15.0);
    assert!(desk.agent.rules().posts > posts && desk.ends() == 1);
    desk.pass(35.0);
    assert_eq!((desk.ends(), desk.agent.rules().extension_ends, desk.lock().state()), (2, 1, ON), "{}", desk.log());
}

#[test]
fn an_extension_that_says_it_cant_is_given_up() {
    let desk = Desk::new(true);
    desk.agent.change(|rules| (rules.surfaces, rules.problem) = (0, 1));
    desk.start();
    desk.set_to("blue-sheets");
    desk.pass(100.0);
    assert_eq!((desk.lock().state(), desk.ends()), (LockScreenState::NotStarted, 1));
    assert!(desk.mac.both_show("blue-sheets") && !desk.agent.is_up(MBP));
}

#[test]
fn surfaces_without_the_picture_never_count_as_working() {
    // It can't read the scene, or doesn't hear that there is one.
    for problem in [2, 0] {
        let desk = Desk::new(true);
        desk.agent.change(|rules| (rules.is_blind, rules.problem) = (true, problem));
        desk.start();
        desk.set_to("blue-sheets");
        for _ in 0..30 {
            desk.pass(5.0);
            assert_ne!(desk.lock().state(), ON);
        }
        assert_eq!((desk.lock().state(), desk.ends()), (LockScreenState::NotStarted, 3), "{}", desk.log());
        assert!(desk.mac.both_show("blue-sheets") && !desk.agent.is_up(MBP) && !desk.agent.is_up(WIDE), "{}", desk.log());
    }
}

#[test]
fn after_logging_in_macos_gets_time_to_start_the_extension() {
    let desk = Desk::on_with("blue-sheets");
    desk.mac.on_engine(DesktopEngine::stop);
    desk.agent.dies();
    desk.made_with(true);
    desk.start();
    desk.pass(15.0);
    assert_eq!((desk.ends(), desk.lock().state()), (1, LockScreenState::Starting));
    desk.agent.comes_back();
    desk.pass(10.0);
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON), "{}", desk.log());
}

#[test]
fn locking_the_mac_is_said() {
    let desk = Desk::on_with("blue-sheets");
    let told = Rc::new(RefCell::new(Vec::new()));
    let (tell, lock) = (told.clone(), Rc::downgrade(&desk.lock().0));
    desk.lock().on_change(move || {
        let state = LockScreen(lock.upgrade().expect("it lives")).state();
        tell.borrow_mut().push(state);
    });
    desk.agent.plays(1);
    desk.settle();
    assert_eq!(told.borrow().last(), Some(&LockScreenState::On { playing: true }));
}

#[test]
fn a_copy_that_isnt_installed_changes_nothing() {
    let desk = Desk::new(true);
    desk.agent.change(|rules| rules.installed = false);
    desk.restart(true);
    desk.set_to("blue-sheets");
    desk.pass(100.0);
    assert_eq!(desk.lock().state(), LockScreenState::NotInstalled);
    desk.switch(false);
    desk.switch(true);
    desk.try_again();
    assert!(desk.mac.all_of_both_show("blue-sheets") && desk.agent.is_up_nowhere());
    assert_eq!((desk.agent.rules().registrations, desk.ends()), (0, 0));
    assert!(Scene::load(&desk.mac.folder).is_none());
    assert_eq!(desk.picture_on(MBP).recipe, Some(recipe("blue-sheets")));
}
