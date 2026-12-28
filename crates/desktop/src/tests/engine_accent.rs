use freshcoat_kit::DesktopState;
use freshcoat_render::{AccentSetup, MacAccent};

use super::{fake_mac::*, *};

fn followed(mac: &FakeMac) {
    let fits = [("blue-sheets", MacAccent::Blue), ("ember-pour", MacAccent::Red), ("night-drops", MacAccent::Purple)];
    mac.fits.borrow_mut().extend(fits.map(|(name, accent)| (recipe(name), accent)));
    mac.accent_follows.set(true);
    mac.start();
}

fn stops_following(mac: &FakeMac) {
    mac.accent_follows.set(false);
    mac.happens(DesktopEvent::Changed);
}

fn accents(mac: &FakeMac) -> Vec<Option<i64>> {
    mac.accents.borrow().clone()
}

fn accent(mac: &FakeMac) -> AccentSetup {
    mac.accent.borrow().clone()
}

/// Like a click in System Settings, which writes only the accent.
fn picks(mac: &FakeMac, accent: i64) {
    mac.accent.borrow_mut().accent = Some(accent);
}

fn picks_and_highlight(mac: &FakeMac, accent: MacAccent) {
    let next = mac.accent.borrow().with(accent, None);
    *mac.accent.borrow_mut() = next;
}

#[test]
fn the_accent_follows_only_when_switched_on() {
    let mac = Bench::new();
    followed(&mac);
    // Nothing is set, so there is nothing to follow.
    assert!(accents(&mac).is_empty());
    mac.accent_follows.set(false);
    mac.set_to(picture("blue-sheets"));
    assert!(accents(&mac).is_empty() && mac.measured.borrow().is_empty());
    mac.accent_follows.set(true);
    mac.happens(DesktopEvent::Changed);
    // The highlight that came with Yellow goes, so macOS lets it follow.
    assert!(accents(&mac) == [Some(4)] && accent(&mac).highlight.is_none());
    for event in [DesktopEvent::Space, DesktopEvent::Displays, DesktopEvent::Woke, DesktopEvent::Changed] {
        mac.happens(event);
    }
    assert!(accents(&mac) == [Some(4)] && mac.measured.borrow().len() == 1);
    mac.set_to(picture("ember-pour"));
    assert_eq!(accents(&mac), [Some(4), Some(0)]);
}

#[test]
fn switched_off_your_accent_is_back_also_after_a_crash() {
    let mac = Bench::new();
    let mine = accent(&mac);
    followed(&mac);
    mac.set_to(picture("blue-sheets"));
    mac.set_to(picture("ember-pour"));
    mac.restart();
    assert_eq!(accents(&mac), [Some(4), Some(0)]);
    stops_following(&mac);
    assert_eq!(accent(&mac), mine);
    // Given back once. What you pick from now on is yours.
    picks(&mac, 5);
    mac.restart();
    assert!(accent(&mac).accent == Some(5) && accents(&mac) == [Some(4), Some(0), Some(2)]);
}

#[test]
fn multicolour_comes_back_too() {
    let mac = Bench::new();
    *mac.accent.borrow_mut() = AccentSetup::default();
    followed(&mac);
    mac.set_to(picture("blue-sheets"));
    stops_following(&mac);
    assert!(accent(&mac) == AccentSetup::default() && accents(&mac) == [Some(4), None]);
}

#[test]
fn an_accent_you_pick_stays_until_the_next_picture() {
    let mac = Bench::new();
    followed(&mac);
    mac.set_to(picture("blue-sheets"));
    picks_and_highlight(&mac, MacAccent::Pink);
    for event in [DesktopEvent::Space, DesktopEvent::Woke, DesktopEvent::Changed] {
        mac.happens(event);
    }
    mac.restart();
    assert!(accent(&mac).accent == Some(6) && accents(&mac) == [Some(4)]);
    mac.set_to(picture("ember-pour"));
    assert_eq!(accents(&mac), [Some(4), Some(0)]);
    // Pink was your last own choice.
    stops_following(&mac);
    assert_eq!(accent(&mac), AccentSetup::new(Some(6), None));
}

#[test]
fn picked_and_switched_off_it_stays() {
    let mac = Bench::new();
    followed(&mac);
    mac.set_to(picture("blue-sheets"));
    picks_and_highlight(&mac, MacAccent::Pink);
    stops_following(&mac);
    assert!(accent(&mac).accent == Some(6) && accents(&mac) == [Some(4)]);
}

#[test]
fn a_highlight_of_your_own_stays() {
    for highlight in ["0.1 0.2 0.3 Other", "0.752941 0.964706 0.678431 Green"] {
        let mac = Bench::new();
        followed(&mac);
        mac.set_to(picture("blue-sheets"));
        mac.accent.borrow_mut().highlight = Some(highlight.into());
        mac.set_to(picture("ember-pour"));
        assert_eq!(accent(&mac), AccentSetup::new(Some(0), Some(highlight)));
        stops_following(&mac);
        assert_eq!(accent(&mac), AccentSetup::new(Some(2), Some(highlight)));
    }
}

/// The app's accent can be the one your highlight goes with. It is still yours.
#[test]
fn a_highlight_that_matches_a_picture_stays_too() {
    for own in [Some(2), None] {
        let mac = Bench::new();
        let mine = AccentSetup::new(own, Some("0.698039 0.843137 1.000000 Blue"));
        *mac.accent.borrow_mut() = mine.clone();
        followed(&mac);
        for name in ["blue-sheets", "ember-pour", "blue-sheets", "night-drops"] {
            mac.set_to(picture(name));
            assert_eq!(accent(&mac).highlight, mine.highlight);
        }
        stops_following(&mac);
        assert!(accents(&mac) == [Some(4), Some(0), Some(4), Some(5), own] && accent(&mac) == mine);
    }
}

#[test]
fn a_highlight_you_gave_up_stays_gone() {
    let mac = Bench::new();
    let other = Some("0.1 0.2 0.3 Other".to_owned());
    mac.accent.borrow_mut().highlight = other.clone();
    followed(&mac);
    mac.set_to(picture("blue-sheets"));
    assert_eq!(accent(&mac).highlight, other);
    mac.accent.borrow_mut().highlight = None;
    stops_following(&mac);
    assert_eq!(accent(&mac), AccentSetup::new(Some(2), None));
}

#[test]
fn nothing_of_the_apps_stays_behind_when_you_pick_in_system_settings() {
    let mac = Bench::new();
    *mac.accent.borrow_mut() = AccentSetup::new(Some(2), None);
    followed(&mac);
    mac.set_to(picture("blue-sheets"));
    picks(&mac, 6);
    stops_following(&mac);
    assert_eq!(accent(&mac), AccentSetup::new(Some(6), None));
}

#[test]
fn the_same_picture_counts_again_after_nothing_was_shown() {
    let mac = Bench::new();
    followed(&mac);
    mac.set_to(picture("blue-sheets"));
    mac.save(|state| state.shared = None);
    mac.restart();
    assert_eq!(accents(&mac), [Some(4)]);
    picks(&mac, 6);
    mac.set_to(picture("blue-sheets"));
    assert_eq!(accents(&mac), [Some(4), Some(4)]);
    picks(&mac, 4);
    stops_following(&mac);
    assert_eq!(accent(&mac).accent, Some(6));
}

/// Two copies of the app for a moment, one just quitting.
#[test]
fn two_engines_for_a_moment_keep_your_accent() {
    let mac = Bench::new();
    let mine = accent(&mac);
    followed(&mac);
    mac.set_to(picture("blue-sheets"));
    let other = mac.make_engine();
    mac.folder.save_state(&DesktopState { shared: mac.running(picture("ember-pour")), ..Default::default() }).unwrap();
    other.start();
    mac.on_engine(|engine| engine.look(DesktopEvent::Changed));
    other.settle();
    mac.on_engine(DesktopEngine::settle);
    assert_eq!(accents(&mac), [Some(4), Some(0)]);
    mac.accent_follows.set(false);
    mac.on_engine(|engine| engine.look(DesktopEvent::Changed));
    mac.on_engine(DesktopEngine::settle);
    assert_eq!(accent(&mac), mine);
}

#[test]
fn the_main_display_decides_and_a_try_on_doesnt() {
    let mac = Bench::new();
    followed(&mac);
    mac.save(|state| {
        state.separate = true;
        state.displays = [mac.memory(MBP, picture("blue-sheets")), mac.memory(WIDE, picture("ember-pour"))].into();
    });
    assert_eq!(accents(&mac), [Some(4)]);
    mac.try_on("night-drops");
    assert!(mac.shows(MBP, "night-drops") && accents(&mac) == [Some(4)]);
    mac.end_try_on();
    mac.displays.borrow_mut().iter_mut().for_each(|display| display.is_main = display.id == WIDE);
    mac.happens(DesktopEvent::Displays);
    assert_eq!(accents(&mac), [Some(4), Some(0)]);
}

#[test]
fn your_accent_is_back_with_the_main_displays_own_wallpaper() {
    let mac = Bench::new();
    let mine = accent(&mac);
    followed(&mac);
    mac.save(|state| {
        state.separate = true;
        state.displays = [mac.memory(MBP, picture("blue-sheets")), mac.memory(WIDE, picture("ember-pour"))].into();
    });
    assert_eq!(accents(&mac), [Some(4)]);
    // The other one keeps its picture.
    mac.save(|state| state.displays.get_mut(MBP).expect("the main display").running = None);
    mac.on_engine(DesktopEngine::put_back_own_wallpapers);
    mac.on_engine(DesktopEngine::settle);
    assert!(mac.shows(WIDE, "ember-pour"));
    assert_eq!(accent(&mac), mine);
}

#[test]
fn a_picture_that_cant_be_drawn_changes_no_accent() {
    let mac = Bench::new();
    followed(&mac);
    mac.set_to(picture("blue-sheets"));
    mac.fails_drawing(|_| true);
    mac.set_to(picture("ember-pour"));
    assert_eq!(accents(&mac), [Some(4)]);
    mac.fails_drawing(|_| false);
    mac.happens(DesktopEvent::Changed);
    assert_eq!(accents(&mac), [Some(4), Some(0)]);
}

#[test]
fn a_round_brings_its_accents_measured_ahead() {
    let mac = Bench::new();
    mac.accent_follows.set(true);
    for picture in freshcoat_kit::Samples::pictures() {
        let accent = if picture.id == "starter-golden-pour" { MacAccent::Orange } else { MacAccent::Red };
        mac.fits.borrow_mut().push((picture.recipe.clone(), accent));
    }
    mac.start();
    mac.set_to(collection("glass-works"));
    assert_eq!(accents(&mac), [Some(0)]);
    mac.pass(7200.0 - 60.0);
    assert!(mac.measured.borrow().contains(&recipe("golden-pour")) && accents(&mac) == [Some(0)]);
    mac.pass(60.0);
    assert!(mac.shows(MBP, "golden-pour") && accents(&mac) == [Some(0), Some(1)]);
}
