//! cmd-Z: every change has a step back with a name, as many as thirty of them, and each can be done again.

use std::collections::BTreeMap;

use freshcoat_kit::{Date, LightStart, Mode, Picture, Samples, Showing, SunLight, WallpaperCollection};
use freshcoat_model::{Setting, WallpaperModel};
use freshcoat_render::MacAccent;
use gpui::{AsyncApp, Context};

use crate::{desk::*, tests, unsaved::Full};

tests![
    every_change_goes_back_and_again,
    a_long_way_back_and_again,
    any_way_through_the_library,
    thirty_steps_and_no_more,
    the_undo_on_screen_comes_first,
    the_undo_on_screen_ends_its_step,
    what_was_changed_since_then_stays,
    something_new_ends_the_way_forward,
    a_setting_tried_out_is_one_step,
    a_setting_that_is_back_is_no_step,
    what_somebody_else_changed_is_left_out,
    a_full_disk_loses_no_step,
    half_a_step_goes_on_where_it_stuck,
    photos_and_their_collection_are_one_step,
    a_file_is_one_step,
    nothing_is_left_after_a_restart,
];

type Do = fn(&mut WallpaperModel, &mut Context<WallpaperModel>);

/// Everything a person can see: the documents without their dates, and what is on.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    pictures: BTreeMap<String, Picture>,
    collections: Vec<WallpaperCollection>,
    desktop: String,
    accent: Option<MacAccent>,
    follows: (bool, bool),
}

fn seen(desk: &Desk) -> Seen {
    let date = Date::UNIX_EPOCH;
    let accent = desk.driver.accent.get();
    desk.read(|model| Seen {
        pictures: model.pictures().iter().map(|(id, own)| (id.clone(), Picture { updated_at: date, ..own.clone() })).collect(),
        collections: model.collections().iter().map(|own| WallpaperCollection { updated_at: date, ..own.clone() }).collect(),
        desktop: format!("{} {:?} {:?}", model.state().separate, model.state().shared, model.state().displays),
        accent,
        follows: (model.accent_follows(), model.moves_on_lock_screen()),
    })
}

/// Says only what differs: all of it would fill many screens.
#[track_caller]
fn assert_same(one: &Seen, other: &Seen, when: &str) {
    let mut wrong = Vec::new();
    for id in one.pictures.keys().chain(other.pictures.keys()) {
        if one.pictures.get(id) != other.pictures.get(id) {
            wrong.push(format!(
                "{id}: {:?}",
                [one, other].map(|seen| seen.pictures.get(id).map(|own| (&own.name, own.counts_as_dark, own.created_at)))
            ));
        }
    }
    let find = |seen: &Seen, id: &str| seen.collections.iter().find(|own| own.id == id).cloned();
    for id in one.collections.iter().chain(&other.collections).map(|own| &own.id) {
        if find(one, id) != find(other, id) {
            wrong.push(format!("{:#?}\n{:#?}", find(one, id), find(other, id)));
        }
    }
    if (&one.desktop, one.accent, one.follows) != (&other.desktop, other.accent, other.follows) {
        wrong.push(format!("{} {:?} {:?}\n{} {:?} {:?}", one.desktop, one.accent, one.follows, other.desktop, other.accent, other.follows));
    }
    assert!(wrong.is_empty(), "{when}:\n{}", wrong.join("\n"));
}

fn title(desk: &Desk) -> Option<String> {
    desk.read(|model| model.undo_title()).map(|title| title.to_string())
}

fn step_back(desk: &Desk) -> bool {
    desk.go(|model, cx| model.undo(cx))
}

/// Without the notice: it isn't about that here.
fn step_far_back(desk: &Desk) -> bool {
    desk.go(|model, cx| {
        model.dismiss_notice(cx);
        model.undo(cx)
    })
}

fn step_again(desk: &Desk) -> bool {
    desk.go(|model, cx| model.redo(cx))
}

fn change(model: &mut WallpaperModel, id: &str, change: impl FnOnce(&mut WallpaperCollection), cx: &mut Context<WallpaperModel>) {
    let mut copy = model.collection(id).expect("a collection").clone();
    change(&mut copy);
    model.save_collection(&copy, cx);
}

const ALL: &[(&str, Do)] = &[
    ("Delete Blue Sheets", |model, cx| model.delete_from_library(&[BLUE.into()], cx)),
    ("Delete 2 Pictures", |model, cx| model.delete_from_library(&[EMBER.into(), GOLDEN.into()], cx)),
    ("Rename Sheets", |model, cx| model.rename_picture(DROPS, "Sheets", cx)),
    ("Dark or Light for Sheets", |model, cx| model.set_counts_as_dark(Some(true), DROPS, cx)),
    ("New Collection Mine", |model, cx| _ = model.new_collection("Mine", vec![DROPS.into()], Mode::Interval, cx)),
    ("Rename Glass", |model, cx| model.rename_collection(GLASS, "Glass", cx)),
    ("Rhythm of Glass", |model, cx| model.adjust(GLASS, Setting::Interval, |own| own.interval.minutes = 5, cx)),
    ("Rhythm of Glass", |model, cx| model.adjust(GLASS, Setting::Mode, |own| own.mode = Mode::Sun, cx)),
    ("Dark Pictures of Glass", |model, cx| model.adjust(GLASS, Setting::DarkOnly, |own| own.dark_only = !own.dark_only, cx)),
    ("Sort Glass", |model, cx| change(model, GLASS, |own| own.pictures.reverse(), cx)),
    ("Add Sheets to Glass", |model, cx| model.add_from_library(&[DROPS.into()], GLASS, cx)),
    ("Take Sheets out of Glass", |model, cx| model.take_out(DROPS, GLASS, cx)),
    ("Picture for Noon", |model, cx| _ = model.swap(SunLight::Noon, LINED, HALO, cx)),
    ("Time of Noon", |model, cx| {
        model.set_start(SunLight::Noon, Some(LightStart::new(freshcoat_kit::Anchor::Noon, 12)), HALO, cx);
    }),
    ("Set Glass", |model, cx| _ = model.put_on(shows(GLASS), None, cx)),
    ("Skip", |model, cx| model.skip(None, cx)),
    ("Set Sheets", |model, cx| model.set(Showing::Picture(DROPS.into()), Some("b"), cx)),
    ("The Same on Every Display", |model, cx| model.set_separate(false, cx)),
    ("One for Each Display", |model, cx| model.set_separate(true, cx)),
    ("Leave the Desktop Alone", |model, cx| model.stop(cx)),
    ("Delete Glass", |model, cx| model.delete_collection(GLASS, cx)),
    ("Use Red", |model, cx| model.use_accent(MacAccent::Red, cx)),
    ("Accent Follows", |model, cx| model.set_accent_follows(true, cx)),
    ("Move on the Lock Screen", |model, cx| model.adjust_lock_screen(true, cx)),
];

fn two(cx: AsyncApp) -> Desk {
    let desk = Desk::new(vec![laptop(), wide()], false, cx);
    desk.driver.accent.set(None);
    desk
}

/// Each on its own: with its name, and to where it was.
async fn every_change_goes_back_and_again(cx: AsyncApp) {
    let desk = two(cx);
    for (name, act) in ALL {
        let before = seen(&desk);
        desk.go(act);
        let after = seen(&desk);
        assert!(before != after, "{name} does something");
        assert_eq!(title(&desk).as_deref(), Some(*name));
        assert!(step_far_back(&desk), "{name}");
        assert_same(&seen(&desk), &before, &format!("back before {name}"));
        assert_eq!(desk.read(|model| model.redo_title()).as_deref(), Some(*name));
        assert!(step_again(&desk), "{name} again");
        assert_same(&seen(&desk), &after, &format!("{name} again"));
        assert_eq!(title(&desk).as_deref(), Some(*name));
    }
}

async fn a_long_way_back_and_again(cx: AsyncApp) {
    let desk = two(cx);
    let mut on_the_way = vec![seen(&desk)];
    for (_, act) in ALL {
        desk.go(act);
        on_the_way.push(seen(&desk));
    }
    for _ in 0..2 {
        for (at, (name, _)) in ALL.iter().enumerate().rev() {
            assert_same(&seen(&desk), &on_the_way[at + 1], &format!("after {name}"));
            assert!(step_far_back(&desk), "{name}");
        }
        assert_same(&seen(&desk), &on_the_way[0], "at the start");
        assert!(!step_far_back(&desk) && title(&desk).is_none(), "that was all");
        for (at, (name, _)) in ALL.iter().enumerate() {
            assert!(step_again(&desk), "{name} again");
            assert_same(&seen(&desk), &on_the_way[at + 1], &format!("{name} again"));
        }
        assert!(!step_again(&desk));
    }
}

/// Something anybody could do next, with whatever is there.
fn anything(desk: &Desk, dice: &mut impl FnMut(usize) -> usize) {
    let mut pictures: Vec<String> = desk.read(|model| model.pictures().keys().cloned().collect());
    pictures.sort();
    let collections: Vec<String> = desk.read(|model| model.collections().iter().map(|own| own.id.clone()).collect());
    let one = pictures[dice(pictures.len())].clone();
    let other = pictures[dice(pictures.len())].clone();
    let own = collections[dice(collections.len())].clone();
    let light = SunLight::ALL[dice(6)];
    let (which, more) = (dice(16), dice(7));
    desk.go(|model, cx| match which {
        0 => model.delete_from_library(&[one, other], cx),
        1 => model.rename_picture(&one, &format!("Name {more}"), cx),
        2 => model.add_from_library(&[one, other], &own, cx),
        3 => {
            let inside = model.collection(&own).unwrap().pictures.clone();
            if !inside.is_empty() {
                model.take_out(&inside[more % inside.len()], &own, cx);
            }
        }
        4 => change(
            model,
            &own,
            |own| {
                (0..more).for_each(|_| {
                    if let Some(last) = own.pictures.pop() {
                        own.pictures.insert(0, last)
                    }
                })
            },
            cx,
        ),
        5 => _ = model.swap(light, &one, &own, cx),
        6 => model.put_back(light, &own, cx),
        7 => model.use_in_six_lights(&one, &own, cx),
        8 => _ = model.new_collection("New", vec![one, other], Mode::ALL[more % 3], cx),
        9 if collections.len() > 3 => model.delete_collection(&own, cx),
        10 => _ = model.put_on(shows(&own), [None, Some("a"), Some("b")][more % 3], cx),
        11 => _ = model.put_on(Showing::Picture(one), None, cx),
        12 => model.skip(None, cx),
        13 => model.adjust_separate(more % 2 == 0, cx),
        14 if more == 0 => model.stop(cx),
        15 => _ = model.place_picture(&one, &own, more, cx),
        _ => _ = model.duplicate(&model.collection(&own).unwrap().clone(), cx),
    });
}

/// Without how far each rhythm is: when the picture that is up is taken away and comes back, the one that took its place stays up.
fn loosely(seen: &Seen) -> Seen {
    let mut desktop = String::new();
    let mut rest = seen.desktop.as_str();
    while let Some(at) = rest.find("since: ") {
        desktop.push_str(&rest[..at]);
        rest = &rest[at + rest[at..].find(" }").expect("the end of a rhythm")..];
    }
    Seen { desktop: desktop + rest, ..seen.clone() }
}

/// What the library was after each step is written down beside it. Wherever one goes from there, it is that again.
async fn any_way_through_the_library(cx: AsyncApp) {
    for seed in 1..=12u64 {
        let desk = two(cx.clone());
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut dice = move |sides: usize| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as usize % sides
        };
        let (mut all, mut at) = (vec![seen(&desk)], 0);
        // The button the last change brought along.
        let mut offer = None;
        let up = |desk: &Desk| desk.read(|model| model.notice().filter(|notice| notice.offers_undo()).map(|notice| notice.id));
        for turn in 0..260 {
            let when = format!("seed {seed}, turn {turn}");
            match dice(10) {
                0..=4 => {
                    let last = up(&desk);
                    let before = seen(&desk);
                    anything(&desk, &mut dice);
                    let now = seen(&desk);
                    if now != before {
                        offer = up(&desk).filter(|new| Some(*new) != last);
                        all.truncate(at + 1);
                        all.push(now);
                        at += 1;
                        // As many as are kept.
                        let over = all.len().saturating_sub(31);
                        (all, at) = (all.split_off(over), at - over);
                    }
                }
                5..=7 => {
                    let went = step_far_back(&desk);
                    assert_eq!(went, at > 0, "{when}");
                    at -= usize::from(went);
                }
                8 => {
                    let went = step_again(&desk);
                    assert_eq!(went, at + 1 < all.len(), "{when}");
                    at += usize::from(went);
                }
                _ if offer.is_some() && offer == up(&desk) => {
                    desk.undo();
                    at -= 1;
                }
                _ => {}
            }
            assert_same(&loosely(&seen(&desk)), &loosely(&all[at]), &when);
        }
    }
}

async fn thirty_steps_and_no_more(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    for name in 0..34 {
        desk.go(|model, cx| model.rename_picture(BLUE, &format!("Blue {name}"), cx));
    }
    let mut steps = 0;
    while step_far_back(&desk) {
        steps += 1;
    }
    assert_eq!((steps, desk.read(|model| model.picture(BLUE).unwrap().name.clone())), (30, "Blue 3".into()));
}

async fn the_undo_on_screen_comes_first(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    desk.go(|model, cx| model.rename_picture(EMBER, "Coals", cx));
    desk.delete(BLUE);
    assert_eq!(title(&desk).as_deref(), Some("Delete Blue Sheets"));
    assert!(step_back(&desk) && desk.read(|model| model.picture(BLUE).is_some()));
    assert_eq!(title(&desk).as_deref(), Some("Rename Coals"));
    assert!(step_back(&desk) && desk.read(|model| model.picture(EMBER).unwrap().name != "Coals"));
    assert_eq!(desk.notice().as_deref(), Some("Undone: Rename Coals"));
    // The button on screen says Redo now, which isn't what the key is for.
    assert!(!step_back(&desk));
    desk.undo();
    assert_eq!(desk.notice().as_deref(), Some("Done again: Rename Coals"));
    assert_eq!(desk.read(|model| model.picture(EMBER).unwrap().name.clone()), "Coals");
}

async fn the_undo_on_screen_ends_its_step(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let before = seen(&desk);
    desk.delete(BLUE);
    desk.undo();
    assert!(title(&desk).is_none() && !step_back(&desk), "it is back already");
    assert!(step_again(&desk) && desk.read(|model| model.picture(BLUE).is_none()));
    assert!(step_back(&desk));
    assert_same(&seen(&desk), &before, "it is as it was");
}

async fn what_was_changed_since_then_stays(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    desk.go(|model, cx| model.take_out(EMBER, GLASS, cx));
    desk.go(|model, cx| model.adjust(GLASS, Setting::Random, |own| own.interval.random = !own.interval.random, cx));
    let random = desk.collection(GLASS).interval.random;
    desk.go(|model, cx| change(model, GLASS, |own| own.name = "Glass".into(), cx));
    desk.undo();
    let now = desk.collection(GLASS);
    assert_eq!((now.interval.random, now.name.as_str(), now.pictures.contains(&EMBER.to_owned())), (!random, "Glass", false));
    assert!(step_far_back(&desk) && desk.collection(GLASS).name != "Glass");
    assert!(step_far_back(&desk) && desk.collection(GLASS).pictures.contains(&EMBER.to_owned()));
    assert_eq!(desk.collection(GLASS).pictures, Samples::collections().iter().find(|own| own.id == GLASS).unwrap().pictures);
}

async fn something_new_ends_the_way_forward(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    desk.go(|model, cx| model.rename_picture(BLUE, "One", cx));
    step_far_back(&desk);
    assert!(desk.read(|model| model.redo_title().is_some()));
    desk.go(|model, cx| model.rename_picture(EMBER, "Two", cx));
    assert!(desk.read(|model| model.redo_title().is_none()) && !step_again(&desk));
}

async fn a_setting_tried_out_is_one_step(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let before = seen(&desk);
    desk.go(|model, cx| model.rename_picture(BLUE, "One", cx));
    for minutes in [5, 10, 15] {
        desk.go(|model, cx| model.adjust(GLASS, Setting::Interval, |own| own.interval.minutes = minutes, cx));
    }
    assert!(step_far_back(&desk));
    assert_eq!(title(&desk).as_deref(), Some("Rename One"));
    assert!(step_far_back(&desk));
    assert_same(&seen(&desk), &before, "it is as it was");
}

async fn a_setting_that_is_back_is_no_step(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let old = desk.collection(GLASS).interval.minutes;
    for minutes in [5, old] {
        desk.go(|model, cx| model.adjust(GLASS, Setting::Interval, |own| own.interval.minutes = minutes, cx));
    }
    assert!(title(&desk).is_none());
}

/// Another Freshcoat, or a file that was put into the library by hand.
async fn what_somebody_else_changed_is_left_out(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    desk.go(|model, cx| model.rename_picture(EMBER, "Coals", cx));
    desk.go(|model, cx| model.rename_picture(BLUE, "One", cx));
    let mut other = desk.read(|model| model.picture(BLUE).unwrap().clone());
    other.name = "Theirs".into();
    desk.folder.save_picture(&other).unwrap();
    desk.go(|model, cx| model.refresh(cx));
    assert_eq!(title(&desk).as_deref(), Some("Rename Coals"));
    assert!(step_far_back(&desk));
    assert_eq!(desk.read(|model| model.picture(BLUE).unwrap().name.clone()), "Theirs");
    assert_ne!(desk.read(|model| model.picture(EMBER).unwrap().name.clone()), "Coals");
}

async fn a_full_disk_loses_no_step(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let before = seen(&desk);
    desk.delete(BLUE);
    desk.go(|model, cx| model.adjust(GLASS, Setting::Interval, |own| own.interval.minutes = 5, cx));
    desk.set(shows(GLASS), None);
    let after = seen(&desk);
    {
        let _full = [desk.folder.pictures(), desk.folder.collections(), desk.folder.root.clone()].map(Full::new);
        for _ in 0..3 {
            assert!(step_far_back(&desk));
            assert!(desk.read(|model| model.notice().is_some_and(|notice| notice.is_problem)));
            assert_same(&seen(&desk), &after, "it is as it was");
        }
    }
    for _ in 0..3 {
        assert!(step_far_back(&desk));
    }
    assert_same(&seen(&desk), &before, "it is as it was");
    let _full = [desk.folder.pictures(), desk.folder.collections(), desk.folder.root.clone()].map(Full::new);
    assert!(step_again(&desk) && desk.read(|model| model.notice().unwrap().is_problem));
    assert_same(&seen(&desk), &before, "it is as it was");
    drop(_full);
    for _ in 0..3 {
        assert!(step_again(&desk));
    }
    assert_same(&seen(&desk), &after, "it is as it was");
}

/// The Undo on screen too: what it couldn't do is still there for the key.
async fn half_a_step_goes_on_where_it_stuck(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let before = seen(&desk);
    let files = ["beach.png", "forest.png"].map(|name| desk.photo(name)).to_vec();
    desk.go(|model, cx| model.take_in(files, Some(GLASS), cx)).await;
    let full = Full::new(desk.folder.pictures());
    assert!(step_far_back(&desk));
    let said = desk.notice().unwrap();
    assert!(said.starts_with("Only a part of it is undone.") && said.contains("couldn't be saved"), "{said}");
    assert_eq!(desk.collection(GLASS).pictures, before.collections.iter().find(|own| own.id == GLASS).unwrap().pictures);
    drop(full);
    assert!(step_far_back(&desk));
    assert_same(&seen(&desk), &before, "it is as it was");
    assert!(
        step_again(&desk)
            && desk.collection(GLASS).pictures.len() == 2 + before.collections.iter().find(|own| own.id == GLASS).unwrap().pictures.len()
    );
    let full = Full::new(desk.folder.collections());
    assert!(step_back(&desk));
    drop(full);
    assert!(step_far_back(&desk));
    assert_same(&seen(&desk), &before, "it is as it was");
}

async fn photos_and_their_collection_are_one_step(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let before = seen(&desk);
    let files = ["beach.png", "forest.png"].map(|name| desk.photo(name)).to_vec();
    desk.go(|model, cx| model.take_in(files, Some(GLASS), cx)).await;
    let after = seen(&desk);
    assert_eq!(title(&desk).as_deref(), Some("Add 2 Pictures to Glass Works"));
    assert!(step_far_back(&desk));
    assert_same(&seen(&desk), &before, "it is as it was");
    assert!(desk.read(|model| model.recently_deleted().is_empty()), "they were never meant to be there");
    assert_eq!(desk.go(|model, cx| model.tidy(cx)).await, Vec::<String>::new());
    assert!(step_again(&desk));
    assert_same(&seen(&desk), &after, "it is as it was");
    let photos = |model: &WallpaperModel| {
        let own = model.pictures().values().filter_map(|picture| {
            model.folder.photo_file(match &picture.recipe.photo()?.source {
                freshcoat_kit::PhotoBaseSource::File(name) => name,
                freshcoat_kit::PhotoBaseSource::Mac(_) => return None,
            })
        });
        own.count()
    };
    assert_eq!(desk.read(photos), 2);
}

async fn a_file_is_one_step(cx: AsyncApp) {
    let (here, there) = (Desk::new(vec![laptop()], false, cx.clone()), Desk::new(vec![laptop()], false, cx));
    let recipe = Samples::pictures()[0].recipe.clone().with_seed(77.0);
    let ids: Vec<String> = ["One", "Two"].map(|name| here.go(|model, cx| model.keep(&recipe, Some(name), None, cx).id)).into();
    let own = here.go(|model, cx| model.new_collection("From a friend", ids, Mode::Interval, cx));
    let file = here.folder.root.join("Friend.freshcoat");
    here.go(|model, cx| model.export_to(file.clone(), Vec::new(), vec![own.id.clone()], cx)).await;
    let before = seen(&there);
    there.go(|model, cx| model.import(file, cx)).await;
    let after = seen(&there);
    assert_eq!(title(&there).as_deref(), Some("Add From a friend"));
    assert!(step_far_back(&there));
    assert_same(&seen(&there), &before, "it is as it was");
    assert!(step_again(&there));
    assert_same(&seen(&there), &after, "it is as it was");
}

/// What was undone stays undone, and what was done stays done.
async fn nothing_is_left_after_a_restart(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    desk.go(|model, cx| model.rename_picture(EMBER, "Coals", cx));
    desk.delete(BLUE);
    desk.delete(DROPS);
    desk.undo();
    let before = seen(&desk);
    desk.go(|model, _| model.quit());
    let next = Desk::at(now(), vec![laptop()], false, Some(desk.folder.clone()), desk.cx.clone());
    assert!(title(&next).is_none() && !step_back(&next) && !step_again(&next));
    let after = seen(&next);
    assert_eq!((after.pictures, after.collections), (before.pictures, before.collections));
}
