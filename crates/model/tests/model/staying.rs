//! One picture stays, one goes up now, one that was up before comes back, and what is left on a display that nothing is set for.

use freshcoat_kit::{Mode, Showing, SunLight, WallpaperCollection, adding};
use freshcoat_model::{Recent, ScreenText};
use gpui::AsyncApp;

use crate::{desk::*, tests};

tests![
    a_picture_stays_and_the_collection_goes_on,
    what_stays_is_there_the_next_day,
    any_picture_can_go_up_now,
    a_bright_one_waits_for_the_light,
    back_is_the_picture_before,
    back_to_the_collection_that_ran,
    undo_is_no_way_forward,
    what_was_up_is_known_the_next_time,
    left_alone_and_on_again,
    your_own_wallpaper_is_nothing_of_ours,
    what_is_deleted_stays_up_under_its_name,
    back_to_the_light_of_the_day,
    several_pictures_become_several_lights,
    a_light_says_what_it_shows,
    what_stops_is_said,
];

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop(), wide()], false, cx)
}

/// The same library, `hours` later.
fn later(desk: &Desk, hours: f64) -> Desk {
    let at = adding(now(), hours * 3600.0);
    Desk::at(at, desk.displays.borrow().clone(), false, Some(desk.folder.clone()), desk.cx.clone())
}

fn mode(desk: &Desk, id: &str, mode: Mode) {
    desk.save(&WallpaperCollection { mode, ..desk.collection(id) });
}

fn name(desk: &Desk, id: &str) -> String {
    desk.read(|model| model.picture(id).unwrap().name.clone())
}

async fn a_picture_stays_and_the_collection_goes_on(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(GLASS), None);
    let up = desk.up();
    assert!(desk.read(|model| model.can_stay(None) && !model.stays(None)));
    desk.go(|model, cx| model.stay(None, cx));
    assert_eq!(desk.notice(), Some(format!("Glass Works stays on {}", name(&desk, &up))));
    assert!(desk.read(|model| model.stays(None) && !model.can_stay(None)));
    let (line, next, bar) = desk.read(|model| {
        let on = model.on_now();
        (model.line(&on), model.up_next(&on), model.bar_text(&on))
    });
    assert_eq!((line.as_str(), bar.line.as_str()), ("Stays until you go on", "from Glass Works, until you go on"));
    assert!(next.len() > 2 && next.iter().all(|tile| tile.time.is_none()), "what comes then can still be seen");
    assert_eq!(desk.read(|model| ScreenText::new("a", model)).rhythm, "stays until you go on");

    desk.go(|model, cx| model.undo(cx));
    assert!(!desk.read(|model| model.stays(None)));
    desk.go(|model, cx| model.redo(cx));
    assert!(desk.read(|model| model.stays(None)));
    desk.go(|model, cx| model.go_on(None, cx));
    assert_eq!((desk.notice().as_deref(), desk.up()), (Some("Glass Works goes on"), up.clone()));
    assert!(desk.read(|model| !model.stays(None) && model.undo_title().unwrap() == "Go On with Glass Works"));
    desk.go(|model, cx| model.stay(None, cx));
    desk.go(|model, cx| model.skip(None, cx));
    assert!(desk.up() != up && !desk.read(|model| model.stays(None)));
}

async fn what_stays_is_there_the_next_day(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(GLASS), None);
    desk.go(|model, cx| model.skip(None, cx));
    let up = desk.up();
    desk.go(|model, cx| model.stay(None, cx));
    let next = later(&desk, 31.0);
    assert_eq!(next.up(), up);
    next.go(|model, cx| model.go_on(None, cx));
    assert_eq!(next.up(), up, "for one more round");
    assert_ne!(later(&next, 34.0).up(), up);
}

async fn any_picture_can_go_up_now(cx: AsyncApp) {
    let desk = desk(cx);
    let glass = desk.collection(GLASS);
    let third = glass.pictures[2].clone();
    let show = |id: &str, light: Option<SunLight>, of: &str| desk.go(|model, cx| model.show_now(id, light, of, None, cx));
    assert!(show(&third, None, GLASS));
    assert_eq!((desk.up(), desk.notice().as_deref()), (third.clone(), Some("Glass Works is on every display")));
    assert_eq!(desk.read(|model| model.showing(None).unwrap().next.unwrap().picture), glass.pictures[3], "it goes on from there");
    assert!(show(&glass.pictures[0], None, GLASS));
    assert_eq!(desk.notice(), Some(format!("{} is on now", name(&desk, &glass.pictures[0]))));
    desk.go(|model, cx| model.undo(cx));
    assert_eq!(desk.up(), third);

    mode(&desk, HALO, Mode::Sun);
    let main = desk.collection(HALO).sun_picture().unwrap().clone();
    assert!(show(&main, Some(SunLight::Dawn), HALO));
    assert_eq!(desk.notice().as_deref(), Some("Slow Halo is on every display. Glass Works stopped."));
    assert_eq!(desk.read(|model| model.showing(None).unwrap().slot.light), Some(SunLight::Dawn));
    mode(&desk, POSTERS, Mode::Single);
    let last = desk.collection(POSTERS).pictures.last().unwrap().clone();
    assert!(show(&last, None, POSTERS));
    assert_eq!((desk.up(), desk.collection(POSTERS).single), (last.clone(), Some(last)));

    // Where it runs, and nowhere else.
    desk.set(shows(GLASS), Some("b"));
    assert!(show(&third, None, GLASS));
    let on = |display: &str| desk.read(|model| model.showing(Some(display))).unwrap().slot.picture;
    assert_eq!(on("b"), third);
    assert_ne!(on("a"), third);
    desk.go(|model, cx| model.stay_with(&glass.pictures[1], None, GLASS, cx));
    assert!(desk.read(|model| model.stays(Some("b")) && !model.stays(Some("a"))) && on("b") == glass.pictures[1]);
    // One that isn't on has no rhythm that could wait.
    desk.go(|model, cx| model.stay_with(&glass.pictures[1], None, PAPER, cx));
    assert_eq!(desk.collection(PAPER).mode, Mode::Single);
    assert!(desk.notice().unwrap().starts_with("Paper Weather stays on "));
}

async fn a_bright_one_waits_for_the_light(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], true, cx);
    desk.save(&WallpaperCollection { dark_only: true, ..desk.collection(GLASS) });
    desk.until_measured().await;
    desk.set(shows(GLASS), None);
    let up = desk.up();
    assert!(!desk.go(|model, cx| model.show_now(GOLDEN, None, GLASS, None, cx)));
    assert!(desk.notice().unwrap().starts_with("Golden Pour shows when macOS is light.") && desk.up() == up);
}

async fn back_is_the_picture_before(cx: AsyncApp) {
    let desk = desk(cx);
    assert_eq!(desk.read(|model| model.back()), None);
    desk.set(shows(GLASS), None);
    assert_eq!(desk.read(|model| model.back()), None, "nothing was up before it");
    let first = desk.up();
    desk.go(|model, cx| model.skip(None, cx));
    let second = desk.up();
    desk.go(|model, cx| model.skip(None, cx));
    let third = desk.up();
    let recent = |desk: &Desk| desk.read(|model| model.recent().into_iter().map(|one| one.picture).collect::<Vec<_>>());
    assert_eq!(recent(&desk), [second.clone(), first.clone()]);
    let back = |desk: &Desk| {
        let to = desk.read(|model| model.back()).unwrap();
        assert!(desk.go(|model, cx| model.go_back(&to, cx)));
    };
    back(&desk);
    assert_eq!((desk.up(), desk.notice()), (second.clone(), Some(format!("Back to {}", name(&desk, &second)))));
    assert_eq!(desk.read(|model| model.showing(None).unwrap().next.unwrap().picture), third, "it goes on as it did then");
    back(&desk);
    assert_eq!(desk.up(), third, "and back again");
    // Gone from its collection it still comes back, alone.
    desk.go(|model, cx| model.remove(&second, GLASS, cx));
    let to = desk.read(|model| model.recent()).into_iter().find(|one| one.picture == second).unwrap();
    assert!(desk.go(|model, cx| model.go_back(&to, cx)));
    assert_eq!(desk.read(|model| model.running(None).unwrap().showing.clone()), Showing::Picture(second.clone()));
    desk.delete(&first);
    assert!(!recent(&desk).contains(&first));
}

async fn back_to_the_collection_that_ran(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(GLASS), None);
    desk.go(|model, cx| model.skip(None, cx));
    let up = desk.up();
    desk.go(|model, cx| model.put_on(Showing::Picture(BLUE.into()), None, cx));
    assert_eq!(desk.notice().as_deref(), Some("Blue Sheets is on every display. Glass Works stopped."));
    desk.go(|model, cx| model.put_on(Showing::Picture(DROPS.into()), None, cx));
    let to = desk.read(|model| model.back()).unwrap();
    assert_eq!(to, Recent { picture: up.clone(), collection: Some(GLASS.into()) });
    assert_eq!(desk.read(|model| model.back_name(&to)), "Glass Works");
    desk.go(|model, cx| model.go_back(&to, cx));
    assert_eq!((desk.up(), desk.notice().as_deref()), (up, Some("Back to Glass Works")));
    assert_eq!(desk.read(|model| model.back_name(&model.back().unwrap())), "Night Drops");
}

async fn undo_is_no_way_forward(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(GLASS), None);
    desk.go(|model, cx| model.put_on(Showing::Picture(BLUE.into()), None, cx));
    desk.go(|model, cx| model.undo(cx));
    assert_eq!(desk.read(|model| model.back()), None, "it is as if it had never been up");
}

async fn what_was_up_is_known_the_next_time(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(Showing::Picture(BLUE.into()), None);
    desk.set(Showing::Picture(DROPS.into()), None);
    let next = later(&desk, 1.0);
    assert_eq!(next.read(|model| model.recent()), [Recent { picture: BLUE.into(), collection: None }]);
    std::fs::write(desk.folder.recent(), "[{\"picture\":").unwrap();
    assert!(later(&desk, 2.0).read(|model| model.recent()).is_empty(), "a broken list is no list");
}

async fn left_alone_and_on_again(cx: AsyncApp) {
    let desk = desk(cx);
    assert!(desk.read(|model| model.left_over(None).is_none() && model.left_alone_at().is_none() && model.left_name().is_none()));
    desk.set(shows(GLASS), None);
    desk.set(Showing::Picture(BLUE.into()), Some("b"));
    let up = desk.up();
    desk.go(|model, cx| model.stop(cx));
    let left = |desk: &Desk, display: &str| desk.read(|model| model.left_over(Some(display))).unwrap();
    assert_eq!((left(&desk, "a").name.as_str(), left(&desk, "b").name.as_str()), ("Glass Works", "Blue Sheets"));
    assert_eq!(left(&desk, "a").look.unwrap().0.picture, up);

    let next = later(&desk, 24.0);
    assert_eq!(next.read(|model| ScreenText::new("a", model)).rhythm, "Left alone since yesterday");
    assert_eq!(left(&next, "a").look.unwrap().0.picture, up, "nothing has changed since");
    let bar = next.read(|model| model.bar_text(&model.on_now()));
    assert_eq!((bar.title.as_str(), bar.line.as_str()), ("Glass Works", "Left alone since yesterday. Its last picture is still up."));
    assert_eq!(next.read(|model| model.left_name().map(str::to_owned)).as_deref(), Some("Glass Works"));
    next.go(|model, cx| model.go_on_again(cx));
    assert_eq!(next.notice().as_deref(), Some("Glass Works is on again"));
    let on = |display: &str| next.read(|model| model.running(Some(display)).map(|running| running.showing.clone()));
    assert_eq!((on("a"), on("b")), (Some(shows(GLASS)), Some(Showing::Picture(BLUE.into()))));
    assert!(next.read(|model| model.left_alone_at().is_none()));
    next.go(|model, cx| model.undo(cx));
    assert!(next.read(|model| model.left_name().is_some() && !model.state().has_something_set()));
}

async fn your_own_wallpaper_is_nothing_of_ours(cx: AsyncApp) {
    let desk = desk(cx);
    desk.driver.own_wallpapers.borrow_mut().extend(["a", "b"].map(|id| (id.to_owned(), None)));
    desk.set(shows(GLASS), None);
    desk.go(|model, cx| model.put_own_back(cx));
    assert!(desk.read(|model| model.left_over(None).is_none() && model.left_name() == Some("Glass Works")));
    let text = desk.read(|model| ScreenText::new("a", model));
    assert_eq!((text.title.as_str(), text.rhythm.as_str()), ("Your own wallpaper", "Left alone since today"));
}

async fn what_is_deleted_stays_up_under_its_name(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(Showing::Picture(DROPS.into()), None);
    desk.set(shows(GLASS), None);
    let up = desk.up();
    desk.go(|model, cx| model.delete_collection(GLASS, cx));
    let said = desk.read(|model| model.notice().cloned()).unwrap();
    assert_eq!(said.text, "Deleted Glass Works. Its last picture stays on every display.");
    assert_eq!((said.action.as_deref(), said.other.as_deref()), (Some("Undo"), Some("Back to Night Drops")));
    let left = desk.read(|model| model.left_over(None)).unwrap();
    assert_eq!((left.name.as_str(), left.look.unwrap().0.picture, left.alone), ("Glass Works", up, None));
    assert_eq!(desk.read(|model| ScreenText::new("a", model)).title, "Glass Works");
    desk.go(|model, cx| model.perform_other(cx));
    assert_eq!((desk.up().as_str(), desk.notice().as_deref()), (DROPS, Some("Back to Night Drops")));

    desk.delete(DROPS);
    assert!(desk.notice().unwrap().starts_with("Deleted Night Drops. It stays on every display."), "{:?}", desk.notice());
    desk.go(|model, cx| model.undo(cx));
    assert_eq!(desk.up(), DROPS);
    desk.go(|model, cx| model.delete_collection(POSTERS, cx));
    assert_eq!(desk.notice().as_deref(), Some("Deleted Posters. Its pictures are still in the library."));
}

async fn back_to_the_light_of_the_day(cx: AsyncApp) {
    let desk = desk(cx);
    mode(&desk, HALO, Mode::Sun);
    desk.set(shows(HALO), None);
    let light = |desk: &Desk| desk.read(|model| model.showing(None).unwrap().slot.light);
    let own = light(&desk);
    assert_eq!(desk.read(|model| model.light_of_day(None)), None);
    desk.go(|model, cx| model.skip(None, cx));
    assert!(desk.notice().unwrap().ends_with(" is on now") && light(&desk) != own);
    assert_eq!(desk.read(|model| model.light_of_day(None)), own);
    desk.go(|model, cx| model.back_to_day(None, cx));
    assert_eq!((light(&desk), desk.read(|model| model.light_of_day(None))), (own, None));
    assert_eq!(desk.notice(), Some(format!("Back to {}", own.unwrap().title())));
}

async fn several_pictures_become_several_lights(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until_measured().await;
    let before = desk.collection(GLASS);
    desk.go(|model, cx| model.adjust_mode(&shows(GLASS), Mode::Sun, cx));
    let sun = desk.collection(GLASS);
    assert_eq!((sun.sun.swaps.len(), &sun.pictures), (6, &before.pictures));
    let bright = |light| desk.read(|model| model.slot_is_dark(&sun.sun_slot(light).unwrap())).unwrap();
    assert!(bright(SunLight::Night) && !bright(SunLight::Noon), "dark at night, bright at noon");
    let different: std::collections::BTreeSet<_> = sun.sun.swaps.values().collect();
    assert_eq!(different.len(), 6);
    desk.go(|model, cx| model.undo(cx));
    assert_eq!((desk.collection(GLASS).sun, desk.collection(GLASS).mode), (before.sun.clone(), before.mode));

    desk.go(|model, cx| model.adjust_mode(&shows(GLASS), Mode::Sun, cx));
    desk.go(|model, cx| model.use_in_every_light(GOLDEN, GLASS, cx));
    assert_eq!(desk.notice().as_deref(), Some("Golden Pour in six lights"));
    assert!(desk.collection(GLASS).sun.swaps.is_empty());
    desk.go(|model, cx| model.use_for_every_light(GLASS, cx));
    assert_eq!(desk.collection(GLASS).sun, sun.sun);
    // What you made of it is never thrown over.
    desk.go(|model, cx| model.use_in_every_light(GOLDEN, GLASS, cx));
    desk.go(|model, cx| model.adjust_mode(&shows(GLASS), Mode::Interval, cx));
    desk.go(|model, cx| model.adjust_mode(&shows(GLASS), Mode::Sun, cx));
    assert!(desk.collection(GLASS).sun.swaps.is_empty() && desk.collection(GLASS).sun.picture.as_deref() == Some(GOLDEN));
    let two = desk.go(|model, cx| model.new_collection("Two", vec![GOLDEN.into(), LINED.into()], Mode::Sun, cx));
    desk.go(|model, cx| model.use_for_every_light(&two.id, cx));
    let lights = desk.collection(&two.id).sun.swaps;
    assert_eq!((lights[&SunLight::Night].as_str(), lights[&SunLight::Noon].as_str()), (LINED, GOLDEN));
}

async fn a_light_says_what_it_shows(cx: AsyncApp) {
    let desk = desk(cx);
    mode(&desk, HALO, Mode::Sun);
    let before = desk.collection(HALO).sun;
    desk.go(|model, cx| model.swap_in(SunLight::Noon, BLUE, HALO, cx));
    assert_eq!(desk.notice().as_deref(), Some("Noon shows Blue Sheets now"));
    desk.go(|model, cx| model.use_in_six_lights(DROPS, HALO, cx));
    assert_eq!(desk.notice().as_deref(), Some("Night Drops in 5 lights"), "Noon keeps its own");
    desk.go(|model, cx| model.undo(cx));
    desk.go(|model, cx| model.undo(cx));
    assert_eq!(desk.collection(HALO).sun, before);
}

async fn what_stops_is_said(cx: AsyncApp) {
    let desk = desk(cx);
    let put = |showing: Showing, on: Option<&str>| {
        desk.go(|model, cx| model.put_on(showing, on, cx));
        desk.notice().unwrap()
    };
    let blue = || Showing::Picture(BLUE.into());
    assert_eq!(put(shows(GLASS), None), "Glass Works is on every display");
    assert_eq!(put(blue(), Some("b")), "Blue Sheets is on 38-inch", "it goes on beside it");
    assert_eq!(put(blue(), Some("a")), "Blue Sheets is on MacBook Pro. Glass Works stopped.");
    put(shows(GLASS), None);
    desk.go(|model, cx| model.stay(None, cx));
    assert_eq!(put(blue(), None), "Blue Sheets is on every display", "what stood still can't stop");
}
