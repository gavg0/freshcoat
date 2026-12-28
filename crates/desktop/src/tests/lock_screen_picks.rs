//! A wallpaper somebody picked in System Settings stays, whatever goes on around it, until Freshcoat is asked back.

use super::{desk::*, fake::*, *};
use crate::{
    engine::{DesktopEngine, fake_mac::*},
    later::run_until,
    world::DesktopEvent,
};

const ON: LockScreenState = LockScreenState::On { playing: false };
const AERIALS: &str = "com.apple.wallpaper.choice.aerials";

impl Desk {
    /// Somebody picks one of macOS's landscapes on this desktop.
    fn picks(&self, display: &str, space: i32) {
        self.agent.gives(display, &space_id(display, space), AERIALS);
    }

    fn has_pick(&self, display: &str, space: i32) -> bool {
        self.agent.provider(display, &space_id(display, space)) == AERIALS
    }

    fn picks_everywhere(&self) {
        (0..3).for_each(|space| self.picks(MBP, space));
        (0..2).for_each(|space| self.picks(WIDE, space));
        self.pass(5.0);
    }

    fn unplugs(&self) -> DisplayInfo {
        let wide = self.mac.displays.borrow_mut().pop().expect("two displays");
        self.happens(DesktopEvent::Displays);
        wide
    }

    fn plugs_in(&self, display: DisplayInfo) {
        self.mac.displays.borrow_mut().push(display);
        self.happens(DesktopEvent::Displays);
    }

    /// The extension doesn't come back however often it is started, until there are plain pictures.
    fn falls(&self) {
        self.agent.change(|rules| rules.starts = false);
        self.agent.dies();
        self.pass(1200.0);
        assert_eq!(self.lock().state(), LockScreenState::NotStarted, "{}", self.log());
        self.agent.change(|rules| rules.starts = true);
    }
}

#[test]
fn a_pick_on_a_desktop_made_since_then_stays() {
    let desk = Desk::on_with("blue-sheets");
    // macOS gives a new desktop what the display has.
    desk.agent.adds_space(MBP, space_id(MBP, 3));
    desk.agent.gives(MBP, &space_id(MBP, 3), PROVIDER);
    desk.pass(1.0);
    desk.happens(DesktopEvent::Space);
    desk.pass(30.0);
    desk.picks(MBP, 3);
    desk.pass(1.0);
    desk.happens(DesktopEvent::Space);
    desk.pass(700.0);
    assert!(desk.has_pick(MBP, 3) && desk.picture_on(MBP).is_declined, "{}", desk.log());
    assert_eq!(desk.ends(), 1);
}

#[test]
fn a_pick_after_freshcoat_quit_in_the_middle_of_choosing_stays() {
    let desk = Desk::new(true);
    let file = desk.mac.folder.root.join("live/choice.json");
    let kept = Arc::new(std::sync::Mutex::new(None));
    let (keep, from) = (kept.clone(), file.clone());
    *lock(&desk.agent.while_writing) = Some(Box::new(move |_| *lock(&keep) = std::fs::read(from).ok()));
    desk.start();
    desk.set_to("blue-sheets");
    desk.pass(8.0);
    desk.mac.on_engine(DesktopEngine::stop);
    // What was written down when macOS's settings were. Freshcoat got no further.
    match lock(&kept).take() {
        Some(kept) => std::fs::write(&file, kept).unwrap(),
        None => std::fs::remove_file(&file).unwrap(),
    }
    desk.picks(MBP, 1);
    desk.pass(1.0);
    desk.made_with(true);
    desk.start();
    desk.pass(700.0);
    assert!(desk.has_pick(MBP, 1), "{}", desk.log());
    assert!(desk.agent.is_up_everywhere(WIDE));
}

#[test]
fn a_pick_after_the_notes_were_lost_stays() {
    let desk = Desk::on_with("blue-sheets");
    desk.mac.on_engine(DesktopEngine::stop);
    std::fs::remove_file(desk.mac.folder.root.join("live/choice.json")).unwrap();
    desk.made_with(true);
    desk.start();
    desk.pass(30.0);
    desk.picks(MBP, 2);
    desk.pass(1.0);
    desk.happens(DesktopEvent::Space);
    desk.pass(700.0);
    assert!(desk.has_pick(MBP, 2), "{}", desk.log());
}

#[test]
fn a_pick_stays_where_freshcoat_itself_was_picked_in_system_settings() {
    let desk = Desk::on_with("blue-sheets");
    desk.mac.save(|state| state.shared = None);
    desk.mac.on_engine(DesktopEngine::put_back_own_wallpapers);
    desk.settle();
    desk.pass(10.0);
    for (display, count) in [(MBP, 3), (WIDE, 2)] {
        (0..count).for_each(|space| desk.agent.gives(display, &space_id(display, space), PROVIDER));
    }
    desk.pass(5.0);
    desk.set_to("ice-halo");
    desk.pass(5.0);
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON), "{}", desk.log());
    desk.picks(MBP, 1);
    desk.pass(1.0);
    desk.happens(DesktopEvent::Space);
    desk.pass(100.0);
    assert!(desk.has_pick(MBP, 1) && desk.ends() == 1, "{}", desk.log());
}

#[test]
fn a_pick_on_a_display_that_was_away_while_the_extension_failed_stays() {
    let desk = Desk::on_with("blue-sheets");
    let wide = desk.unplugs();
    desk.falls();
    desk.plugs_in(wide);
    desk.pass(5.0);
    desk.picks(WIDE, 1);
    desk.pass(1.0);
    desk.agent.naps(30_000.0);
    desk.settle();
    desk.pass(60.0);
    assert!(desk.has_pick(WIDE, 1) && desk.agent.is_up_everywhere(MBP), "{}", desk.log());
    assert!(desk.picture_on(WIDE).is_declined);
}

#[test]
fn a_pick_while_macos_registers_the_extension_stays() {
    let desk = Desk::new(true);
    desk.start();
    desk.set_to("blue-sheets");
    *lock(&desk.agent.while_registering) = Some(Box::new(|agent| {
        agent.passes(10.0);
        agent.gives(WIDE, &space_id(WIDE, 0), AERIALS);
        agent.passes(1.0);
    }));
    desk.pass(60.0);
    assert!(desk.has_pick(WIDE, 0), "{}", desk.log());
    assert!(desk.agent.is_up_everywhere(MBP));
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON));
}

#[test]
fn a_pick_in_the_moment_macos_settings_are_written_stays() {
    let desk = Desk::new(true);
    desk.start();
    desk.set_to("blue-sheets");
    *lock(&desk.agent.while_writing) = Some(Box::new(|agent| {
        agent.passes(3.0);
        agent.gives(WIDE, &space_id(WIDE, 0), AERIALS);
        agent.passes(1.0);
    }));
    desk.pass(60.0);
    assert!(desk.has_pick(WIDE, 0), "{}", desk.log());
    assert_eq!((desk.agent.rules().store_writes, desk.ends()), (1, 1));
}

#[test]
fn a_pick_stays_when_macos_doesnt_say_which_desktop_is_in_front() {
    let desk = Desk::on_with("blue-sheets");
    desk.agent.adds_space(MBP, space_id(MBP, 3));
    desk.agent.gives(MBP, &space_id(MBP, 3), IMAGE);
    desk.mac.puts(MBP, 3, mine());
    desk.pass(1.0);
    desk.agent.has_no_front(MBP);
    desk.agent.gives_all(MBP, IMAGE);
    desk.pass(1.0);
    desk.mac.goes_to(MBP, 3);
    desk.happens(DesktopEvent::Space);
    desk.picks(MBP, 1);
    desk.pass(100.0);
    assert!(desk.has_pick(MBP, 1), "{}", desk.log());
    assert_eq!(desk.ends(), 1);
}

#[test]
fn a_pick_while_the_next_try_is_minutes_away_stays() {
    let desk = Desk::on_with("blue-sheets");
    let before = std::fs::read(desk.mac.folder.root.join("live/macos-before.plist")).unwrap();
    // macOS forgets the choice, again and again. Meanwhile the engine sets plain pictures.
    for _ in 0..3 {
        desk.agent.puts_store(before.clone());
        desk.happens(DesktopEvent::Woke);
        desk.pass(130.0);
    }
    desk.agent.puts_store(before);
    desk.happens(DesktopEvent::Woke);
    desk.set_to("ice-halo");
    desk.pass(20.0);
    assert_eq!(desk.ends(), 4);
    desk.picks(MBP, 1);
    desk.pass(700.0);
    assert!(desk.has_pick(MBP, 1) && desk.picture_on(MBP).is_declined, "{}", desk.log());
    assert!(desk.agent.is_up_everywhere(WIDE));
}

#[test]
fn a_pick_behind_a_full_screen_app_isnt_taken_for_a_loss() {
    let desk = Desk::on_with("blue-sheets");
    desk.pass(5.0);
    (0..2).for_each(|space| desk.picks(WIDE, space));
    desk.agent.passes(1.0);
    desk.mac.full_screen.borrow_mut().insert(WIDE.into());
    // Sets every desktop but tells nobody what was there.
    desk.set_to("ice-halo");
    desk.pass(100.0);
    assert!(desk.picture_on(WIDE).is_declined && !desk.agent.is_up(WIDE), "{}", desk.log());
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON));
}

// Asked back

#[test]
fn used_again_on_one_display_the_other_keeps_its_wallpaper() {
    let desk = Desk::on_with("blue-sheets");
    desk.pass(5.0);
    desk.picks_everywhere();
    desk.happens(DesktopEvent::Woke);
    let declined = || [MBP, WIDE].map(|display| desk.picture_on(display).is_declined);
    assert_eq!((declined(), desk.lock().state()), ([true, true], LockScreenState::Refused(LockScreenRefusal::Picked(None))));

    desk.lock().use_again(Some(WIDE));
    desk.pass(10.0);
    assert_eq!((declined(), desk.lock().state(), desk.ends()), ([true, false], ON, 2), "{}", desk.log());
    assert!(desk.agent.is_up_everywhere(WIDE) && (0..3).all(|space| desk.has_pick(MBP, space)));
    // There is nothing more to ask back.
    desk.lock().use_again(Some(WIDE));
    desk.pass(60.0);
    assert_eq!((desk.ends(), desk.agent.rules().store_writes), (2, 2));

    desk.lock().use_again(None);
    desk.pass(10.0);
    assert_eq!((declined(), desk.lock().state(), desk.ends()), ([false, false], ON, 3), "{}", desk.log());
    assert!(desk.agent.is_up_everywhere(MBP) && desk.agent.is_up_everywhere(WIDE));
}

#[test]
fn trying_again_leaves_a_picked_wallpaper_alone() {
    let desk = Desk::on_with("blue-sheets");
    desk.pass(5.0);
    (0..2).for_each(|space| desk.picks(WIDE, space));
    desk.pass(5.0);
    desk.happens(DesktopEvent::Woke);
    desk.falls();
    desk.try_again();
    desk.pass(20.0);
    assert_eq!(desk.lock().state(), ON, "{}", desk.log());
    assert!(desk.agent.is_up_everywhere(MBP) && desk.has_pick(WIDE, 1) && desk.picture_on(WIDE).is_declined);
}

#[test]
fn trying_again_leaves_a_wallpaper_alone_that_was_picked_after_freshcoat_gave_up() {
    let desk = Desk::on_with("blue-sheets");
    desk.falls();
    (0..2).for_each(|space| desk.picks(WIDE, space));
    // macOS wrote it down, and nothing has made Freshcoat look since.
    desk.agent.passes(5.0);
    assert!(!desk.picture_on(WIDE).is_declined);
    desk.try_again();
    desk.pass(20.0);
    assert_eq!(desk.lock().state(), ON, "{}", desk.log());
    assert!(desk.agent.is_up_everywhere(MBP) && desk.has_pick(WIDE, 1) && desk.picture_on(WIDE).is_declined, "{}", desk.log());
}

#[test]
fn used_again_a_display_that_is_away_keeps_its_wallpaper() {
    let desk = Desk::on_with("blue-sheets");
    desk.pass(5.0);
    desk.picks_everywhere();
    desk.happens(DesktopEvent::Woke);
    let wide = desk.unplugs();
    desk.lock().use_again(None);
    desk.pass(10.0);
    assert!(desk.agent.is_up_everywhere(MBP), "{}", desk.log());
    desk.plugs_in(wide);
    desk.pass(60.0);
    assert!(desk.has_pick(WIDE, 1) && desk.picture_on(WIDE).is_declined, "{}", desk.log());
}

#[test]
fn asked_twice_the_agent_is_ended_once() {
    let desk = Desk::on_with("blue-sheets");
    desk.falls();
    let (lock, ends, extension_ends) = (desk.lock(), desk.ends(), desk.agent.rules().extension_ends);
    lock.try_again();
    run_until(|| lock.0.choosing.borrow().is_some());
    lock.try_again();
    desk.pass(30.0);
    assert_eq!((desk.ends(), lock.state()), (ends + 1, ON), "{}", desk.log());
    // Switched off there is nothing to try, now or later.
    desk.switch(false);
    desk.try_again();
    desk.pass(10.0);
    assert_eq!((desk.ends(), lock.state()), (ends + 1, LockScreenState::Off));
    desk.switch(true);
    desk.pass(10.0);
    assert_eq!((desk.ends(), desk.agent.rules().extension_ends), (ends + 2, extension_ends + 1));
}
