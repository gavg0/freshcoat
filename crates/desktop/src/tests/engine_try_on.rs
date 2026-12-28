use super::{fake_mac::*, *};

#[test]
fn a_try_on_wins_and_the_old_one_comes_back() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.try_on("ice-halo");
    assert!(mac.both_show("ice-halo"));
    mac.try_on("golden-pour");
    assert!(mac.shows(MBP, "golden-pour"));
    mac.end_try_on();
    assert!(mac.both_show("blue-sheets"));
}

#[test]
fn a_try_on_ends_by_itself_when_the_window_is_gone() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.try_on("ice-halo");
    mac.pass(179.0);
    assert!(mac.shows(MBP, "ice-halo"));
    mac.pass(2.0);
    assert!(mac.shows(MBP, "blue-sheets"));
}

#[test]
fn with_nothing_set_your_own_wallpaper_comes_back_even_after_a_crash() {
    let mac = Bench::new();
    mac.start();
    mac.try_on("ice-halo");
    mac.try_on("golden-pour");
    assert!(mac.shows(MBP, "golden-pour"));
    mac.moves_clock(600.0);
    mac.restart();
    assert!(mac.on(MBP) == mine() && mac.on(WIDE) == mine());
    let count = mac.set_count();
    mac.happens(DesktopEvent::Space);
    assert_eq!(mac.set_count(), count);
}

#[test]
fn the_drawing_under_a_try_on_is_needed_even_after_a_crash() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    let under = drawing(&recipe("blue-sheets"), mac.size(MBP));
    mac.save(|state| state.shared = None);
    mac.try_on("ice-halo");
    mac.restart();
    assert!(mac.shows(MBP, "ice-halo"));
    assert!(mac.on_engine(DesktopEngine::needed_drawings).contains(&under));
    mac.end_try_on();
    assert!(mac.shows(MBP, "blue-sheets"));
}

#[test]
fn a_moving_landscape_is_never_replaced_by_a_try_on() {
    let mac = Bench::new();
    [MBP, WIDE].iter().for_each(|display| mac.puts(display, 0, landscape()));
    mac.start();
    mac.try_on("ice-halo");
    assert!(mac.on(MBP) == landscape() && mac.set_count() == 0);
    assert!(mac.problem(MBP).is_some());
}

#[test]
fn with_nothing_set_other_spaces_are_not_touched() {
    let mac = Bench::new();
    mac.start();
    mac.try_on("ice-halo");
    mac.goes_to(MBP, 1);
    mac.happens(DesktopEvent::Space);
    assert_eq!(mac.on(MBP), mine());
    mac.end_try_on();
    assert_eq!(mac.on(MBP), mine());
    mac.goes_to(MBP, 0);
    assert!(mac.shows(MBP, "ice-halo"));
    mac.happens(DesktopEvent::Space);
    assert_eq!(mac.on(MBP), mine());
}

#[test]
fn a_try_on_without_an_end_doesnt_count() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.try_on_for("ice-halo", 90_000.0);
    assert!(mac.shows(MBP, "blue-sheets"));
    mac.try_on("ice-halo");
    // The clock was set back.
    mac.moves_clock(-86_400.0);
    mac.happens(DesktopEvent::Clock);
    assert!(mac.shows(MBP, "blue-sheets"));
}

#[test]
fn a_try_on_that_ends_while_it_is_drawn_is_never_shown() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    let count = mac.set_count();
    *mac.while_drawing.borrow_mut() = Some(Box::new(|mac| mac.moves_clock(200.0)));
    mac.try_on("ice-halo");
    assert!(mac.shows(MBP, "blue-sheets") && mac.set_count() == count);
}

#[test]
fn a_try_on_never_stays_because_the_real_picture_cant_be_drawn() {
    let mac = Bench::new();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.try_on("ice-halo");
    mac.fails_drawing(|_| true);
    mac.end_try_on();
    assert!(mac.shows(MBP, "blue-sheets"));
    assert_eq!(mac.problem(MBP).as_deref(), Some("The photo isn't on this Mac."));
}

#[test]
fn quitting_puts_the_old_one_back_at_once() {
    let mac = Bench::new();
    mac.start();
    mac.try_on("ice-halo");
    mac.on_engine(DesktopEngine::put_back_now);
    assert!(mac.on(MBP) == mine() && mac.on(WIDE) == mine());
}

#[test]
fn quitting_puts_it_back_on_the_desktops_you_left_too() {
    let mac = Bench::new();
    mac.add_desktops();
    mac.start();
    mac.set_to(picture("blue-sheets"));
    mac.try_on("ice-halo");
    mac.goes_to(MBP, 1);
    mac.happens(DesktopEvent::Space);
    mac.on_engine(DesktopEngine::put_back_now);
    assert!(mac.all_of_both_show("blue-sheets"));
}

#[test]
fn quitting_never_spreads_your_own_wallpaper() {
    let mac = Bench::new();
    mac.add_desktops();
    let other = DesktopImage { file: "/System/Library/CoreServices/Dock.app".into(), ..mine() };
    mac.puts(MBP, 1, other.clone());
    mac.start();
    mac.try_on("ice-halo");
    mac.on_engine(DesktopEngine::put_back_now);
    assert!(mac.on(MBP) == mine() && mac.space(MBP, 1) == other);
    // Set, but it can't be drawn: the desktops still have your own.
    let blue = recipe("blue-sheets");
    mac.fails_drawing(move |recipe| *recipe == blue);
    mac.keep("blue-sheets");
    mac.try_on("ice-halo");
    assert!(mac.shows(MBP, "ice-halo"));
    mac.on_engine(DesktopEngine::put_back_now);
    assert!(mac.on(MBP) == mine() && mac.space(MBP, 1) == other && mac.spread_count() == 0);
}

#[test]
fn a_kept_try_on_is_not_put_back_later() {
    let mac = Bench::new();
    mac.start();
    mac.try_on("ice-halo");
    mac.keep("ice-halo");
    // Its picture is deleted: what is on stays on.
    let mut gone = starter("ice-halo");
    gone.deleted_at = Some(mac.now.get());
    mac.folder.save_picture(&gone).unwrap();
    mac.happens(DesktopEvent::Changed);
    assert!(mac.shows(MBP, "ice-halo"));
}

// Asking before anything is hidden

fn problem(mac: &FakeMac, display: &str) -> Option<TryOnProblem> {
    mac.on_engine(|engine| engine.try_on_problem(display))
}

#[test]
fn a_moving_landscape_is_said_before_a_try_on() {
    let mac = Bench::new();
    mac.puts(MBP, 0, landscape());
    mac.start();
    assert_eq!(problem(&mac, MBP), Some(TryOnProblem::MovingLandscape));
    assert_eq!(problem(&mac, WIDE), None);
    assert!(TryOnProblem::MovingLandscape.can_set() && !TryOnProblem::FullScreen.can_set());
    // With a picture set, that one comes back.
    mac.set_to(picture("blue-sheets"));
    assert_eq!(problem(&mac, MBP), None);
}

#[test]
fn whatever_else_stops_a_try_on_is_said_too() {
    let mac = Bench::new();
    let gone = DesktopImage { file: mac.folder.root.join("gone.jpg"), ..mine() };
    mac.puts(MBP, 0, gone);
    mac.start();
    assert_eq!(problem(&mac, MBP), Some(TryOnProblem::FileIsGone));
    mac.says.set(false);
    assert_eq!(problem(&mac, MBP), Some(TryOnProblem::Unnamed));
    mac.full_screen.borrow_mut().insert(MBP.into());
    assert_eq!(problem(&mac, MBP), Some(TryOnProblem::FullScreen));
    assert_eq!(problem(&mac, "unplugged"), None);
}

/// Whatever the question says has to be what the engine then does.
#[test]
fn the_answer_matches_what_a_try_on_does() {
    let mac = Bench::new();
    mac.puts(WIDE, 0, landscape());
    mac.start();
    let (mbp, wide) = (problem(&mac, MBP), problem(&mac, WIDE));
    mac.try_on("ice-halo");
    assert_eq!((mbp.is_none(), wide.is_none()), (mac.shows(MBP, "ice-halo"), mac.shows(WIDE, "ice-halo")));
    // While one is up, the next one can still be put back.
    assert_eq!((problem(&mac, MBP), problem(&mac, WIDE)), (mbp, wide));
}
