//! Undo: the pictures and the accent from before come back, whatever became of what was set then.

use freshcoat_render::MacAccent;

use super::{fake_mac::*, *};

struct Look(BTreeMap<String, DesktopImage>, (AccentSetup, Option<AccentMatch>));

fn look(mac: &FakeMac) -> Look {
    mac.on_engine(|engine| Look(engine.shown(), engine.accent()))
}

/// As the model does it: first the state, then what the engine can't know from it.
fn back(mac: &FakeMac, before: &Look, state: Option<freshcoat_kit::Running>) -> Vec<(String, Result<(), DesktopProblem>)> {
    let mut next = mac.folder.read_state();
    next.shared = state;
    mac.folder.save_state(&next).unwrap();
    let done = mac.on_engine(|engine| {
        engine.look(DesktopEvent::Changed);
        engine.match_again(&before.1);
        engine.show_again(&[MBP.to_owned(), WIDE.to_owned()], &before.0)
    });
    mac.on_engine(DesktopEngine::settle);
    done
}

fn both(done: Result<(), DesktopProblem>) -> Vec<(String, Result<(), DesktopProblem>)> {
    vec![(MBP.to_owned(), done.clone()), (WIDE.to_owned(), done)]
}

fn follows(mac: &FakeMac) {
    let fits = [("blue-sheets", MacAccent::Blue), ("ember-pour", MacAccent::Red)];
    mac.fits.borrow_mut().extend(fits.map(|(name, accent)| (recipe(name), accent)));
    mac.accent_follows.set(true);
    mac.start();
}

fn accent(mac: &FakeMac) -> Option<i64> {
    mac.accent.borrow().accent
}

const PINK: i64 = 6;

#[test]
fn the_last_picture_of_what_was_deleted_comes_back_with_its_accent() {
    let mac = Bench::new();
    follows(&mac);
    mac.add_desktops();
    mac.set_to(picture("blue-sheets"));
    // Set and gone from the library: the desktop keeps its picture.
    let gone = mac.running(picture("gone"));
    mac.save(|state| state.shared = gone.clone());
    let (before, blue) = (look(&mac), accent(&mac));
    assert!(mac.all_of_both_show("blue-sheets"));
    mac.set_to(picture("ember-pour"));
    assert!(mac.all_of_both_show("ember-pour") && accent(&mac) != blue);
    assert_eq!(back(&mac, &before, gone), both(Ok(())));
    assert!(mac.all_of_both_show("blue-sheets"));
    assert_eq!(look(&mac).1, before.1);
    // What was there before Freshcoat is still known, and so is your accent.
    assert_eq!(mac.on_engine(DesktopEngine::own_wallpapers).len(), 2);
    mac.on_engine(DesktopEngine::put_back_own_wallpapers);
    assert!(mac.on(MBP) == mine() && accent(&mac) == Some(MacAccent::Yellow.raw_value()));
}

#[test]
fn without_its_drawing_your_own_wallpaper_comes_back() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.save(|state| state.shared = None);
    let before = look(&mac);
    mac.set_to(picture("ember-pour"));
    for image in before.0.values() {
        std::fs::remove_file(&image.file).ok();
    }
    assert_eq!(back(&mac, &before, None), both(Ok(())));
    assert!(mac.on(MBP) == mine() && mac.on(WIDE) == mine());
}

#[test]
fn a_picture_that_was_only_tried_on_isnt_what_was_there() {
    let mac = Bench::new();
    mac.start();
    mac.try_on("ice-halo");
    assert!(look(&mac).0.values().all(|image| *image == mine()));
}

#[test]
fn a_wallpaper_you_picked_since_isnt_taken_away() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.save(|state| state.shared = None);
    let before = look(&mac);
    mac.set_to(picture("ember-pour"));
    let other = DesktopImage { file: "/System/Library/CoreServices/Dock.app".into(), ..mine() };
    mac.puts(MBP, 0, other.clone());
    assert_eq!(back(&mac, &before, None), both(Ok(())));
    assert!(mac.on(MBP) == other && mac.shows(WIDE, "blue-sheets"));
}

#[test]
fn your_own_wallpaper_put_back_can_be_undone() {
    let mac = Bench::new();
    follows(&mac);
    mac.set_to(picture("blue-sheets"));
    let gone = mac.running(picture("gone"));
    mac.save(|state| state.shared = gone.clone());
    let before = look(&mac);
    mac.save(|state| state.shared = None);
    mac.on_engine(DesktopEngine::put_back_own_wallpapers);
    assert!(mac.on(MBP) == mine() && accent(&mac) == Some(MacAccent::Yellow.raw_value()));
    assert_eq!(back(&mac, &before, gone), both(Ok(())));
    assert!(mac.both_show("blue-sheets"));
    assert_eq!(look(&mac).1, before.1);
    assert_eq!(mac.on_engine(DesktopEngine::own_wallpapers).len(), 2, "it can go back again");
}

#[test]
fn an_accent_you_had_picked_over_a_picture_comes_back() {
    let mac = Bench::new();
    follows(&mac);
    mac.set_to(picture("blue-sheets"));
    mac.accent.borrow_mut().accent = Some(PINK);
    let (before, blue) = (look(&mac), mac.running(picture("blue-sheets")));
    mac.set_to(picture("ember-pour"));
    assert_ne!(accent(&mac), Some(PINK));
    back(&mac, &before, blue);
    assert!(mac.both_show("blue-sheets"));
    assert_eq!(look(&mac).1, before.1);
}

#[test]
fn an_accent_you_picked_since_stays() {
    let mac = Bench::new();
    follows(&mac);
    let before = look(&mac);
    mac.set_to(picture("ember-pour"));
    mac.accent.borrow_mut().accent = Some(PINK);
    back(&mac, &before, None);
    assert_eq!((accent(&mac), mac.on(MBP)), (Some(PINK), mine()));
}

#[test]
fn switched_off_meanwhile_the_accent_is_left_alone() {
    let mac = Bench::new();
    follows(&mac);
    mac.set_to(picture("blue-sheets"));
    let (before, blue) = (look(&mac), mac.running(picture("blue-sheets")));
    mac.set_to(picture("ember-pour"));
    mac.accent_follows.set(false);
    mac.happens(DesktopEvent::Changed);
    let count = mac.accents.borrow().len();
    back(&mac, &before, blue);
    assert_eq!((accent(&mac), mac.accents.borrow().len()), (Some(MacAccent::Yellow.raw_value()), count));
}
