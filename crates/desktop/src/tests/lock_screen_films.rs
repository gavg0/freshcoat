//! Loops for the scene: when they are asked for, in what order, and what happens when one is missing, broken or can't be made.

use std::os::unix::fs::PermissionsExt;

use freshcoat_kit::PhotoBase;
use freshcoat_motion::FilmError;

use super::{desk::*, fake::space_id, *};
use crate::{Rest, engine::fake_mac::*, world::DesktopEvent};

const ON: LockScreenState = LockScreenState::On { playing: false };

impl Desk {
    fn film_of(&self, display: &str) -> Option<PathBuf> {
        self.scene().displays.get(display).and_then(|entry| entry.film.clone())
    }

    fn is_filming(&self, name: &str, display: &str) {
        let film = self.film(name, display);
        self.wait_for("the film is asked for", || self.films.asked().last() == Some(&film));
    }

    /// The film of this picture is made.
    fn films(&self, name: &str, display: &str) {
        self.is_filming(name, display);
        self.films.end(&self.film(name, display), Ok(()));
        let file = self.films.file(&self.film(name, display));
        self.wait_for("the loop is in the scene", || self.film_of(display).as_ref() == Some(&file));
    }

    fn with_films(name: &str) -> Self {
        let desk = Self::on_with(name);
        desk.films(name, MBP);
        desk.films(name, WIDE);
        desk
    }
}

#[test]
fn the_loops_of_what_is_up_are_made_one_after_the_other() {
    let desk = Desk::on_with("blue-sheets");
    desk.is_filming("blue-sheets", MBP);
    desk.wait_for("progress", || desk.picture_on(MBP).movement == LoopState::Making(0.25));
    assert_eq!(desk.picture_on(WIDE).movement, LoopState::Waiting);
    assert_eq!(desk.films.asked().len(), 1);
    let (sets, revision) = (desk.mac.set_count(), desk.scene().revision);

    desk.films("blue-sheets", MBP);
    assert_eq!(desk.picture_on(MBP).movement, LoopState::Ready(desk.films.file(&desk.film("blue-sheets", MBP))));
    assert_eq!(desk.scene().other, desk.scene().displays.get(MBP).cloned());
    desk.films("blue-sheets", WIDE);
    assert_eq!((desk.scene().revision, desk.mac.set_count()), (revision + 2, sets));
    desk.pass(100.0);
    assert_eq!((desk.films.asked().len(), desk.ends(), desk.lock().state()), (2, 1, ON));

    let kept = desk.films.trims.lock().unwrap().last().cloned().expect("trimmed");
    for display in [MBP, WIDE] {
        let entry = desk.scene().displays[display].clone();
        assert!(kept.contains(&format!("{}.mov", desk.film("blue-sheets", display))));
        assert!(desk.lock().needed().contains(&entry.name()));
    }
    let log = desk.log();
    assert!(log.contains("asked for, 3456 x 2234") && log.contains("made in"), "{log}");
}

#[test]
fn a_picture_that_is_changed_at_once_or_stands_still_starts_no_film() {
    let desk = Desk::on_with("ice-halo");
    desk.pass(20.0);
    assert_eq!(desk.picture_on(MBP).movement, LoopState::Still);
    desk.set_to("golden-pour");
    desk.pass(3.0);
    desk.set_to("blue-sheets");
    desk.pass(3.0);
    assert_eq!((desk.films.asked().len(), desk.picture_on(MBP).movement), (0, LoopState::Waiting));
    desk.pass(3.0);
    desk.is_filming("blue-sheets", MBP);
}

#[test]
fn a_film_nobody_wants_any_more_is_stopped() {
    let desk = Desk::on_with("blue-sheets");
    desk.is_filming("blue-sheets", MBP);
    desk.set_to("golden-pour");
    desk.wait_for("it stops", || *desk.films.cancelled.lock().unwrap() == [desk.film("blue-sheets", MBP)]);
    desk.pass(6.0);
    desk.films("golden-pour", MBP);
    // Switched off nothing is filmed, and what was made stays for later.
    desk.is_filming("golden-pour", WIDE);
    desk.switch(false);
    desk.wait_for("that one, too", || desk.films.cancelled.lock().unwrap().len() == 2);
    desk.pass(20.0);
    assert_eq!(desk.films.asked().len(), 3);
    assert!(desk.films.file(&desk.film("golden-pour", MBP)).exists());
}

#[test]
fn a_picture_that_couldnt_be_set_stops_no_film() {
    let desk = Desk::on_with("blue-sheets");
    desk.is_filming("blue-sheets", MBP);
    let live = desk.mac.folder.root.join("live");
    let opens = |mode| std::fs::set_permissions(&live, std::fs::Permissions::from_mode(mode)).unwrap();
    opens(0o500);
    desk.set_to("golden-pour");
    assert!(desk.mac.problem(MBP).is_some());
    desk.pass(12.0);
    assert_eq!(desk.lock().0.wanted.borrow().len(), 2);
    assert!(desk.films.cancelled.lock().unwrap().is_empty(), "{}", desk.log());
    opens(0o700);
    desk.pass(31.0);
    assert!(desk.shows(MBP, "golden-pour") && desk.mac.problem(MBP).is_none());
    // Cleared, nobody wants it any more.
    desk.mac.save(|state| state.shared = None);
    desk.settle();
    assert!(desk.lock().0.wanted.borrow().is_empty());
}

#[test]
fn a_loop_that_is_there_already_comes_with_its_picture() {
    let desk = Desk::on_with("ice-halo");
    for display in [MBP, WIDE] {
        std::fs::write(desk.films.file(&desk.film("golden-pour", display)), b"a film").unwrap();
    }
    let revision = desk.scene().revision;
    desk.set_to("golden-pour");
    assert!(desk.film_of(MBP).is_some() && desk.film_of(WIDE).is_some());
    assert_eq!(desk.scene().revision, revision + 2);
    desk.pass(30.0);
    assert_eq!(desk.films.asked().len(), 0);
}

#[test]
fn what_comes_next_is_filmed_after_what_is_up() {
    let mut metal = starter_collection("liquid-metal");
    metal.interval.minutes = 60;
    let desk = Desk::new(true);
    desk.mac.folder.save_collection(&metal).unwrap();
    desk.start();
    desk.mac.set_to(collection("liquid-metal"));
    desk.pass(8.0);
    let name = |display: &str| desk.films.name(&desk.picture_on(display).recipe.expect("a recipe"), desk.mac.size(display));
    for display in [MBP, WIDE] {
        let film = name(display);
        desk.wait_for("asked for", || desk.films.asked().last() == Some(&film));
        desk.films.end(&film, Ok(()));
        desk.wait_for("made", || desk.film_of(display).is_some());
    }
    assert_eq!(desk.films.asked().len(), 2);
    let next = desk.mac.rings_in().expect("an alarm");
    let trims = || desk.films.trims.lock().unwrap().clone();
    // One for every round and one for every film, each on a thread of its own.
    desk.wait_for("all trimmed", || trims().len() == desk.mac.trims.borrow().len() + 2);
    let before = trims().len();
    desk.agent.passes(next);
    desk.mac.pass(next);
    desk.settle();
    desk.wait_for("trimmed", || trims().len() > before);
    let kept = trims()[before].clone();
    desk.pass(6.0);
    desk.wait_for("the next one", || desk.films.asked().len() == 3);
    let coming = desk.films.asked()[2].clone();
    assert!(![name(MBP), name(WIDE)].contains(&coming));
    assert!(desk.lock().needed().contains(&format!("{coming}.mov")));
    assert!(kept.contains(&format!("{coming}.mov")), "not even in the round that drew it");
    desk.films.end(&coming, Ok(()));
    desk.wait_for("made", || desk.films.asked().len() == 4);
}

/// Liquid Metal on both displays, with the loops of what is up.
fn with_metal(setup: FilmSetup) -> Desk {
    let desk = Desk::new(true);
    desk.start();
    desk.lock().set_films(setup);
    desk.mac.set_to(collection("liquid-metal"));
    desk.pass(8.0);
    desk
}

/// Makes films until `count` were asked for.
fn makes(desk: &Desk, count: usize) {
    for made in desk.lock().ahead().ready..count {
        // One that only now has room is new on the list.
        desk.pass(6.0);
        desk.wait_for("asked for", || desk.films.asked().len() == made + 1);
        let film = desk.films.asked()[made].clone();
        desk.films.end(&film, Ok(()));
        desk.wait_for("made", || desk.films.file(&film).exists() && desk.lock().ahead().ready == made + 1);
    }
}

#[test]
fn a_whole_collection_gets_its_loops_once() {
    let desk = with_metal(FilmSetup { whole_collections: true, ..FilmSetup::default() });
    let recipes: Vec<Recipe> =
        starter_collection("liquid-metal").pictures.iter().map(|id| recipe(id.trim_start_matches("starter-"))).collect();
    let all: HashSet<String> =
        recipes.iter().flat_map(|recipe| [MBP, WIDE].map(|display| desk.films.name(recipe, desk.mac.size(display)))).collect();
    assert_eq!(desk.lock().ahead(), Ahead { ready: 0, all: all.len(), limit: None });
    let up = [MBP, WIDE].map(|display| desk.films.name(&desk.picture_on(display).recipe.unwrap(), desk.mac.size(display)));
    makes(&desk, all.len());
    let asked = desk.films.asked();
    assert_eq!((&asked[..2], asked.iter().cloned().collect::<HashSet<_>>()), (&up[..], all.clone()));
    assert_eq!(desk.lock().ahead(), Ahead { ready: all.len(), all: all.len(), limit: None });
    assert!(all.iter().all(|name| desk.lock().needed().contains(&format!("{name}.mov"))));
    // The next pictures find theirs.
    let next = desk.mac.rings_in().expect("an alarm");
    desk.agent.passes(next);
    desk.mac.pass(next + 600.0);
    desk.settle();
    desk.pass(100.0);
    assert_eq!(desk.films.asked().len(), all.len());
    // Another choice: they aren't needed any more, and nobody counts them.
    desk.lock().set_films(FilmSetup::default());
    desk.settle();
    assert_eq!(desk.lock().ahead(), Ahead::default());
    assert!(!all.iter().all(|name| desk.lock().needed().contains(&format!("{name}.mov"))));
}

#[test]
fn a_collection_stops_where_the_room_ends_and_makes_nothing_twice() {
    let desk = with_metal(FilmSetup { whole_collections: true, room: 130, ..FilmSetup::default() });
    let all = desk.lock().ahead().all;
    // Each has six bytes, and before it is made it counts as a hundred.
    makes(&desk, 6);
    desk.pass(100.0);
    assert_eq!(desk.lock().ahead(), Ahead { ready: 6, all, limit: Some(Limit::Room) });
    assert_eq!(desk.films.asked().len(), 6);
    let needed = desk.lock().needed();
    assert!(desk.films.asked().iter().all(|name| needed.contains(&format!("{name}.mov"))));
    // With more room it goes on.
    desk.lock().set_films(FilmSetup { whole_collections: true, room: 136, ..FilmSetup::default() });
    desk.settle();
    desk.pass(6.0);
    makes(&desk, 7);
    assert_eq!(desk.lock().ahead(), Ahead { ready: 7, all, limit: Some(Limit::Room) });
}

#[test]
fn a_collection_says_when_the_disk_is_full_and_goes_on_without_what_cant_be_filmed() {
    let desk = with_metal(FilmSetup { whole_collections: true, ..FilmSetup::default() });
    let all = desk.lock().ahead().all;
    makes(&desk, 2);
    for ended in 2..all {
        desk.pass(6.0);
        desk.wait_for("asked for", || desk.films.asked().len() == ended + 1);
        desk.films.end(&desk.films.asked()[ended], Err(FilmError::DiskFull));
        desk.settle();
    }
    desk.pass(6.0);
    desk.wait_for("it is said", || desk.lock().ahead() == Ahead { ready: 2, all, limit: Some(Limit::Disk) });
    // One that can't be filmed at all isn't waited for.
    let mut fails = None;
    while desk.lock().ahead().all == all {
        let asked = desk.films.asked().len();
        desk.pass(601.0);
        desk.wait_for("again", || desk.films.asked().len() == asked + 1);
        let film = desk.films.asked()[asked].clone();
        let is_it = *fails.get_or_insert(film.clone()) == film;
        desk.films.end(&film, Err(if is_it { FilmError::Failed("No.".into()) } else { FilmError::DiskFull }));
        desk.settle();
        desk.pass(6.0);
    }
    assert_eq!((desk.lock().ahead().ready, desk.lock().ahead().all), (2, all - 1));
}

#[test]
fn on_battery_films_wait_if_you_want_that() {
    let desk = Desk::on_with("ice-halo");
    desk.agent.unplugs(true);
    desk.lock().set_films(FilmSetup { only_plugged_in: true, ..FilmSetup::default() });
    desk.set_to("blue-sheets");
    desk.pass(100.0);
    assert_eq!((desk.films.asked().len(), desk.picture_on(MBP).movement), (0, LoopState::Waiting));
    assert_eq!(desk.lock().rest(), Some(Rest::Battery));
    desk.agent.unplugs(false);
    desk.pass(61.0);
    desk.is_filming("blue-sheets", MBP);
    assert_eq!(desk.lock().rest(), None);
    // Pulled out in the middle of one, and then it doesn't matter any more.
    desk.agent.unplugs(true);
    desk.pass(11.0);
    desk.wait_for("it stops", || desk.films.cancelled.lock().unwrap().len() == 1);
    desk.lock().set_films(FilmSetup::default());
    desk.pass(1.0);
    desk.wait_for("again", || desk.films.asked().len() == 2);
}

#[test]
fn saving_power_and_a_hot_mac_wait() {
    let desk = Desk::on_with("ice-halo");
    desk.agent.rests(Some(Rest::LowPower));
    desk.set_to("blue-sheets");
    desk.pass(100.0);
    assert_eq!((desk.films.asked().len(), desk.picture_on(MBP).movement), (0, LoopState::Waiting));
    assert_eq!(desk.log().matches("no loops for now: LowPower").count(), 1);
    desk.agent.rests(None);
    desk.pass(61.0);
    desk.is_filming("blue-sheets", MBP);

    desk.agent.rests(Some(Rest::Hot));
    desk.pass(11.0);
    desk.wait_for("it stops", || desk.films.cancelled.lock().unwrap().len() == 1);
    desk.agent.rests(None);
    desk.pass(200.0);
    assert_eq!(desk.films.asked().len(), 1, "it cools down first");
    desk.pass(200.0);
    desk.wait_for("again", || desk.films.asked().len() == 2);
}

#[test]
fn a_film_that_fails_is_said_and_tried_three_times() {
    let desk = Desk::on_with("blue-sheets");
    let film = desk.film("blue-sheets", MBP);
    let fails = |error: FilmError| {
        desk.films.end(&film, Err(error));
        desk.wait_for("it fails", || matches!(desk.picture_on(MBP).movement, LoopState::Failed(_)));
    };
    desk.is_filming("blue-sheets", MBP);
    fails(FilmError::DiskFull);
    let LoopState::Failed(text) = desk.picture_on(MBP).movement else { panic!("failed") };
    assert_eq!(text, FilmError::DiskFull.to_string());
    // The other display's goes on meanwhile.
    desk.films("blue-sheets", WIDE);
    for times in 1..=3 {
        desk.pass(601.0);
        desk.wait_for("again", || desk.films.asked().iter().filter(|name| **name == film).count() == times + 1);
        fails(FilmError::Failed("No.".into()));
    }
    desk.pass(1300.0);
    assert_eq!(
        (desk.films.asked().len(), desk.picture_on(MBP).movement.clone()),
        (5, LoopState::Failed("Freshcoat couldn't film it.".into()))
    );
    assert_eq!((desk.lock().state(), desk.ends()), (ON, 1));
    // Asked for, everything gets new tries.
    desk.try_again();
    desk.pass(8.0);
    desk.wait_for("again", || desk.films.asked().len() == 6);
}

#[test]
fn a_loop_that_was_deleted_is_made_again() {
    let desk = Desk::with_films("blue-sheets");
    std::fs::remove_file(desk.film_of(MBP).unwrap()).unwrap();
    assert_eq!(desk.picture_on(MBP).movement, LoopState::Waiting);
    desk.happens(DesktopEvent::Woke);
    assert_eq!(desk.film_of(MBP), None, "the extension shows the still until then");
    desk.pass(6.0);
    desk.films("blue-sheets", MBP);
    assert_eq!(desk.films.asked().len(), 3);
}

#[test]
fn a_broken_loop_is_made_again_once() {
    let desk = Desk::with_films("blue-sheets");
    let (film, scene) = (desk.film_of(MBP).unwrap(), desk.scene());
    let breaks = || {
        std::fs::write(&film, b"half a fi").unwrap();
        desk.agent.change(|rules| rules.problem = 4);
        desk.agent.reads_scene(1, 4);
    };
    breaks();
    let posts = desk.agent.rules().posts;
    desk.pass(30.0);
    desk.wait_for("it is gone", || desk.film_of(MBP).is_none());
    assert_eq!(desk.agent.rules().posts, posts + 2, "said again, and the scene without the loop");
    desk.agent.change(|rules| rules.problem = 0);
    desk.agent.reads_scene(1, 0);
    desk.pass(6.0);
    desk.films("blue-sheets", MBP);

    breaks();
    desk.pass(30.0);
    desk.wait_for("it is given up", || matches!(desk.picture_on(MBP).movement, LoopState::Failed(_)));
    desk.pass(600.0);
    assert_eq!(desk.films.asked().len(), 3);
    assert!(desk.film_of(WIDE) == scene.displays[WIDE].film && film.exists());
    // The picture is right all the time.
    assert_eq!((desk.lock().state(), desk.ends()), (ON, 1), "{}", desk.log());
}

#[test]
fn a_loop_that_is_whole_and_cant_be_played_is_said_and_left_alone() {
    let desk = Desk::with_films("blue-sheets");
    desk.agent.change(|rules| rules.problem = 4);
    desk.agent.reads_scene(1, 4);
    desk.pass(100.0);
    desk.wait_for("somebody looked", || desk.log().contains("the extension can't play a loop: looking at 2"));
    desk.pass(100.0);
    assert_eq!((desk.films.asked().len(), desk.lock().state(), desk.ends()), (2, ON, 1));
    assert!(desk.film_of(MBP).is_some_and(|film| film.exists()));
}

#[test]
fn a_changed_recipe_has_a_loop_of_its_own() {
    let desk = Desk::with_films("blue-sheets");
    let mut picture = starter("blue-sheets");
    picture.recipe = recipe("golden-pour");
    desk.mac.folder.save_picture(&picture).unwrap();
    desk.happens(DesktopEvent::Changed);
    assert!(desk.shows(MBP, "golden-pour") && desk.film_of(MBP).is_none());
    desk.pass(6.0);
    desk.films("golden-pour", MBP);
}

#[test]
fn a_picture_from_a_video_has_its_loop_from_the_start() {
    let desk = Desk::new(true);
    let photo = PhotoBase { focus_x: 1.0, ..PhotoBase::file(format!("{}.heic", "0a".repeat(32))) };
    let video = desk.mac.folder.video_place(&photo.source).expect("a place");
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    std::fs::write(&video, b"a film").unwrap();
    let (still, size) = (desk.mac.folder.desktop().join("video.heic"), PixelSize::new(3456, 2234));
    let recipe = Recipe::plain(photo);
    desk.lock().0.known.borrow_mut().insert("video.heic".into(), (recipe.clone(), size));
    let entry = desk.lock().0.entry(&still);
    assert_eq!((entry.film.as_ref(), entry.recipe.as_ref()), (Some(&video), Some(&recipe)));
    // The fake's photos are twice as wide as high.
    let [x, y, width, height] = entry.crop.expect("a part of it");
    assert!((width - 3456.0 / 2234.0 / 2.0).abs() < 0.001 && (x + width - 1.0).abs() < 0.001 && y == 0.0 && height == 1.0);
    assert_eq!(desk.lock().0.movement(&entry), LoopState::Ready(video.clone()));
    // The video is gone: the still is all there is.
    std::fs::remove_file(video).unwrap();
    assert_eq!(desk.lock().0.entry(&still).film, None);
}

#[test]
fn asked_to_film_again_only_films_are_tried_again() {
    let desk = Desk::on_with("blue-sheets");
    let film = desk.film("blue-sheets", MBP);
    for time in 1..=3 {
        desk.wait_for("it is asked for", || desk.films.asked().iter().filter(|asked| **asked == film).count() == time);
        desk.films.end(&film, Err(FilmError::Unreadable));
        desk.wait_for("it failed", || !matches!(desk.picture_on(MBP).movement, LoopState::Making(_)));
        if time == 1 {
            desk.films("blue-sheets", WIDE);
        }
        desk.pass(610.0);
    }
    assert!(matches!(desk.picture_on(MBP).movement, LoopState::Failed(_)), "{:?}", desk.picture_on(MBP).movement);
    // Somebody picked another wallpaper on the other display, which stays.
    let aerials = "com.apple.wallpaper.choice.aerials";
    (0..2).for_each(|space| desk.agent.gives(WIDE, &space_id(WIDE, space), aerials));
    desk.pass(5.0);
    desk.happens(DesktopEvent::Woke);
    desk.pass(5.0);
    assert!(desk.picture_on(WIDE).is_declined, "{}", desk.log());
    let (rules, sets) = (desk.agent.rules(), desk.mac.set_count());

    desk.lock().film_again();
    desk.films("blue-sheets", MBP);
    assert!(matches!(desk.picture_on(MBP).movement, LoopState::Ready(_)));
    let now = desk.agent.rules();
    assert_eq!((now.ends, now.store_writes, now.registrations), (rules.ends, rules.store_writes, rules.registrations));
    assert!(desk.mac.set_count() == sets && desk.agent.provider(WIDE, &space_id(WIDE, 0)) == aerials);
    assert!(desk.picture_on(WIDE).is_declined && desk.lock().state() == ON);
}

#[test]
fn asked_to_film_again_a_loop_that_cant_be_played_is_looked_at_again() {
    let desk = Desk::with_films("blue-sheets");
    desk.agent.change(|rules| rules.problem = 4);
    desk.agent.reads_scene(1, 4);
    let looks = || desk.log().matches("the extension can't play a loop: looking at 2").count();
    desk.pass(100.0);
    desk.wait_for("somebody looked", || looks() == 1);
    desk.pass(100.0);
    assert_eq!(looks(), 1);
    desk.lock().film_again();
    desk.pass(100.0);
    desk.wait_for("somebody looked again", || looks() == 2);
    assert_eq!((desk.ends(), desk.lock().state()), (1, ON));
}
