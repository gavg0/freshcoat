//! Your own wallpaper from before Freshcoat.

use super::{fake_mac::*, *};

fn own(mac: &FakeMac) -> Vec<(String, DesktopImage)> {
    mac.on_engine(DesktopEngine::own_wallpapers).into_iter().collect()
}

fn put_back(mac: &FakeMac) -> Vec<(String, Result<(), DesktopProblem>)> {
    let done = mac.on_engine(DesktopEngine::put_back_own_wallpapers);
    mac.on_engine(DesktopEngine::settle);
    done
}

fn other() -> DesktopImage {
    DesktopImage { file: "/System/Library/CoreServices/Dock.app".into(), ..mine() }
}

#[test]
fn your_own_wallpaper_is_remembered_once_for_each_display() {
    let mac = Bench::new();
    mac.puts(WIDE, 0, other());
    mac.start();
    mac.set_to(picture("blue-sheets"));
    let first = [(WIDE.to_owned(), other()), (MBP.to_owned(), mine())];
    assert_eq!(own(&mac), first);
    // Another Space and another picture later: the first one stays, also after a restart.
    mac.goes_to(MBP, 1);
    mac.puts(MBP, 1, other());
    mac.happens(DesktopEvent::Space);
    mac.set_to(picture("ice-halo"));
    mac.restart();
    assert_eq!(own(&mac), first);
}

#[test]
fn a_try_on_alone_is_no_reason_but_keeping_it_is() {
    let mac = Bench::new();
    mac.start();
    mac.try_on("ice-halo");
    assert!(own(&mac).is_empty());
    mac.keep("ice-halo");
    assert_eq!(own(&mac), [(WIDE.to_owned(), mine()), (MBP.to_owned(), mine())]);
}

#[test]
fn your_own_wallpaper_comes_back_on_every_desktop() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    // Still set: nothing happens.
    let refused = |display: &str| (display.to_owned(), Err(DesktopProblem::StillRuns));
    assert_eq!(put_back(&mac), [refused(MBP), refused(WIDE)]);
    assert!(mac.all_of_both_show("blue-sheets"));

    mac.save(|state| state.shared = None);
    assert_eq!(put_back(&mac), [(MBP.to_owned(), Ok(())), (WIDE.to_owned(), Ok(()))]);
    // The Space in front gets it exactly as it was.
    assert!(mac.on(MBP) == mine() && mac.on(WIDE) == mine());
    assert!((0..3).all(|space| mac.space(MBP, space).file == mine().file));
    assert!(own(&mac).is_empty() && put_back(&mac).is_empty());
    // The next time counts anew.
    mac.puts(MBP, 0, other());
    mac.set_to(picture("blue-sheets"));
    assert_eq!(own(&mac)[1], (MBP.to_owned(), other()));
}

#[test]
fn what_cant_come_back_says_why() {
    let mac = Bench::new();
    let gone = mac.folder.root.join("mine.jpg");
    std::fs::write(&gone, b"mine").unwrap();
    mac.puts(MBP, 0, landscape());
    mac.puts(WIDE, 0, DesktopImage { file: gone.clone(), ..mine() });
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.save(|state| state.shared = None);
    std::fs::remove_file(gone).unwrap();
    let sets = mac.set_count();
    let expected = [(MBP.to_owned(), Err(DesktopProblem::MovingLandscape)), (WIDE.to_owned(), Err(DesktopProblem::BeforeIsGone))];
    assert_eq!(put_back(&mac), expected);
    assert_eq!((mac.set_count(), own(&mac).len()), (sets, 2));
}

#[test]
fn a_wallpaper_you_picked_since_stays() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.save(|state| state.shared = None);
    mac.puts(MBP, 0, other());
    assert!(put_back(&mac).iter().all(|(_, done)| done.is_ok()));
    assert!(mac.on(MBP) == other() && mac.on(WIDE) == mine() && own(&mac).is_empty());
}

#[test]
fn a_full_screen_app_keeps_it_for_later() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.save(|state| state.shared = None);
    mac.full_screen.borrow_mut().insert(MBP.into());
    assert_eq!(put_back(&mac), [(MBP.to_owned(), Err(DesktopProblem::FullScreen)), (WIDE.to_owned(), Ok(()))]);
    mac.full_screen.borrow_mut().clear();
    assert_eq!(put_back(&mac), [(MBP.to_owned(), Ok(()))]);
    assert_eq!(mac.on(MBP), mine());
}

#[test]
fn a_wallpaper_chosen_after_stopping_is_the_one_that_comes_back() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.save(|state| state.shared = None);
    mac.puts(MBP, 0, other());
    mac.restart();
    mac.set_to(picture("ice-halo"));
    // The wide one still showed Freshcoat's last picture: what was there before that counts.
    assert_eq!(own(&mac), [(WIDE.to_owned(), mine()), (MBP.to_owned(), other())]);
    mac.save(|state| state.shared = None);
    assert!(put_back(&mac).iter().all(|(_, done)| done.is_ok()));
    assert!(mac.on(MBP) == other() && mac.on(WIDE) == mine());
}

#[test]
fn a_picture_that_never_came_up_hides_no_wallpaper() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.save(|state| state.shared = None);
    mac.puts(MBP, 0, other());
    mac.fails_drawing(|_| true);
    mac.set_to(picture("ice-halo"));
    mac.fails_drawing(|_| false);
    mac.happens(DesktopEvent::Changed);
    assert_eq!(own(&mac)[1], (MBP.to_owned(), other()));
}

#[test]
fn your_own_accent_comes_back_with_the_wallpaper() {
    let mac = Bench::new();
    let yours = mac.accent.borrow().clone();
    mac.accent_follows.set(true);
    mac.fits.borrow_mut().push((recipe("blue-sheets"), freshcoat_render::MacAccent::Blue));
    mac.start();
    mac.set_to(picture("blue-sheets"));
    assert_ne!(*mac.accent.borrow(), yours);
    put_back(&mac);
    assert_ne!(*mac.accent.borrow(), yours);
    mac.save(|state| state.shared = None);
    put_back(&mac);
    assert_eq!(*mac.accent.borrow(), yours);
}

#[test]
fn it_says_before_whether_it_can_come_back() {
    let mac = Bench::new();
    let problems = || mac.on_engine(DesktopEngine::own_wallpaper_problems);
    mac.puts(WIDE, 0, landscape());
    mac.start();
    assert!(problems().is_empty());
    mac.set_to(picture("blue-sheets"));
    assert_eq!(problems(), [(MBP.to_owned(), None), (WIDE.to_owned(), Some(DesktopProblem::MovingLandscape))]);
    mac.save(|state| state.shared = None);
    mac.puts(MBP, 0, other());
    assert_eq!(problems(), [(WIDE.to_owned(), Some(DesktopProblem::MovingLandscape))]);
}
