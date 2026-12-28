//! The words for what is on, the film of a day or a round, and the bar.

use freshcoat_kit::{
    Date, DesktopState, DesktopStatus, DesktopStatusDisplay, DisplayInfo, IntervalSetup, Mode, PictureSlot, PixelSize, Rect, Running,
    Schedule, Showing, SunLight, SunSetup, WallpaperCollection,
};
use freshcoat_model::{AccentText, BarText, Film, FilmTile, HomeText, ScreenText};
use freshcoat_render::MacAccent;
use gpui::AsyncApp;
use jiff::{civil, tz::TimeZone};

use crate::{desk::*, tests};

tests![
    the_line_under_the_title,
    moments_far_away_say_their_day,
    under_a_small_picture_the_day_is_short,
    the_line_under_a_word,
    a_slices_rhythm,
    where_a_picture_is_from,
    an_interval_shows_when_each_comes,
    choosing_a_tile_shows_it,
    pictures_that_were_on_have_no_time_in_random_order,
    daily_pictures_come_in_the_morning_when_the_clocks_change_too,
    a_rhythm_out_of_range_does_no_harm,
    a_night_after_midnight_still_comes,
    before_the_clocks_change_a_moment_a_day_away_says_so,
    a_light_can_be_chosen,
    before_dawn_the_strip_is_still_yesterday,
    a_round_says_until_when,
    an_accent_that_follows_isnt_suggested,
    an_accent_comes_by_itself_only_from_the_main_display,
    the_sun_says_its_light,
    one_picture_stays_until_you_change_it,
    a_round_of_one,
    nothing_set,
    a_focus_in_a_document_changes_nothing,
    each_display_its_own,
    setting_the_free_display_leaves_the_other_one_alone,
    a_display_with_nothing_set_says_so,
    a_problem_comes_before_the_time,
    dark_mode_says_what_it_does,
    what_comes_next_really_comes_next,
    other_pictures_of_a_single_collection,
];

fn zone() -> TimeZone {
    TimeZone::get("Europe/Berlin").unwrap()
}

fn at(day: i8, hour: i8, minute: i8) -> Date {
    zone().to_timestamp(civil::date(2026, 12, day).at(hour, minute, 0, 0)).unwrap()
}

fn schedule() -> Schedule {
    Schedule::new(frankfurt(), zone())
}

async fn the_line_under_the_title(_: AsyncApp) {
    let text = HomeText::new(zone());
    assert_eq!(text.sun(SunLight::Sunset, at(23, 17, 35), now()), "Sunset until 17:35, then Night");
    assert_eq!(text.sun(SunLight::Night, at(24, 7, 46), now()), "Night until tomorrow 07:46, then Dawn");
    assert_eq!(text.interval(Some(at(23, 18, 27)), Some("Quiet Sun"), now()), "Until 18:27, then Quiet Sun");
    assert_eq!(text.interval(None, None, now()), "Stays until you add another picture");
    assert_eq!(HomeText::skip(Some("Night")), "Skip to Night");
    assert_eq!(HomeText::skip(Some("A very long name of a picture")), "Skip to A very long name of a…");
}

async fn moments_far_away_say_their_day(_: AsyncApp) {
    let moment = |date| HomeText::new(zone()).moment(date, now());
    assert_eq!(moment(at(24, 0, 30)), "00:30");
    assert_eq!(moment(at(24, 9, 0)), "tomorrow 09:00");
    assert_eq!(moment(at(24, 18, 0)), "tomorrow 18:00");
    assert_eq!(moment(at(25, 9, 0)), "Friday 09:00");
    assert_eq!(moment(at(30, 9, 0)), "30 December 09:00");
}

async fn under_a_small_picture_the_day_is_short(_: AsyncApp) {
    let brief = |date| HomeText::new(zone()).brief(date, now());
    assert_eq!([brief(at(23, 18, 0)), brief(at(24, 9, 0)), brief(at(24, 16, 0))], ["18:00", "09:00", "16:00"]);
    // The same hour as now is another day.
    assert_eq!([brief(at(24, 18, 0)), brief(at(29, 9, 0)), brief(at(30, 9, 0))], ["Thu 18:00", "Tue 09:00", "30 Dec"]);
}

async fn the_line_under_a_word(_: AsyncApp) {
    let screens = |count: usize, separate: bool, is_set: bool| {
        let one = |at: usize| DisplayInfo { id: at.to_string(), is_main: at == 0, ..laptop() };
        HomeText::screens(&(0..count).map(one).collect::<Vec<_>>(), separate, is_set)
    };
    assert_eq!(HomeText::library(11, 78), "11 collections, 78 pictures");
    assert_eq!(HomeText::library(1, 1), "1 collection, 1 picture");
    assert_eq!(HomeText::library(0, 12), "None yet");
    assert_eq!(HomeText::studio(Some("Ember Pour"), false), "Pictures are made of layers. This is Ember Pour.");
    assert_eq!(HomeText::studio(None, false), "Pictures are made of layers. Change every one.");
    assert_eq!(HomeText::studio(Some("Lone Tree"), true), "Pictures are made of layers. Try one on Lone Tree.");
    assert_eq!(screens(0, false, true), "No screen connected");
    assert_eq!(screens(1, false, true), "MacBook Pro, 3456 × 2234");
    assert_eq!(screens(2, false, true), "Two screens, the same on both");
    assert_eq!(screens(2, true, true), "Two screens, one each");
    assert_eq!(screens(3, false, true), "Three screens, the same on all");
    assert_eq!(screens(2, false, false), "Two screens, nothing set yet");
}

async fn a_slices_rhythm(_: AsyncApp) {
    let mut set = WallpaperCollection { mode: Mode::Sun, ..WallpaperCollection::new("Test", ["a".to_owned()]) };
    assert_eq!(HomeText::rhythm(&set, 1), "with the sun");
    set.mode = Mode::Interval;
    set.interval = IntervalSetup::new(120);
    assert_eq!([HomeText::rhythm(&set, 14), HomeText::rhythm(&set, 1)], ["14, every 2 h", "one picture"]);
    assert_eq!(HomeText::rhythm(&set, 0), "no pictures yet");
    set.mode = Mode::Single;
    assert_eq!(HomeText::rhythm(&set, 7), "one of 7");
}

async fn where_a_picture_is_from(_: AsyncApp) {
    assert_eq!(HomeText::from(Some("Glass Works"), None, "until 18:27"), "from Glass Works, until 18:27");
    assert_eq!(HomeText::from(Some("Posters"), Some("MacBook Pro"), "until 09:00"), "from Posters on MacBook Pro, until 09:00");
    assert_eq!(HomeText::from(None, Some("MacBook Pro"), "until you change it"), "on MacBook Pro, until you change it");
    assert_eq!(HomeText::from(None, None, "until you change it"), "until you change it");
}

fn four() -> WallpaperCollection {
    let pictures = ["a", "b", "c", "d"].map(str::to_owned);
    WallpaperCollection {
        id: "c".into(),
        interval: IntervalSetup::new(120),
        mode: Mode::Interval,
        ..WallpaperCollection::new("Test", pictures)
    }
}

fn running(offset: i64) -> Running {
    Running { offset, ..Running::new(shows("c"), now()) }
}

fn tiles(collection: &WallpaperCollection, running: &Running) -> Vec<FilmTile> {
    let schedule = schedule();
    let shown = schedule.now(running, Some(collection), now(), None).unwrap();
    let film = Film { collection, running, shown: &shown, now: now(), schedule: &schedule };
    if collection.mode == Mode::Sun { film.sun() } else { film.interval(&|id| id.to_owned()) }
}

fn times(tiles: &[FilmTile]) -> Vec<Option<&str>> {
    tiles.iter().map(|tile| tile.time.as_deref()).collect()
}

async fn an_interval_shows_when_each_comes(_: AsyncApp) {
    let tiles = tiles(&four(), &running(1));
    assert_eq!(times(&tiles), [Some("22:27"), Some("now"), Some("18:27"), Some("20:27")]);
    assert_eq!(tiles.iter().map(|tile| tile.is_current).collect::<Vec<_>>(), [false, true, false, false]);
}

async fn choosing_a_tile_shows_it(_: AsyncApp) {
    for random in [false, true] {
        let mut collection = four();
        collection.interval.random = random;
        for tile in tiles(&collection, &running(6)) {
            let shown = schedule().now(&tile.run.unwrap(), Some(&collection), now(), None);
            assert_eq!(shown.unwrap().slot, tile.slot);
        }
    }
}

async fn pictures_that_were_on_have_no_time_in_random_order(_: AsyncApp) {
    let mut collection = four();
    collection.interval.random = true;
    assert_eq!(times(&tiles(&collection, &running(2))), [None, None, Some("now"), Some("18:27")]);
}

async fn daily_pictures_come_in_the_morning_when_the_clocks_change_too(_: AsyncApp) {
    let (schedule, name) = (schedule(), |id: &str| id.to_owned());
    let local = |day: i8, hour: i8| zone().to_timestamp(civil::date(2026, 3, day).at(hour, 0, 0, 0)).unwrap();
    // 2000 minutes change once a day, too.
    for minutes in [1440, 2000] {
        let collection = WallpaperCollection { interval: IntervalSetup::new(minutes), ..four() };
        let (running, now) = (Running::new(shows("c"), local(26, 12)), local(28, 7));
        let shown = schedule.now(&running, Some(&collection), now, None).unwrap();
        let film = Film { collection: &collection, running: &running, shown: &shown, now, schedule: &schedule };
        assert_eq!(times(&film.interval(&name)), [Some("Monday 09:00"), Some("now"), Some("09:00"), Some("tomorrow 09:00")]);
        assert_eq!(times(&film.interval_next(&name)), [Some("09:00"), Some("Sun 09:00"), Some("Mon 09:00")]);
    }
}

async fn a_rhythm_out_of_range_does_no_harm(_: AsyncApp) {
    let (schedule, name) = (schedule(), |id: &str| id.to_owned());
    for minutes in [i64::MIN, -100, i64::MAX] {
        for offset in [i64::MIN, i64::MAX] {
            let interval = IntervalSetup { minutes, random: false, day_start: i64::MIN };
            let (collection, running) = (WallpaperCollection { interval, ..four() }, running(offset));
            let shown = schedule.now(&running, Some(&collection), now(), None).unwrap();
            let film = Film { collection: &collection, running: &running, shown: &shown, now: now(), schedule: &schedule };
            film.interval(&name);
            film.interval_next(&name);
        }
    }
}

/// Reykjavik in June: the sun sets after midnight.
async fn a_night_after_midnight_still_comes(_: AsyncApp) {
    let zone = TimeZone::get("Atlantic/Reykjavik").unwrap();
    let schedule = Schedule::new(freshcoat_kit::Place::new("Reykjavik", 64.15, -21.85), zone.clone());
    let collection = WallpaperCollection { mode: Mode::Sun, ..four() };
    let now = zone.to_timestamp(civil::date(2026, 6, 20).at(23, 58, 0, 0)).unwrap();
    let running = Running::new(shows("c"), now);
    let shown = schedule.now(&running, Some(&collection), now, None).unwrap();
    let film = Film { collection: &collection, running: &running, shown: &shown, now, schedule: &schedule };
    assert_eq!(shown.slot.light, Some(SunLight::Sunset));
    let next: Vec<_> = film.sun_next().into_iter().map(|tile| tile.title).collect();
    assert_eq!(next, ["Night", "Dawn", "Morning", "Noon", "Golden hour"]);
}

async fn before_the_clocks_change_a_moment_a_day_away_says_so(_: AsyncApp) {
    let local = |day: i8, hour: i8, minute: i8| zone().to_timestamp(civil::date(2026, 3, day).at(hour, minute, 0, 0)).unwrap();
    let (now, text) = (local(28, 10, 0), HomeText::new(zone()));
    assert_eq!(text.moment(local(28, 23, 30), now), "23:30");
    // By the clock that is over already.
    assert_eq!(text.moment(local(29, 9, 30), now), "tomorrow 09:30");
    assert_eq!(text.moment(local(29, 10, 30), now), "tomorrow 10:30");
    assert_eq!(ScreenText::time(local(29, 10, 30), now, &zone()), "tomorrow at 10:30");
    assert_eq!(ScreenText::time(local(30, 9, 0), now, &zone()), "on Monday at 09:00");
}

async fn a_light_can_be_chosen(_: AsyncApp) {
    let collection = WallpaperCollection { mode: Mode::Sun, ..four() };
    let film = tiles(&collection, &running(0));
    let current = |tiles: &[FilmTile]| tiles.iter().find(|tile| tile.is_current).unwrap().id.clone();
    assert_eq!(current(&film), "Sunset");
    for tile in film {
        let run = tile.run.unwrap();
        assert_eq!(schedule().now(&run, Some(&collection), now(), None).unwrap().slot, tile.slot);
        assert_eq!(current(&tiles(&collection, &run)), tile.id);
    }
}

async fn before_dawn_the_strip_is_still_yesterday(_: AsyncApp) {
    let night = at(24, 3, 0);
    let day = Film::day(&SunSetup::default(), night, &schedule());
    assert!(day[5].light == SunLight::Night && day[5].start < night && night < day[5].end);
}

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop()], false, cx)
}

fn bar(desk: &Desk) -> BarText {
    desk.read(|model| model.bar_text(&model.on_now()))
}

fn says(desk: &Desk) -> [String; 2] {
    let bar = bar(desk);
    [bar.title, bar.line]
}

fn until(desk: &Desk) -> String {
    HomeText::new(zone()).clock(desk.read(|model| model.showing(None)).unwrap().until.unwrap())
}

fn up_next(desk: &Desk) -> Vec<FilmTile> {
    desk.read(|model| model.up_next(&model.on_now()))
}

fn skip_target(desk: &Desk) -> Option<String> {
    desk.read(|model| model.skip_target(&model.on_now()))
}

/// Nothing set, as on a new Mac with a place.
fn unset(desk: &Desk) {
    let place = Some(desk.read(|model| model.place().clone()));
    desk.folder.save_state(&DesktopState { place, ..DesktopState::default() }).unwrap();
    desk.go(|model, cx| model.refresh(cx));
}

fn add_display(desk: &Desk) {
    desk.displays.borrow_mut().push(DisplayInfo::new("b", "Studio Display", PixelSize::new(5120, 2880), Rect::ZERO));
    desk.go(|model, cx| model.refresh(cx));
}

async fn a_round_says_until_when(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(GLASS), None);
    assert_eq!(says(&desk), ["Ember Pour".to_owned(), format!("from Glass Works, until {}", until(&desk))]);
    desk.go(|model, cx| model.skip(None, cx));
    assert_eq!(says(&desk), ["Golden Pour".to_owned(), format!("from Glass Works, until {}", until(&desk))]);
}

async fn an_accent_that_follows_isnt_suggested(cx: AsyncApp) {
    let desk = desk(cx);
    let fitting = |id: &str| desk.read(|model| model.accent_fitting(&PictureSlot::new(id)));
    desk.until(|model| [EMBER, BLUE].iter().all(|id| model.accent_fitting(&PictureSlot::new(*id)).is_some())).await;
    assert_eq!((fitting(EMBER), fitting(BLUE)), (Some(MacAccent::Red), Some(MacAccent::Blue)));
    let suggested = || desk.read(|model| model.accent_suggestion());
    // This Mac's is blue.
    desk.set(Showing::Picture(BLUE.into()), None);
    assert_eq!(suggested(), None);
    desk.set(Showing::Picture(EMBER.into()), None);
    assert_eq!(suggested(), Some(MacAccent::Red));
    desk.go(|model, cx| model.set_accent_follows(true, cx));
    assert_eq!(suggested(), None);
    desk.go(|model, cx| model.set_accent_follows(false, cx));
    assert_eq!(suggested(), Some(MacAccent::Red));
    // Away for this picture, also after a relaunch.
    desk.go(|model, cx| model.dismiss_accent(cx));
    assert_eq!(suggested(), None);
    assert!(std::fs::read_to_string(desk.folder.root.join("settings.json")).unwrap().contains(EMBER));
}

async fn an_accent_comes_by_itself_only_from_the_main_display(cx: AsyncApp) {
    let desk = desk(cx);
    let comes = |chosen: MacAccent, current: MacAccent, id: &str| {
        desk.accent.set(Some(current));
        desk.go(|model, cx| model.refresh(cx));
        desk.read(|model| AccentText::comes_by_itself(Some(chosen), Some(MacAccent::Red), id, model))
    };
    let (red, blue) = (MacAccent::Red, MacAccent::Blue);
    add_display(&desk);
    desk.set(shows(GLASS), None);
    assert!(!comes(red, red, GLASS));
    desk.go(|model, cx| model.set_accent_follows(true, cx));
    desk.set(shows(POSTERS), Some("b"));
    assert!(comes(red, red, GLASS) && !comes(MacAccent::Pink, red, GLASS));
    // The engine is still on its way.
    assert!(comes(red, blue, GLASS));
    // You picked blue for the picture that is up, so there is a button back.
    let up = DesktopStatusDisplay { slot: desk.read(|model| model.showing(None)).map(|now| now.slot), ..Default::default() };
    desk.folder.save_status(&DesktopStatus::new([("a".to_owned(), up)].into(), now())).unwrap();
    assert!(!comes(red, blue, GLASS) && !comes(red, blue, POSTERS) && comes(red, blue, HALO));
}

async fn the_sun_says_its_light(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(HALO), None);
    let light = desk.read(|model| model.schedule().light(&model.collection(HALO).unwrap().sun, model.now()));
    let clock = HomeText::new(zone()).clock(light.end);
    assert_eq!(says(&desk), [light.light.title().to_owned(), format!("from Slow Halo, until {clock}")]);
    desk.go(|model, cx| model.skip(None, cx));
    let [title, line] = says(&desk);
    assert!(title == light.light.next().title() && line.starts_with("from Slow Halo, until "));
}

async fn one_picture_stays_until_you_change_it(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(Showing::Picture(EMBER.into()), None);
    assert_eq!(says(&desk), ["Ember Pour", "until you change it"]);
    assert!(up_next(&desk).is_empty() && skip_target(&desk).is_none());
    desk.set(shows(POSTERS), None);
    desk.go(|model, cx| model.set_mode(Mode::Single, None, cx));
    assert_eq!(says(&desk)[1], "from Posters, until you change it");
}

async fn a_round_of_one(cx: AsyncApp) {
    let desk = desk(cx);
    let one = desk.go(|model, cx| model.new_collection("One", vec![EMBER.into()], Mode::Interval, cx));
    desk.set(shows(&one.id), None);
    assert_eq!(says(&desk), ["Ember Pour", "from One, the only picture in it"]);
    desk.go(|model, cx| model.remove(EMBER, &one.id, cx));
    assert_eq!(says(&desk), ["One", "No pictures in it yet"]);
    assert!(desk.read(|model| model.on_now()).now.is_none() && up_next(&desk).is_empty());
}

async fn nothing_set(cx: AsyncApp) {
    let desk = desk(cx);
    unset(&desk);
    let on = || desk.read(|model| model.on_now());
    assert!(!on().is_set && on().showing == Some(shows(&desk.read(|model| model.collections()[0].id.clone()))));
    assert_eq!(says(&desk), ["Nothing set yet", "Freshcoat leaves your desktop alone until you do."]);
    assert!(up_next(&desk).is_empty() && skip_target(&desk).is_none());
    let all: Vec<_> = desk.read(|model| model.collections().iter().map(|collection| collection.id.clone()).collect());
    desk.go(|model, cx| all.iter().for_each(|id| model.delete_collection(id, cx)));
    assert!(on().showing.is_none() && says(&desk)[0] == "Nothing set yet");
}

/// Focus pictures travel in the documents and do nothing.
async fn a_focus_in_a_document_changes_nothing(cx: AsyncApp) {
    let desk = desk(cx);
    let mut collection = desk.collection(GLASS);
    collection.focus = vec![sleep("starter-bone-cloth")];
    desk.save(&collection);
    desk.set(shows(GLASS), None);
    let status = DesktopStatus { focus: Some("sleep".into()), can_read_focus: true, ..DesktopStatus::new(Default::default(), now()) };
    desk.folder.save_status(&status).unwrap();
    desk.go(|model, cx| model.refresh(cx));
    assert_eq!(says(&desk)[0], "Ember Pour");
    assert_eq!(desk.collection(GLASS).focus, collection.focus);
}

async fn each_display_its_own(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(GLASS), None);
    add_display(&desk);
    assert!(says(&desk)[1].starts_with("from Glass Works, until"));
    desk.set(shows(POSTERS), Some("b"));
    assert!(desk.read(|model| model.state().separate) && says(&desk)[1].starts_with("from Glass Works on MacBook Pro, until "));
    desk.set(Showing::Picture(EMBER.into()), Some("a"));
    assert_eq!(says(&desk), ["Ember Pour", "on MacBook Pro, until you change it"]);
}

async fn setting_the_free_display_leaves_the_other_one_alone(cx: AsyncApp) {
    let desk = desk(cx);
    let on = |display: &str| desk.read(|model| model.running(Some(display)).map(|running| running.showing.clone()));
    add_display(&desk);
    unset(&desk);
    desk.set(shows(POSTERS), Some("b"));
    let home = desk.read(|model| model.on_now());
    assert!(!home.is_set);
    assert_eq!(says(&desk), ["Nothing set on MacBook Pro yet", "Freshcoat leaves it alone until you do."]);
    desk.go(|model, cx| model.set_home(home.showing.clone().unwrap(), cx));
    assert_eq!((on("a"), on("b")), (home.showing, Some(shows(POSTERS))));
    desk.go(|model, cx| {
        model.set_separate(false, cx);
        model.set_home(Showing::Picture(EMBER.into()), cx);
    });
    assert!(on("b") == Some(Showing::Picture(EMBER.into())) && !desk.read(|model| model.state().separate));
}

async fn a_display_with_nothing_set_says_so(cx: AsyncApp) {
    let desk = desk(cx);
    let shown = || desk.read(|model| HomeText::shown(&ScreenText::new("a", model), model.running(Some("a")).is_some()).to_owned());
    desk.set(shows(GLASS), None);
    assert_eq!(shown(), "Glass Works");
    unset(&desk);
    assert_eq!(shown(), "Not set yet");
}

async fn a_problem_comes_before_the_time(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(GLASS), None);
    let said = "macOS didn't take the picture";
    let display = DesktopStatusDisplay { problem: Some(said.into()), ..Default::default() };
    desk.folder.save_status(&DesktopStatus::new([("a".to_owned(), display)].into(), now())).unwrap();
    desk.go(|model, cx| model.refresh(cx));
    assert_eq!(bar(&desk), BarText { title: "Ember Pour".into(), line: said.into(), is_problem: true });
}

async fn dark_mode_says_what_it_does(cx: AsyncApp) {
    // Noon, a light that is too bright: the night takes its place.
    let desk = Desk::at(at(23, 12, 30), vec![laptop()], false, None, cx);
    desk.until_measured().await;
    desk.darken(true);
    desk.set(shows(HALO), None);
    let (light, is_dark) = desk.read(|model| {
        let halo = model.collection(HALO).unwrap();
        let light = model.schedule().light(&halo.sun, model.now()).light;
        (light, model.slot_is_dark(&halo.sun_slot(light).unwrap()))
    });
    assert!(says(&desk)[0] == light.title() && is_dark == Some(false));
    desk.go(|model, cx| model.set_dark_only(true, HALO, cx));
    assert_eq!(says(&desk), ["Night".to_owned(), format!("from Slow Halo, in place of {}", light.title())]);
    // The one picture that stays is bright: a dark one stands in.
    desk.go(|model, cx| model.set_dark_only(true, GLASS, cx));
    desk.set(shows(GLASS), None);
    desk.go(|model, cx| model.set_mode(Mode::Single, None, cx));
    desk.save(&WallpaperCollection { single: Some(GOLDEN.into()), ..desk.collection(GLASS) });
    let [title, line] = says(&desk);
    assert!(title != "Golden Pour" && line == "from Glass Works, while macOS is dark");
    assert!(up_next(&desk).iter().all(|tile| desk.read(|model| model.slot_is_dark(&tile.slot)) == Some(true)));
}

async fn what_comes_next_really_comes_next(cx: AsyncApp) {
    let desk = desk(cx);
    for id in [GLASS, HALO] {
        desk.set(shows(id), None);
        let (on, next) = (desk.read(|model| model.on_now()).now.unwrap(), up_next(&desk));
        assert!(next.len() >= 5 && Some(&next[0].slot) == on.next.as_ref());
        assert!(next.iter().all(|tile| tile.slot != on.slot));
        let mut ids: Vec<_> = next.iter().map(|tile| &tile.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), next.len());
        for tile in next {
            desk.go(|model, cx| model.run(tile.run.clone().unwrap(), None, cx));
            assert_eq!(desk.read(|model| model.showing(None)).unwrap().slot, tile.slot);
        }
    }
}

async fn other_pictures_of_a_single_collection(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(shows(POSTERS), None);
    desk.go(|model, cx| model.set_mode(Mode::Single, None, cx));
    let next = up_next(&desk);
    assert!(next.len() == desk.collection(POSTERS).pictures.len() - 1 && next.iter().all(|tile| tile.time.is_none()));
    let last = next.last().unwrap().slot.picture.clone();
    desk.go(|model, cx| model.choose(&last, &model.on_now(), cx));
    assert_eq!(desk.up(), last);
}
