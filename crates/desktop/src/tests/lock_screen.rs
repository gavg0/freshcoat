//! The engine, the lock screen and macOS together.

use super::{desk::*, fake::*, *};
use crate::{
    engine::{DesktopEngine, fake_mac::*},
    world::DesktopEvent,
};

const ON: LockScreenState = LockScreenState::On { playing: false };

// Choosing

#[test]
fn a_picture_is_set_the_plain_way_first_and_then_freshcoat_is_chosen_once() {
    let desk = Desk::new(true);
    desk.start();
    assert_eq!(desk.lock().state(), ON);
    desk.set_to("blue-sheets");
    assert!(desk.mac.all_of_both_show("blue-sheets"));
    assert_eq!((desk.ends(), desk.lock().state()), (0, LockScreenState::Starting));
    desk.pass(8.0);
    assert_eq!(desk.lock().state(), ON);
    assert_eq!((desk.ends(), desk.agent.rules().store_writes), (1, 1));
    assert!(desk.agent.is_up_everywhere(MBP) && desk.agent.is_up_everywhere(WIDE));
    assert!(desk.shows(MBP, "blue-sheets") && desk.shows(WIDE, "blue-sheets"));
    assert_eq!(desk.scene().other, desk.scene().displays.get(MBP).cloned());
    let before = std::fs::read(desk.mac.folder.root.join("live/macos-before.plist")).expect("a copy");
    assert!(!Store::read(&before).expect("a store").has_ours());
    // Nothing more, whatever the engine looks at.
    let sets = desk.mac.set_count();
    for event in [DesktopEvent::Space, DesktopEvent::Woke, DesktopEvent::Displays, DesktopEvent::Appearance] {
        desk.happens(event);
    }
    desk.pass(700.0);
    assert_eq!((desk.ends(), desk.agent.rules().store_writes, desk.mac.set_count()), (1, 1, sets));
    assert_eq!(desk.lock().state(), ON);
}

#[test]
fn switching_on_hands_over_what_is_up_and_off_gives_it_back() {
    let desk = Desk::new(false);
    desk.start();
    desk.set_to("blue-sheets");
    desk.pass(5.0);
    assert_eq!((desk.lock().state(), desk.ends()), (LockScreenState::Off, 0));
    let sets = desk.mac.set_count();
    desk.switch(true);
    desk.pass(5.0);
    assert_eq!((desk.lock().state(), desk.ends(), desk.mac.set_count()), (ON, 1, sets));
    assert!(desk.agent.is_up_everywhere(MBP) && desk.agent.is_up_everywhere(WIDE));

    desk.set_to("ice-halo");
    assert_eq!((desk.ends(), desk.mac.set_count()), (1, sets));
    desk.switch(false);
    assert!(desk.mac.all_of_both_show("ice-halo"));
    desk.pass(10.0);
    assert_eq!((desk.lock().state(), desk.ends()), (LockScreenState::Off, 1));
    assert!(desk.agent.is_up_nowhere());
    let sets = desk.mac.set_count();
    desk.happens(DesktopEvent::Woke);
    desk.pass(100.0);
    assert_eq!(desk.mac.set_count(), sets);
}

#[test]
fn a_space_that_kept_the_extension_after_switching_off_is_healed_when_you_get_there() {
    let desk = Desk::on_with("blue-sheets");
    // macOS names the picture from before for the Spaces behind, so nothing is set there.
    desk.switch(false);
    desk.pass(5.0);
    assert!(!desk.agent.is_up(MBP) && !desk.agent.is_up_nowhere());
    desk.goes_to(MBP, 1);
    assert!(!desk.agent.is_up(MBP) && desk.mac.shows(MBP, "blue-sheets"));
    desk.goes_to(MBP, 2);
    desk.goes_to(WIDE, 1);
    assert!(desk.agent.is_up_nowhere());
}

#[test]
fn a_new_picture_only_changes_the_scene() {
    let desk = Desk::on_with("blue-sheets");
    let (sets, spreads, revision) = (desk.mac.set_count(), desk.mac.spread_count(), desk.scene().revision);
    desk.set_to("ice-halo");
    assert!(desk.shows(MBP, "ice-halo") && desk.shows(WIDE, "ice-halo"));
    desk.pass(60.0);
    assert_eq!((desk.mac.set_count(), desk.mac.spread_count(), desk.ends()), (sets, spreads, 1));
    // One for each display.
    assert_eq!(desk.scene().revision, revision + 2);
    assert_eq!(desk.lock().state(), ON);
    assert_eq!(desk.picture_on(MBP).recipe, Some(recipe("ice-halo")));
}

#[test]
fn two_displays_with_their_own_pictures_are_two_entries() {
    let desk = Desk::on_with("blue-sheets");
    let own = desk.mac.memory(WIDE, picture("ice-halo"));
    desk.mac.save(|state| {
        state.separate = true;
        state.displays.insert(own.0, own.1);
        let own = desk.mac.memory(MBP, picture("golden-pour"));
        state.displays.insert(own.0, own.1);
    });
    desk.settle();
    assert!(desk.shows(MBP, "golden-pour") && desk.shows(WIDE, "ice-halo"), "{:?}", desk.scene());
    assert_eq!(desk.scene().other, desk.scene().displays.get(MBP).cloned());
}

#[test]
fn a_display_without_a_picture_keeps_its_own() {
    let desk = Desk::new(true);
    desk.start();
    let own = desk.mac.memory(MBP, picture("golden-pour"));
    desk.mac.save(|state| {
        state.separate = true;
        state.displays.insert(own.0, own.1);
    });
    desk.pass(8.0);
    assert!(desk.agent.is_up_everywhere(MBP));
    assert_eq!(desk.agent.provider(WIDE, &space_id(WIDE, 0)), IMAGE);
    assert_eq!(desk.agent.provider(WIDE, &space_id(WIDE, 1)), IMAGE);
    assert_eq!(desk.mac.on(WIDE), mine());
}

#[test]
fn ten_changes_in_a_second_end_with_the_last_one() {
    let names = ["ice-halo", "golden-pour", "blue-sheets"];
    let desk = Desk::new(true);
    desk.start();
    (0..10).for_each(|index| desk.set_to(names[index % 3]));
    assert_eq!(desk.ends(), 0);
    desk.pass(8.0);
    assert_eq!(desk.ends(), 1);
    assert!(desk.shows(MBP, names[0]) && desk.shows(WIDE, names[0]));
    (0..11).for_each(|index| desk.set_to(names[index % 3]));
    assert!(desk.shows(MBP, names[1]) && desk.shows(WIDE, names[1]));
    desk.pass(30.0);
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON));
}

#[test]
fn the_scene_counts_on_from_zero_after_the_last_number() {
    let desk = Desk::on_with("blue-sheets");
    desk.mac.on_engine(DesktopEngine::stop);
    let last = Scene { revision: u16::MAX, ..desk.scene() };
    last.save(&desk.mac.folder).unwrap();
    desk.agent.reads_scene(1, 0);
    desk.restart(true);
    desk.mac.save(|state| state.shared = desk.mac.running(picture("ice-halo")));
    desk.settle();
    assert_eq!(desk.scene().revision, 1);
    desk.pass(60.0);
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON));
}

// Starting again

#[test]
fn a_restart_leaves_everything_as_it_is() {
    let desk = Desk::on_with("blue-sheets");
    let (scene, sets, rules) = (desk.scene(), desk.mac.set_count(), desk.agent.rules());
    desk.restart(true);
    desk.pass(60.0);
    assert_eq!(desk.lock().state(), ON);
    assert_eq!((desk.scene(), desk.mac.set_count()), (scene, sets));
    let now = desk.agent.rules();
    assert_eq!(
        (now.ends, now.store_writes, now.registrations, now.posts),
        (rules.ends, rules.store_writes, rules.registrations, rules.posts)
    );
    // What is up is known again without the engine.
    assert_eq!(desk.picture_on(WIDE).recipe, Some(recipe("blue-sheets")));
}

#[test]
fn a_new_version_of_the_extension_is_started_once() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.change(|rules| rules.version = "0.3.1".into());
    desk.restart(true);
    desk.pass(60.0);
    let rules = desk.agent.rules();
    assert_eq!((rules.ends, rules.extension_ends, rules.store_writes, rules.registrations, rules.fresh), (2, 1, 1, 2, 2));
    assert_eq!(desk.lock().state(), ON);
}

#[test]
fn a_start_with_the_switch_off_takes_the_desktop_back() {
    let desk = Desk::on_with("blue-sheets");
    desk.restart(false);
    assert!(!desk.agent.is_up(MBP) && !desk.agent.is_up(WIDE));
    assert!(desk.mac.both_show("blue-sheets"));
    let sets = desk.mac.set_count();
    desk.pass(100.0);
    desk.happens(DesktopEvent::Woke);
    assert_eq!((desk.mac.set_count(), desk.ends()), (sets, 1));
}

#[test]
fn an_older_freshcoat_in_between_isnt_another_wallpaper() {
    let desk = Desk::on_with("blue-sheets");
    desk.pass(5.0);
    desk.runs_an_older_one(|desk| {
        desk.set_to("ice-halo");
        desk.pass(5.0);
        assert!(desk.mac.both_show("ice-halo") && !desk.agent.is_up(MBP) && !desk.agent.is_up(WIDE));
    });
    desk.made_with(true);
    desk.start();
    desk.pass(10.0);
    assert_eq!((desk.lock().state(), desk.ends()), (ON, 2), "{}", desk.log());
    assert!(desk.agent.is_up_everywhere(MBP) && desk.agent.is_up_everywhere(WIDE));
    assert!(desk.shows(MBP, "ice-halo") && desk.shows(WIDE, "ice-halo"));
}

// Trying on

#[test]
fn a_try_on_changes_the_scene_and_goes_back() {
    let desk = Desk::on_with("blue-sheets");
    let sets = desk.mac.set_count();
    desk.mac.try_on("ice-halo");
    assert!(desk.shows(MBP, "ice-halo") && desk.shows(WIDE, "ice-halo"));
    desk.pass(20.0);
    desk.mac.end_try_on();
    desk.settle();
    assert!(desk.shows(MBP, "blue-sheets") && desk.shows(WIDE, "blue-sheets"));
    desk.pass(20.0);
    assert_eq!((desk.mac.set_count(), desk.ends(), desk.lock().state()), (sets, 1, ON));
}

#[test]
fn quitting_during_a_try_on_goes_back_at_once() {
    let desk = Desk::on_with("blue-sheets");
    desk.mac.try_on("ice-halo");
    assert!(desk.shows(MBP, "ice-halo"));
    desk.mac.on_engine(DesktopEngine::put_back_now);
    assert!(desk.shows(MBP, "blue-sheets") && desk.shows(WIDE, "blue-sheets"));
}

#[test]
fn a_try_on_with_nothing_set_never_touches_macos_settings() {
    let desk = Desk::new(true);
    desk.start();
    desk.mac.try_on("ice-halo");
    assert!(desk.mac.both_show("ice-halo"));
    desk.pass(30.0);
    desk.mac.end_try_on();
    desk.pass(30.0);
    assert!(desk.mac.on(MBP) == mine() && desk.mac.on(WIDE) == mine());
    assert_eq!((desk.ends(), desk.agent.rules().store_writes), (0, 0));
    // Kept, it is a picture like any other.
    desk.mac.try_on("ice-halo");
    desk.mac.keep("ice-halo");
    desk.pass(8.0);
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON));
    assert!(desk.shows(MBP, "ice-halo"));
}

#[test]
fn switching_on_waits_for_the_end_of_a_try_on() {
    let desk = Desk::new(false);
    desk.start();
    desk.set_to("blue-sheets");
    desk.mac.try_on("ice-halo");
    desk.switch(true);
    desk.pass(30.0);
    assert!(desk.mac.both_show("ice-halo") && desk.ends() == 0);
    desk.mac.end_try_on();
    desk.pass(65.0);
    assert!(desk.shows(MBP, "blue-sheets") && desk.agent.is_up_everywhere(MBP));
}

#[test]
fn switching_off_during_a_try_on_still_goes_back_to_the_right_picture() {
    let desk = Desk::on_with("blue-sheets");
    desk.mac.try_on("ice-halo");
    desk.switch(false);
    assert!(desk.mac.both_show("ice-halo"));
    desk.pass(5.0);
    desk.mac.end_try_on();
    assert!(desk.mac.both_show("blue-sheets"));
    assert!(!desk.agent.is_up(MBP) && !desk.agent.is_up(WIDE));
}

// Somebody else's wallpaper

#[test]
fn another_wallpaper_picked_in_system_settings_is_never_replaced_by_the_extension() {
    let desk = Desk::on_with("blue-sheets");
    desk.pass(10.0);
    for (display, count) in [(MBP, 3), (WIDE, 2)] {
        (0..count).for_each(|space| desk.agent.gives(display, &space_id(display, space), "com.apple.wallpaper.choice.aerials"));
    }
    desk.pass(30.0);
    desk.happens(DesktopEvent::Space);
    assert_eq!(desk.lock().state(), LockScreenState::Refused(LockScreenRefusal::Picked(None)));
    for name in ["ice-halo", "golden-pour"] {
        desk.set_to(name);
        desk.pass(600.0);
    }
    desk.restart(true);
    desk.pass(100.0);
    assert_eq!((desk.ends(), desk.agent.rules().store_writes), (1, 1));
    assert!(desk.agent.is_up_nowhere() && desk.mac.both_show("golden-pour"), "as today the engine sets its picture");
    assert!(matches!(desk.lock().state(), LockScreenState::Refused(_)));

    // Trying again is for what doesn't work. This works as somebody wants it.
    desk.try_again();
    desk.pass(60.0);
    assert_eq!((desk.ends(), desk.lock().state()), (1, LockScreenState::Refused(LockScreenRefusal::Picked(None))));
    desk.lock().use_again(None);
    desk.settle();
    desk.pass(8.0);
    assert_eq!((desk.ends(), desk.lock().state()), (2, ON));
    assert!(desk.agent.is_up_everywhere(MBP) && desk.shows(MBP, "golden-pour"));
}

#[test]
fn freshcoat_picked_again_in_system_settings_counts() {
    let desk = Desk::on_with("blue-sheets");
    let give = |provider| {
        for (display, count) in [(MBP, 3), (WIDE, 2)] {
            (0..count).for_each(|space| desk.agent.gives(display, &space_id(display, space), provider));
        }
        desk.pass(5.0);
        desk.happens(DesktopEvent::Space);
        desk.pass(10.0);
    };
    desk.pass(5.0);
    give("com.apple.wallpaper.choice.aerials");
    assert!(matches!(desk.lock().state(), LockScreenState::Refused(_)));
    give(PROVIDER);
    assert_eq!((desk.lock().state(), desk.ends()), (ON, 1), "{}", desk.log());
    desk.set_to("ice-halo");
    assert!(desk.shows(MBP, "ice-halo"));
}

#[test]
fn your_own_wallpaper_comes_back_and_stays() {
    let desk = Desk::on_with("blue-sheets");
    desk.mac.save(|state| state.shared = None);
    desk.settle();
    assert!(desk.agent.is_up(MBP), "clearing leaves the picture where it is");
    assert_eq!(desk.lock().state(), ON);
    let back = desk.mac.on_engine(DesktopEngine::put_back_own_wallpapers);
    assert!(back.iter().all(|(_, done)| done.is_ok()) && back.len() == 2, "{back:?}");
    desk.settle();
    assert_eq!((desk.mac.on(MBP), desk.mac.on(WIDE)), (mine(), mine()));
    desk.pass(100.0);
    desk.happens(DesktopEvent::Woke);
    desk.pass(600.0);
    assert!(desk.agent.is_up_nowhere() && desk.mac.on(MBP) == mine());
    assert_eq!((desk.ends(), desk.scene().displays.len()), (1, 0));
    // A new picture is a new beginning.
    desk.set_to("ice-halo");
    desk.pass(8.0);
    assert_eq!((desk.ends(), desk.lock().state()), (2, ON));
}

#[test]
fn your_own_wallpaper_from_before_is_remembered_with_the_switch_on() {
    let desk = Desk::on_with("blue-sheets");
    desk.set_to("ice-halo");
    let own = desk.mac.on_engine(DesktopEngine::own_wallpapers);
    assert_eq!((own.get(MBP), own.get(WIDE)), (Some(&mine()), Some(&mine())));
}

#[test]
fn a_wallpaper_put_on_while_freshcoat_is_being_chosen_wins() {
    let desk = Desk::new(true);
    desk.start();
    desk.set_to("blue-sheets");
    desk.pass(2.0);
    desk.agent.passes(2.0);
    // Dropped on it by the page while the store is written: the main thread is free all the time.
    desk.lock().0.soon();
    crate::later::run_until(|| desk.lock().0.choosing.borrow().is_some());
    desk.mac.folder.save_state(&freshcoat_kit::DesktopState { shared: None, ..desk.mac.folder.read_state() }).unwrap();
    let back = desk.mac.on_engine(DesktopEngine::put_back_own_wallpapers);
    assert!(back.iter().all(|(_, done)| done.is_ok()), "{back:?}");
    desk.settle();
    desk.pass(30.0);
    let is_mine = |display| desk.mac.on(display).file == mine().file && !desk.agent.is_up(display);
    assert!(is_mine(MBP) && is_mine(WIDE), "{}", desk.log());
    for (display, space) in [(MBP, 1), (MBP, 2), (WIDE, 1)] {
        desk.goes_to(display, space);
        // On the next desktop before macOS wrote down anything about the last one.
        desk.pass(4.0);
        assert!(is_mine(display), "{}", desk.log());
    }
    assert!(desk.agent.is_up_nowhere());
}

#[test]
fn freshcoat_picked_in_system_settings_after_your_own_came_back_stays() {
    let desk = Desk::on_with("blue-sheets");
    desk.mac.save(|state| state.shared = None);
    desk.mac.on_engine(DesktopEngine::put_back_own_wallpapers);
    desk.settle();
    desk.pass(10.0);
    assert!(desk.agent.is_up_nowhere());
    let sets = desk.mac.set_count();
    desk.agent.gives(MBP, &space_id(MBP, 0), PROVIDER);
    desk.pass(5.0);
    desk.happens(DesktopEvent::Space);
    desk.pass(20.0);
    assert!(desk.agent.is_up(MBP) && desk.mac.set_count() == sets, "{}", desk.log());
}

// What macOS loses

#[test]
fn what_macos_lost_is_chosen_again() {
    let desk = Desk::on_with("blue-sheets");
    // A desktop made since then, with a wallpaper nobody picked.
    desk.agent.adds_space(MBP, "new".into());
    desk.agent.gives(MBP, "new", IMAGE);
    desk.pass(1.0);
    desk.happens(DesktopEvent::Space);
    desk.pass(10.0);
    assert!(desk.agent.is_up_everywhere(MBP), "{}", desk.log());
    assert_eq!((desk.ends(), desk.lock().state()), (2, ON));
    // The whole file as it was once.
    let before = std::fs::read(desk.mac.folder.root.join("live/macos-before.plist")).unwrap();
    desk.agent.puts_store(before);
    desk.happens(DesktopEvent::Woke);
    desk.pass(40.0);
    assert_eq!((desk.ends(), desk.lock().state()), (3, ON), "{}", desk.log());
}

#[test]
fn a_pick_on_another_desktop_isnt_lost_with_the_one_in_front() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.adds_space(MBP, space_id(MBP, 3));
    desk.agent.gives(MBP, &space_id(MBP, 3), IMAGE);
    desk.mac.puts(MBP, 3, mine());
    desk.pass(1.0);
    desk.goes_to(MBP, 3);
    // Before Freshcoat is chosen on the new one, you pick something on another.
    desk.agent.gives(MBP, &space_id(MBP, 1), "com.apple.wallpaper.choice.aerials");
    desk.pass(30.0);
    assert_eq!(desk.agent.provider(MBP, &space_id(MBP, 1)), "com.apple.wallpaper.choice.aerials", "{}", desk.log());
    assert_eq!(desk.ends(), 1);
}

#[test]
fn a_display_that_comes_back_after_weeks_shows_what_is_set_now() {
    let desk = Desk::on_with("blue-sheets");
    let wide = desk.mac.displays.borrow_mut().pop().unwrap();
    desk.happens(DesktopEvent::Displays);
    desk.set_to("ice-halo");
    desk.pass(600.0);
    assert!(desk.shows(WIDE, "blue-sheets") && desk.shows(MBP, "ice-halo"));
    desk.mac.displays.borrow_mut().push(wide);
    desk.happens(DesktopEvent::Displays);
    assert!(desk.shows(WIDE, "ice-halo"));
    desk.pass(30.0);
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON));
}

#[test]
fn a_new_display_is_chosen_too() {
    let desk = Desk::new(true);
    let wide = desk.mac.displays.borrow_mut().pop().unwrap();
    desk.start();
    desk.set_to("blue-sheets");
    desk.pass(8.0);
    assert!(desk.agent.is_up_everywhere(MBP) && !desk.agent.is_up(WIDE));
    desk.mac.displays.borrow_mut().push(wide);
    desk.happens(DesktopEvent::Displays);
    assert!(desk.mac.shows(WIDE, "blue-sheets"));
    desk.pass(10.0);
    assert!(desk.agent.is_up_everywhere(WIDE) && desk.shows(WIDE, "blue-sheets"));
    assert_eq!((desk.ends(), desk.lock().state()), (2, ON));
}

#[test]
fn behind_a_full_screen_app_the_scene_changes_all_the_same() {
    let desk = Desk::on_with("blue-sheets");
    desk.mac.full_screen.borrow_mut().insert(MBP.into());
    desk.set_to("ice-halo");
    assert!(desk.shows(MBP, "ice-halo") && desk.shows(WIDE, "ice-halo"));
}
