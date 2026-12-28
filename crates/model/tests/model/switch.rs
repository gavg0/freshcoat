//! Who waits for light mode, and what is said about it.

use freshcoat_kit::{Mode, PictureSlot, SunLight};
use freshcoat_model::{DarkText, Waiting};
use gpui::AsyncApp;

use crate::{desk::*, tests};

const SKY: &str = "starter-sky-arch";

tests![
    the_row_counts_pictures,
    the_row_says_what_night_does,
    the_centre_says_who_waits,
    single_says_what_a_click_does,
    those_wait_that_the_desktop_leaves_out,
    in_light_mode_nobody_waits_until_you_ask,
    when_none_is_dark_nobody_waits,
    nothing_is_called_bright_before_it_is_measured,
    your_word_on_a_picture_shows,
    a_bright_picture_is_saved_and_the_notice_says_when,
    what_isnt_on_the_desktop_doesnt_stay_up,
    nothing_waits_when_it_shows_at_once,
    a_picture_that_was_just_made_gets_its_notice_once_it_is_measured,
    keeping_only_one_up_leaves_the_others_in_the_collection,
    a_copy_loses_nothing,
];

async fn the_row_counts_pictures(_: AsyncApp) {
    let row = |dark, total, on, mode| DarkText::row(mode, on, dark, total, true);
    let on = |dark, total| row(dark, total, true, Mode::Interval);
    let off = |dark, total| row(dark, total, false, Mode::Interval);
    let single = |dark, total| row(dark, total, true, Mode::Single);
    assert_eq!([on(6, 10), off(6, 10), single(6, 10)], ["6 of 10 are dark"; 3]);
    assert_eq!([on(0, 10), off(0, 10)], ["None is dark, so all take turns", "None is dark"]);
    assert_eq!(single(0, 10), "None is dark, so the one you chose stays up");
    assert_eq!([on(10, 10), on(0, 0)], ["All are dark", "No pictures yet"]);
    assert_eq!([on(1, 10), off(1, 10), single(1, 10)], ["1 of 10 is dark, so it stays up", "1 of 10 is dark", "1 of 10 is dark"]);
    assert_eq!([on(1, 1), on(0, 1)], ["It is dark", "It isn't dark, but it stays up"]);
}

async fn the_row_says_what_night_does(_: AsyncApp) {
    let row = |dark, on, night| DarkText::row(Mode::Sun, on, dark, 6, night);
    assert_eq!(
        [row(2, false, true), row(1, false, true), row(0, false, false)],
        ["2 of 6 lights are dark", "1 of 6 lights is dark", "No light is dark"]
    );
    assert_eq!(row(2, true, true), "2 of 6 lights are dark, Night stands in for the others");
    assert_eq!(row(1, true, true), "Only Night is dark, so dark mode shows it all day");
    assert_eq!(row(6, true, true), "All lights are dark");
    assert_eq!(row(1, true, false), "Night isn't dark, so dark mode changes nothing");
    assert_eq!(row(0, true, false), "No light is dark, so dark mode changes nothing");
    assert_eq!(DarkText::row(Mode::Sun, true, 0, 0, true), "No picture yet");
}

async fn the_centre_says_who_waits(_: AsyncApp) {
    assert_eq!(DarkText::waiting(4, 6, true), "4 bright ones wait\nuntil it is light again");
    assert_eq!(DarkText::waiting(1, 2, true), "1 bright one waits\nuntil it is light again");
    assert_eq!(DarkText::waiting(9, 1, true), "only one is dark,\nit stays up until then");
    assert_eq!(DarkText::waiting(4, 6, false), "while macOS is dark\n4 bright ones wait");
    assert_eq!(DarkText::waiting(9, 1, false), "while macOS is dark\nthe only dark one stays up");
    // It promises only what happens.
    assert_eq!(
        [DarkText::every(10, 10, true, false), DarkText::every(10, 6, true, false)],
        ["a new picture every", "a dark picture every"]
    );
    assert_eq!(DarkText::every(10, 1, true, false), "when it is light, a new one every");
    assert_eq!([DarkText::every(10, 1, true, true), DarkText::every(10, 6, true, true)], ["in light mode, every", "a dark picture every"]);
    // Only pointed at in light mode: they do take turns now.
    assert_eq!(DarkText::every(10, 1, false, false), "a new picture every");
    assert_eq!(DarkText::every(1, 1, true, false), "add another to change every");
}

async fn single_says_what_a_click_does(_: AsyncApp) {
    let line = |pointed, waiting: &Waiting| DarkText::single(pointed, Some("bright"), waiting, Some("Golden Pour"));
    let wait = || vec!["bright".to_owned(), "other".to_owned()];
    let light = Waiting { up: Some("bright".into()), ..Waiting::default() };
    let dark = Waiting { pictures: wait(), up: Some("dark".into()), is_now: true, ..Waiting::default() };
    let asked = Waiting { is_now: false, ..dark.clone() };
    let stays = "stays until you change it";
    assert_eq!([line(None, &light), line(Some("bright"), &light), line(Some("other"), &light)], [stays, stays, "click to use it"]);
    assert_eq!([line(None, &dark), line(Some("bright"), &dark)], ["until it is light, then Golden Pour", "shown when macOS is light"]);
    assert_eq!([line(Some("other"), &dark), line(Some("dark"), &dark)], ["click to use it when it is light", "click to use it"]);
    assert_eq!(line(None, &asked), "while macOS is dark");
}

/// The switch on, everything measured.
async fn begin(id: &str, mode: Option<Mode>, cx: AsyncApp) -> Desk {
    let desk = Desk::new(vec![laptop()], true, cx);
    desk.go(|model, cx| model.set_place(Some(frankfurt()), cx));
    desk.until_measured().await;
    dark_only(&desk, true, id);
    if let Some(mode) = mode {
        set_mode(&desk, mode, id);
    }
    desk
}

fn dark_only(desk: &Desk, on: bool, id: &str) {
    desk.go(|model, cx| model.set_dark_only(on, id, cx));
}

fn set_mode(desk: &Desk, mode: Mode, id: &str) {
    let collection = desk.collection(id);
    desk.go(|model, cx| model.set_mode_of(mode, &collection, None, cx));
}

fn waiting(desk: &Desk, id: &str, as_if: bool) -> Waiting {
    desk.read(|model| model.waiting(model.collection(id).unwrap(), as_if))
}

fn keep_up(desk: &Desk, id: &str) {
    desk.go(|model, cx| model.keep_up(id, GLASS, cx));
}

async fn those_wait_that_the_desktop_leaves_out(cx: AsyncApp) {
    let desk = begin(GLASS, None, cx).await;
    for id in [GLASS, POSTERS, HALO, PAPER] {
        dark_only(&desk, true, id);
        for mode in Mode::ALL {
            set_mode(&desk, mode, id);
            let stored = desk.collection(id);
            let (real, waiting) = (desk.read(|model| model.on_desktop(&stored)), waiting(&desk, id, false));
            assert!(waiting.is_now);
            match mode {
                Mode::Interval => {
                    let run: Vec<_> = stored.pictures.iter().filter(|id| !waiting.pictures.contains(id)).cloned().collect();
                    assert!(run == real.pictures && waiting.lights.is_empty());
                }
                Mode::Single => {
                    assert_eq!(waiting.up, real.single.clone().or(real.pictures.first().cloned()));
                    assert!(!waiting.pictures.contains(waiting.up.as_ref().unwrap()) && waiting.lights.is_empty());
                }
                Mode::Sun => {
                    let other: Vec<_> =
                        SunLight::ALL.into_iter().filter(|light| real.sun_slot(*light) != stored.sun_slot(*light)).collect();
                    assert!(waiting.lights == other && waiting.pictures.is_empty());
                }
            }
        }
    }
    assert_eq!(waiting(&desk, HALO, false).lights, [SunLight::Dawn, SunLight::Morning, SunLight::Noon, SunLight::Golden]);
}

async fn in_light_mode_nobody_waits_until_you_ask(cx: AsyncApp) {
    let desk = begin(GLASS, None, cx).await;
    desk.darken(false);
    assert_eq!(waiting(&desk, GLASS, false), Waiting { up: Some(EMBER.into()), ..Waiting::default() });
    let asked = waiting(&desk, GLASS, true);
    assert!(asked.pictures.len() == 8 && !asked.is_now);
    // The switch doesn't have to be on for that.
    dark_only(&desk, false, GLASS);
    assert_eq!(waiting(&desk, GLASS, true), asked);
    desk.darken(true);
    assert!(waiting(&desk, GLASS, false).pictures.is_empty());
}

async fn when_none_is_dark_nobody_waits(cx: AsyncApp) {
    let desk = begin(GLASS, None, cx).await;
    desk.go(|model, cx| {
        model.remove(EMBER, GLASS, cx);
        model.remove(LINED, GLASS, cx);
    });
    for mode in [Mode::Interval, Mode::Single] {
        set_mode(&desk, mode, GLASS);
        let waiting = waiting(&desk, GLASS, false);
        assert!(waiting.pictures.is_empty() && waiting.up.as_deref() == Some(GOLDEN));
    }
}

async fn nothing_is_called_bright_before_it_is_measured(cx: AsyncApp) {
    let fresh = Desk::new(vec![laptop()], true, cx.clone());
    assert!(waiting(&fresh, GLASS, true).pictures.is_empty() && waiting(&fresh, HALO, true).lights.is_empty());
    let desk = begin(GLASS, None, cx).await;
    let mut recipe = desk.read(|model| model.picture(EMBER).unwrap().recipe.clone());
    recipe.seed += 0.01;
    let made = desk.go(|model, cx| model.keep(&recipe, Some("New"), Some(GLASS), cx));
    let waiting = waiting(&desk, GLASS, false);
    assert!(!waiting.pictures.contains(&made.id) && waiting.pictures.len() == 8);
}

async fn your_word_on_a_picture_shows(cx: AsyncApp) {
    let desk = begin(GLASS, None, cx).await;
    desk.go(|model, cx| model.set_counts_as_dark(Some(true), SKY, cx));
    assert!(!waiting(&desk, GLASS, false).pictures.iter().any(|id| id == SKY));
    // The menu still says what was measured.
    let dark = |id: &str| desk.read(|model| model.measured_dark(model.picture(id).unwrap()));
    desk.until(|model| model.measured_dark(model.picture(SKY).unwrap()).is_some()).await;
    assert_eq!((dark(SKY), dark(EMBER)), (Some(false), Some(true)));
}

async fn a_bright_picture_is_saved_and_the_notice_says_when(cx: AsyncApp) {
    let desk = begin(GLASS, Some(Mode::Single), cx).await;
    desk.set(shows(GLASS), None);
    keep_up(&desk, GOLDEN);
    let stored = desk.folder.all_collections().into_iter().find(|collection| collection.id == GLASS).unwrap();
    assert_eq!(stored.single.as_deref(), Some(GOLDEN));
    assert_eq!(desk.notice().as_deref(), Some("Golden Pour shows when macOS is light. Until then Lined Drops stays up."));
    assert_eq!(desk.up(), LINED);
    desk.darken(false);
    assert_eq!(desk.up(), GOLDEN);
}

async fn what_isnt_on_the_desktop_doesnt_stay_up(cx: AsyncApp) {
    let desk = begin(GLASS, Some(Mode::Single), cx).await;
    keep_up(&desk, GOLDEN);
    assert_eq!(desk.notice().as_deref(), Some("Golden Pour shows when macOS is light, Lined Drops while it is dark."));
}

async fn nothing_waits_when_it_shows_at_once(cx: AsyncApp) {
    let desk = begin(GLASS, Some(Mode::Single), cx).await;
    let shows_at_once = |id: &str| {
        keep_up(&desk, id);
        assert!(desk.notice().unwrap().starts_with("Glass Works shows ") && desk.collection(GLASS).single.as_deref() == Some(id));
    };
    shows_at_once(LINED);
    dark_only(&desk, false, GLASS);
    shows_at_once(GOLDEN);
    dark_only(&desk, true, GLASS);
    desk.darken(false);
    shows_at_once(SKY);
}

async fn a_picture_that_was_just_made_gets_its_notice_once_it_is_measured(cx: AsyncApp) {
    let desk = begin(GLASS, Some(Mode::Single), cx).await;
    let mut recipe = desk.read(|model| model.picture(GOLDEN).unwrap().recipe.clone());
    recipe.seed += 0.01;
    let made = desk.go(|model, cx| model.keep(&recipe, Some("New"), None, cx));
    keep_up(&desk, &made.id);
    let glass = desk.collection(GLASS);
    assert!(
        desk.notice().as_deref() == Some("Glass Works shows New")
            && glass.single.as_ref() == Some(&made.id)
            && glass.pictures.contains(&made.id)
    );
    desk.until(|model| model.notice().unwrap().text.starts_with("New shows when macOS is light")).await;
}

async fn keeping_only_one_up_leaves_the_others_in_the_collection(cx: AsyncApp) {
    let desk = begin(GLASS, None, cx).await;
    let before = desk.collection(GLASS);
    keep_up(&desk, GOLDEN);
    let after = desk.collection(GLASS);
    assert!(after.mode == Mode::Single && after.pictures == before.pictures && after.dark_only && desk.notice().is_some());
}

async fn a_copy_loses_nothing(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], true, cx);
    dark_only(&desk, true, GLASS);
    desk.delete(GOLDEN);
    let glass = desk.collection(GLASS);
    let copy = desk.go(|model, cx| model.duplicate(&glass, cx));
    let usable = |id: &str| desk.read(|model| model.usable(model.collection(id).unwrap())).pictures;
    assert!(copy.dark_only && !usable(&copy.id).iter().any(|id| id == GOLDEN));
    desk.undo();
    assert_eq!(usable(&copy.id), glass.pictures);
    assert!(glass.pictures.iter().any(|id| id == GOLDEN));
    assert!(desk.read(|model| model.slot_is_dark(&PictureSlot::new("gone"))).is_none());
}
