use std::collections::HashSet;

use freshcoat_kit::{Mode, Place, SunLight, WallpaperCollection};

use super::{fake_mac::*, *};

/// Glass Works with its toggle on. Ember Pour, Lagoon Blocks and Lined Drops are the dark ones, first, fourth and ninth.
fn dark_glass(mac: &FakeMac, change: impl FnOnce(&mut WallpaperCollection)) {
    let tones = [("ember-pour", 0.31), ("golden-pour", 0.42), ("lagoon-blocks", 0.2), ("lined-drops", 0.19)];
    mac.tones.borrow_mut().extend(tones.map(|(name, tone)| (recipe(name), tone)));
    let mut glass = starter_collection("glass-works");
    glass.dark_only = true;
    change(&mut glass);
    mac.folder.save_collection(&glass).unwrap();
    mac.start();
    mac.set_to(collection("glass-works"));
}

fn turns(mac: &FakeMac, is_dark: bool) {
    mac.is_dark.set(is_dark);
    mac.happens(DesktopEvent::Appearance);
}

fn drawings(mac: &FakeMac) -> HashSet<String> {
    std::fs::read_dir(mac.folder.desktop()).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect()
}

#[test]
fn in_dark_mode_only_dark_pictures_take_turns() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.is_dark.set(true);
    dark_glass(&mac, |_| ());
    for name in ["ember-pour", "lagoon-blocks", "lined-drops", "ember-pour", "lagoon-blocks"] {
        assert!(mac.all_of_both_show(name));
        assert_eq!(mac.slot(MBP), Some(format!("starter-{name}")));
        mac.pass(7200.0);
    }
}

#[test]
fn a_dark_single_from_outside_the_collection_stays() {
    let mac = Bench::new();
    mac.is_dark.set(true);
    mac.tones.borrow_mut().push((recipe("night-drops"), 0.3));
    dark_glass(&mac, |glass| {
        glass.mode = Mode::Single;
        glass.single = Some("starter-night-drops".into());
    });
    assert!(mac.shows(MBP, "night-drops"));
}

#[test]
fn switching_to_dark_is_there_at_once_on_every_desktop() {
    let mac = Bench::new();
    mac.add_desktops();
    dark_glass(&mac, |_| ());
    mac.pass(7200.0);
    assert!(mac.all_show(MBP, "golden-pour"));
    for (is_dark, name) in [(true, "lagoon-blocks"), (false, "golden-pour"), (true, "lagoon-blocks")] {
        // Drawn before, so nothing new has to be drawn in the moment of the switch.
        let there = drawings(&mac);
        assert!([MBP, WIDE].iter().all(|display| there.contains(&drawing(&recipe(name), mac.size(display)))));
        turns(&mac, is_dark);
        assert!(mac.all_of_both_show(name));
        assert_eq!(mac.rings_in(), Some(0.5));
        assert_eq!(drawings(&mac), there);
    }
}

#[test]
fn the_other_picture_is_there_after_every_change_too() {
    let mac = Bench::new();
    mac.is_dark.set(true);
    // One dark picture never changes, but the bright ones it stands for do.
    dark_glass(&mac, |glass| glass.pictures = ["golden-pour", "ember-pour", "sky-arch"].map(|name| format!("starter-{name}")).into());
    assert!(mac.shows(MBP, "ember-pour") && mac.folder.read_status().unwrap().displays[MBP].next.is_none());
    let sets = mac.set_count();
    mac.pass(7200.0 * 2.0);
    assert_eq!(mac.set_count(), sets);
    assert!(mac.trims.borrow().last().unwrap().contains(&drawing(&recipe("sky-arch"), mac.size(MBP))));
    let draws = mac.draw_count();
    turns(&mac, false);
    assert!(mac.shows(MBP, "sky-arch") && mac.draws.borrow()[draws].0 == recipe("sky-arch"));
}

#[test]
fn the_desktop_is_looked_at_again_when_macos_was_late() {
    let mac = Bench::new();
    dark_glass(&mac, |glass| drop(glass.pictures.remove(0)));
    mac.happens(DesktopEvent::Appearance);
    assert!(mac.shows(MBP, "golden-pour"));
    mac.is_dark.set(true);
    mac.pass(1.0);
    assert!(mac.shows(MBP, "lagoon-blocks"));
}

#[test]
fn each_display_follows_its_own_toggle() {
    let mac = Bench::new();
    mac.add_desktops();
    dark_glass(&mac, |glass| drop(glass.pictures.remove(0)));
    mac.save(|state| {
        state.separate = true;
        state.displays.extend([mac.memory(WIDE, picture("ice-halo"))]);
    });
    turns(&mac, true);
    assert!(mac.all_show(MBP, "lagoon-blocks") && mac.all_show(WIDE, "ice-halo"));
}

#[test]
fn a_bright_light_is_the_night_in_dark_mode() {
    let mac = Bench::new();
    let mut paper = starter_collection("paper-weather");
    paper.dark_only = true;
    mac.folder.save_collection(&paper).unwrap();
    mac.tones.borrow_mut().push((recipe("paper-sheets").lit(Some(SunLight::Night)), 0.22));
    mac.start();
    mac.save(|state| state.place = Some(Place::new("Frankfurt", 50.11, 8.68)));
    mac.set_to(collection("paper-weather"));
    assert!(mac.shows_lit(MBP, "paper-sheets", SunLight::Sunset));
    turns(&mac, true);
    assert!(mac.shows_lit(MBP, "paper-sheets", SunLight::Night));
}

#[test]
fn your_word_on_a_picture_wins_over_the_measurement() {
    let mac = Bench::new();
    mac.is_dark.set(true);
    for (name, word) in [("ember-pour", false), ("golden-pour", true)] {
        let mut picture = starter(name);
        picture.counts_as_dark = Some(word);
        mac.folder.save_picture(&picture).unwrap();
    }
    dark_glass(&mac, |_| ());
    assert!(mac.shows(MBP, "golden-pour"));
    mac.pass(7200.0);
    assert!(mac.shows(MBP, "lagoon-blocks"));
}

#[test]
fn without_the_toggle_dark_mode_changes_nothing() {
    let mac = Bench::new();
    mac.is_dark.set(true);
    dark_glass(&mac, |glass| glass.dark_only = false);
    mac.pass(7200.0);
    assert!(mac.shows(MBP, "golden-pour"));
    let drawn = || mac.draws.borrow().iter().map(|(recipe, size)| drawing(recipe, *size)).collect::<HashSet<_>>();
    let (draws, sets) = (drawn(), mac.set_count());
    turns(&mac, false);
    assert!(mac.set_count() == sets && drawn() == draws && mac.measured.borrow().is_empty());
}

#[test]
fn with_nothing_dark_all_are_shown() {
    let mac = Bench::new();
    mac.is_dark.set(true);
    dark_glass(&mac, |glass| glass.pictures = ["golden-pour", "sky-arch"].map(|name| format!("starter-{name}")).into());
    assert!(mac.shows(MBP, "golden-pour"));
    mac.pass(7200.0);
    assert!(mac.shows(MBP, "sky-arch"));
}
