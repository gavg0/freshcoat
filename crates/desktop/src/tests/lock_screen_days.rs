//! Bad days: how often macOS's wallpaper agent is ended at worst, when there is a new chance, and that there is always a normal
//! desktop picture in the end.

use std::os::unix::fs::PermissionsExt;

use super::{desk::*, fake::*, *};
use crate::{engine::fake_mac::*, world::DesktopEvent};

const ON: LockScreenState = LockScreenState::On { playing: false };

impl Desk {
    /// Twenty seconds at a time and nothing from the engine, as a whole day takes too long otherwise.
    fn step(&self) {
        self.agent.passes(20.0);
        rings(self.agent.now());
        self.settle();
    }

    /// A day on which the displays sleep for a moment every ten minutes.
    fn day(&self, happens: impl Fn(u32)) {
        for step in 0..86_400 / 20 {
            if step % 30 == 0 {
                self.agent.sleeps(true);
                self.step();
                self.agent.sleeps(false);
                self.happens(DesktopEvent::Woke);
            }
            happens(step);
            self.step();
        }
    }

    /// Cleared in Freshcoat: what is up stays, and the engine sets nothing more.
    fn clears(&self) {
        self.mac.save(|state| state.shared = None);
        self.settle();
    }

    fn falls_for_good(&self) {
        self.agent.change(|rules| rules.starts = false);
        self.agent.dies();
        self.pass(1200.0);
        assert_eq!(self.lock().state(), LockScreenState::NotStarted, "{}", self.log());
    }
}

// How often

#[test]
fn an_extension_that_never_comes_back_ends_the_agent_24_times_a_day_at_most() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.change(|rules| rules.starts = false);
    desk.agent.dies();
    desk.day(|_| ());
    assert_eq!(desk.ends() - 1, 24);
    assert!(desk.mac.both_show("blue-sheets"));
}

#[test]
fn an_extension_that_dies_every_eleven_minutes_ends_it_24_times_a_day_at_most() {
    let desk = Desk::on_with("blue-sheets");
    desk.day(|step| {
        if step % 33 == 32 {
            desk.agent.dies();
        }
    });
    assert_eq!(desk.ends() - 1, 24);
}

#[test]
fn an_extension_that_only_says_it_cant_is_started_a_few_times_a_day() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.change(|rules| (rules.surfaces, rules.problem) = (0, 5));
    desk.agent.reads_scene(0, 5);
    desk.day(|_| ());
    assert_eq!(desk.ends() - 1, 6);
}

#[test]
fn a_night_is_a_new_chance_and_a_short_sleep_is_none() {
    let desk = Desk::on_with("blue-sheets");
    desk.falls_for_good();
    desk.agent.change(|rules| rules.starts = true);
    let ends = desk.ends();
    for _ in 0..20 {
        desk.agent.naps(300.0);
        desk.settle();
        desk.pass(10.0);
    }
    assert_eq!((desk.ends(), desk.lock().state()), (ends, LockScreenState::NotStarted));
    desk.agent.naps(6.0 * 3600.0);
    desk.settle();
    desk.pass(10.0);
    assert_eq!((desk.ends(), desk.lock().state()), (ends + 1, ON), "{}", desk.log());
}

#[test]
fn a_choice_macos_loses_again_and_again_is_given_up_and_said() {
    let desk = Desk::on_with("blue-sheets");
    let before = std::fs::read(desk.mac.folder.root.join("live/macos-before.plist")).unwrap();
    for _ in 0..5 {
        desk.agent.puts_store(before.clone());
        desk.happens(DesktopEvent::Woke);
        desk.pass(700.0);
    }
    assert_eq!((desk.ends(), desk.lock().state()), (5, LockScreenState::NotStarted), "{}", desk.log());
    assert!(desk.mac.both_show("blue-sheets"));
}

#[test]
fn while_the_next_try_is_minutes_away_it_isnt_said_to_start() {
    let desk = Desk::on_with("blue-sheets");
    let before = std::fs::read(desk.mac.folder.root.join("live/macos-before.plist")).unwrap();
    for _ in 0..3 {
        desk.agent.puts_store(before.clone());
        desk.happens(DesktopEvent::Woke);
        desk.pass(130.0);
    }
    assert_eq!((desk.ends(), desk.lock().state()), (4, ON), "{}", desk.log());
    desk.agent.puts_store(before);
    desk.happens(DesktopEvent::Woke);
    desk.pass(1.0);
    assert_eq!((desk.ends(), desk.lock().state()), (4, LockScreenState::NotStarted), "{}", desk.log());
}

// A normal desktop picture in the end

#[test]
fn switched_off_after_failing_a_display_that_came_back_is_plain_too() {
    let desk = Desk::on_with("blue-sheets");
    let wide = desk.mac.displays.borrow_mut().pop().unwrap();
    desk.happens(DesktopEvent::Displays);
    desk.clears();
    desk.falls_for_good();
    desk.mac.displays.borrow_mut().push(wide);
    desk.happens(DesktopEvent::Displays);
    desk.pass(5.0);
    assert!(desk.agent.is_up(WIDE), "nothing is set there, so the engine leaves it alone");
    desk.switch(false);
    desk.pass(5.0);
    assert!(!desk.agent.is_up(WIDE), "{}", desk.log());
}

#[test]
fn behind_a_full_screen_app_it_becomes_plain_as_soon_as_that_is_gone() {
    let desk = Desk::on_with("blue-sheets");
    desk.clears();
    desk.mac.full_screen.borrow_mut().insert(MBP.into());
    desk.switch(false);
    desk.pass(300.0);
    assert!(desk.agent.is_up(MBP) && !desk.agent.is_up(WIDE), "{}", desk.log());
    desk.mac.full_screen.borrow_mut().clear();
    desk.pass(65.0);
    assert!(!desk.agent.is_up(MBP), "{}", desk.log());
}

#[test]
fn switched_off_while_macos_settings_cant_be_read() {
    let desk = Desk::on_with("blue-sheets");
    desk.clears();
    desk.agent.puts_store(b"no property list".to_vec());
    assert!(desk.agent.is_up(MBP) && desk.agent.is_up(WIDE));
    desk.switch(false);
    desk.pass(5.0);
    assert!(!desk.agent.is_up(MBP) && !desk.agent.is_up(WIDE), "{}", desk.log());
}

#[test]
fn a_plain_picture_macos_doesnt_take_is_tried_again_later() {
    let desk = Desk::on_with("blue-sheets");
    desk.clears();
    desk.mac.refuses.set(true);
    desk.switch(false);
    desk.pass(100.0);
    assert!(desk.agent.is_up(MBP) && !desk.log().contains("a plain picture again"), "{}", desk.log());
    desk.mac.refuses.set(false);
    desk.pass(605.0);
    assert!(!desk.agent.is_up(MBP) && !desk.agent.is_up(WIDE), "{}", desk.log());
}

#[test]
fn a_cleared_picture_is_put_on_every_desktop_when_it_becomes_plain() {
    let desk = Desk::on_with("blue-sheets");
    desk.set_to("ice-halo");
    desk.clears();
    desk.switch(false);
    desk.pass(5.0);
    assert!(desk.agent.is_up_nowhere() && desk.mac.all_of_both_show("ice-halo"), "{}", desk.log());
    // Films and stills stay as long as macOS could show the extension anywhere, and no longer.
    assert!(!desk.lock().needed().is_empty());
    desk.agent.puts_store(std::fs::read(desk.mac.folder.root.join("live/macos-before.plist")).unwrap());
    assert!(desk.lock().needed().is_empty());
}

// What is shown

#[test]
fn what_is_said_has_no_words_of_the_system() {
    let desk = Desk::new(true);
    desk.start();
    desk.set_to("blue-sheets");
    let live = desk.mac.folder.root.join("live");
    std::fs::create_dir_all(&live).unwrap();
    let allows = |mode| std::fs::set_permissions(&live, std::fs::Permissions::from_mode(mode)).unwrap();
    allows(0o500);
    desk.pass(8.0);
    let LockScreenState::Refused(LockScreenRefusal::Because(why)) = desk.lock().state() else { panic!("{:?}", desk.lock().state()) };
    allows(0o700);
    assert_eq!(why, "The lock screen's picture couldn't be saved.");

    let desk = Desk::on_with("blue-sheets");
    let live = desk.mac.folder.root.join("live");
    std::fs::set_permissions(&live, std::fs::Permissions::from_mode(0o500)).unwrap();
    desk.set_to("ice-halo");
    std::fs::set_permissions(&live, std::fs::Permissions::from_mode(0o700)).unwrap();
    let problem = desk.mac.problem(MBP).unwrap_or_default();
    assert!(problem.ends_with(": The lock screen's picture couldn't be saved."), "{problem}");
}
