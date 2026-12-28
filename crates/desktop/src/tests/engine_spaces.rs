//! Every desktop of a display, also the ones that aren't in front.

use super::{fake_mac::*, *};
use crate::spaces::file_name;

#[test]
fn every_desktop_changes_in_the_same_moment() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.set_to(collection("glass-works"));
    assert!(mac.all_of_both_show("ember-pour"));
    mac.pass(7199.0);
    assert!(mac.all_show(MBP, "ember-pour") && mac.spread_count() == 3);
    mac.pass(1.0);
    assert!(mac.all_of_both_show("golden-pour"));
    assert_eq!((mac.set_count(), mac.spread_count()), (4, 6));
    // Arriving there changes nothing any more.
    mac.goes_to(MBP, 2);
    mac.happens(DesktopEvent::Space);
    mac.pass(1.0);
    assert_eq!((mac.set_count(), mac.spread_count()), (4, 6));
}

#[test]
fn a_desktop_that_is_behind_is_caught_up_when_the_front_is_right_already() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    let sets = mac.set_count();
    mac.puts(MBP, 2, mine());
    mac.happens(DesktopEvent::Woke);
    assert!(mac.all_show(MBP, "blue-sheets") && mac.set_count() == sets);
}

#[test]
fn a_try_on_stays_on_the_desktop_in_front() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    let spreads = mac.spread_count();
    mac.try_on("ice-halo");
    assert!(mac.shows(MBP, "ice-halo") && mac.spread_count() == spreads);
    // It follows you, and the desktop you left still has it when it ends.
    mac.goes_to(MBP, 1);
    mac.happens(DesktopEvent::Space);
    assert!(mac.shows(MBP, "ice-halo") && mac.spread_count() == spreads);
    mac.end_try_on();
    assert!(mac.all_of_both_show("blue-sheets"));
}

#[test]
fn keeping_a_try_on_gives_it_to_every_desktop() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.try_on("ice-halo");
    assert_eq!(mac.spread_count(), 0);
    mac.keep("ice-halo");
    assert!(mac.all_of_both_show("ice-halo"));
}

#[test]
fn displays_with_their_own_picture_give_it_to_their_own_desktops() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.save(|state| {
        state.separate = true;
        state.shared = mac.running(picture("blue-sheets"));
        state.displays.extend([mac.memory(WIDE, picture("ice-halo"))]);
    });
    assert!(mac.all_show(MBP, "blue-sheets") && mac.all_show(WIDE, "ice-halo"));
}

#[test]
fn a_display_with_nothing_set_keeps_all_its_desktops() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.happens(DesktopEvent::Space);
    assert_eq!(mac.spread_count(), 0);
    mac.save(|state| {
        state.separate = true;
        state.displays.extend([mac.memory(WIDE, picture("ice-halo"))]);
    });
    assert!(mac.all_show(WIDE, "ice-halo") && (0..3).all(|space| mac.space(MBP, space) == mine()));
}

#[test]
fn desktops_behind_a_full_screen_app_change_on_time() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.full_screen.borrow_mut().insert(MBP.into());
    mac.start();
    mac.set_to(collection("glass-works"));
    assert!(mac.all_show(MBP, "ember-pour") && mac.set_displays() == [WIDE]);
    mac.pass(7200.0);
    assert!(mac.all_show(MBP, "golden-pour") && mac.set_displays() == [WIDE, WIDE]);
    let status = mac.folder.read_status().unwrap().displays[MBP].clone();
    assert_eq!(status.slot.unwrap().picture, "starter-golden-pour");
    assert_eq!(file_name(status.file.unwrap().as_ref()), file_name(&mac.on(MBP).file));
    mac.full_screen.borrow_mut().clear();
    mac.happens(DesktopEvent::Space);
    assert!(mac.all_show(MBP, "golden-pour") && mac.set_count() == 2);
}

#[test]
fn a_try_on_left_behind_a_full_screen_app_ends_there() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.try_on("ice-halo");
    let (spreads, sets) = (mac.spread_count(), mac.set_count());
    mac.full_screen.borrow_mut().insert(MBP.into());
    mac.happens(DesktopEvent::Space);
    assert!(mac.shows(MBP, "ice-halo") && mac.spread_count() == spreads && mac.set_count() == sets);
    mac.end_try_on();
    assert!(mac.all_show(MBP, "blue-sheets") && mac.set_displays()[sets..] == [WIDE]);
}

#[test]
fn a_try_on_kept_behind_a_full_screen_app_is_not_put_back_later() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.try_on("ice-halo");
    mac.full_screen.borrow_mut().insert(MBP.into());
    mac.keep("ice-halo");
    mac.full_screen.borrow_mut().clear();
    mac.save(|state| state.shared = None);
    assert!(mac.all_show(MBP, "ice-halo"));
}

#[test]
fn a_drawing_that_fails_behind_a_full_screen_app_leaves_the_front_alone() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.try_on("ice-halo");
    mac.full_screen.borrow_mut().insert(MBP.into());
    mac.fails_drawing(|_| true);
    let sets = mac.set_count();
    mac.keep("blue-sheets");
    assert!(!mac.set_displays()[sets..].contains(&MBP.to_owned()) && mac.spread_count() == 0);
    assert!(mac.problem(MBP).is_some());
    mac.fails_drawing(|_| false);
    mac.pass(31.0);
    assert!(mac.all_show(MBP, "blue-sheets"));
}

#[test]
fn without_the_call_a_desktop_changes_when_you_arrive() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.can_spread.set(false);
    mac.full_screen.borrow_mut().insert(WIDE.into());
    mac.restart();
    mac.set_to(picture("blue-sheets"));
    assert!(mac.shows(MBP, "blue-sheets") && mac.space(MBP, 1) == mine());
    assert!(mac.draw_count() == 1 && mac.folder.read_status().unwrap().displays[WIDE].file.is_none());
    mac.goes_to(MBP, 1);
    mac.happens(DesktopEvent::Space);
    assert!(mac.shows(MBP, "blue-sheets"));
    mac.full_screen.borrow_mut().clear();
    mac.happens(DesktopEvent::Space);
    assert!(mac.shows(WIDE, "blue-sheets"));
}
