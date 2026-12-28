//! The parts that decide something, each by itself.

use freshcoat_motion::FilmError;

use super::{
    memo::{Choice, Left},
    studio::Job,
    watch::Budget,
    *,
};
use crate::testing::scratch;

fn report(revision: u16, surfaces: u8) -> Report {
    Report { revision, surfaces, layout: 1, ..Report::default() }
}

fn seen(now: f64, process: Option<i32>, report: Report) -> Seen {
    Seen { now, date: now, is_awake: true, is_visible: true, process, report, revision: 7 }
}

/// Looks every second for a while, and says what was done and when.
fn look(watch: &mut Watch, seconds: std::ops::Range<u32>, at: impl Fn(f64) -> Seen) -> Vec<(u32, Act)> {
    seconds.map(|second| (second, watch.look(at(f64::from(second))).0)).filter(|(_, act)| *act != Act::Nothing).collect()
}

fn worked(watch: &mut Watch) {
    assert_eq!(look(watch, 0..5, |now| seen(now, Some(1), report(7, 2))), []);
    assert_eq!(watch.up(), Up::Yes { playing: false });
}

// The watch

#[test]
fn a_report_is_read_as_the_extension_packs_it() {
    let bits = 0xfffe | 2 << 16 | 1 << 24 | 4 << 32 | 1 << 40;
    assert_eq!(Report::read(bits), Report { revision: 0xfffe, surfaces: 2, playing: 1, problem: 4, layout: 1 });
    assert!(Report::read(bits).has_broken_film() && !Report::read(4 << 32).has_broken_film());
}

#[test]
fn the_agent_is_ended_less_and_less_often_and_then_never() {
    let mut budget = Budget::default();
    let mut ends = Vec::new();
    for second in 0..10_000 {
        if budget.allows(f64::from(second)) {
            budget.spend(f64::from(second), 0.0);
            ends.push(second);
        }
    }
    assert_eq!(ends, [0, 30, 150, 630]);
    assert!(budget.is_spent());
}

#[test]
fn a_process_that_is_gone_is_missed_after_eight_seconds() {
    let mut watch = Watch::new(true);
    worked(&mut watch);
    let gone = look(&mut watch, 5..20, |now| seen(now, None, report(7, 2)));
    assert_eq!(gone, [(13, Act::Revive { reason: "the extension's process is gone", extension_too: false })]);
    // It comes back by itself most of the time: nobody has to see that.
    let mut watch = Watch::new(true);
    worked(&mut watch);
    assert_eq!(look(&mut watch, 5..10, |now| seen(now, None, report(7, 2))), []);
    assert_eq!(watch.up(), Up::Yes { playing: false });
    assert_eq!(look(&mut watch, 10..100, |now| seen(now, Some(2), report(7, 2))), []);
    assert_eq!(watch.up(), Up::Yes { playing: false });
}

#[test]
fn what_a_dead_process_said_isnt_believed() {
    // Its last word, problem and all, is still there when the next one starts.
    let old = Report { problem: 1, ..report(7, 0) };
    let mut watch = Watch::new(false);
    assert_eq!(look(&mut watch, 0..3, |now| seen(now, Some(1), old)), []);
    assert_eq!(watch.up(), Up::Waiting);
    assert_eq!(look(&mut watch, 3..30, |now| seen(now, Some(1), report(7, 1))), []);
    assert_eq!(watch.up(), Up::Yes { playing: false });
}

#[test]
fn surfaces_let_go_after_a_quiet_while_are_no_trouble() {
    let mut watch = Watch::new(true);
    worked(&mut watch);
    assert_eq!(look(&mut watch, 5..2000, |now| seen(now, Some(1), report(7, 0))), []);
    assert_eq!(watch.up(), Up::Yes { playing: false });
    // Never having had any is.
    let mut watch = Watch::new(true);
    let acts = look(&mut watch, 0..40, |now| seen(now, Some(1), report(7, 0)));
    assert_eq!(acts, [(28, Act::Revive { reason: "the extension runs but shows nothing", extension_too: true })]);
}

#[test]
fn surfaces_that_are_gone_for_a_reason_are_trouble() {
    let mut watch = Watch::new(true);
    worked(&mut watch);
    let broken = Report { problem: 5, ..report(7, 0) };
    let acts = look(&mut watch, 5..40, |now| seen(now, Some(1), broken));
    assert_eq!(acts, [(30, Act::Revive { reason: "the extension runs but shows nothing", extension_too: true })]);
    assert_eq!(watch.up(), Up::Late);
    // Started again it still can't.
    watch.restart(40.0, true);
    let acts = look(&mut watch, 40..70, |now| seen(now, Some(2), broken));
    assert_eq!(acts.first(), Some(&(68, Act::GiveUp { reason: "the extension reports a problem and shows nothing" })));
}

#[test]
fn a_scene_isnt_acknowledged_without_surfaces_and_that_is_no_trouble() {
    let mut watch = Watch::new(true);
    worked(&mut watch);
    let next = |now, report| Seen { revision: 8, ..seen(now, Some(1), report) };
    assert_eq!(look(&mut watch, 5..2000, |now| next(now, report(7, 0))), []);
    assert_eq!(watch.up(), Up::Yes { playing: false });
    // From the moment it has some again it gets its time to say so.
    assert_eq!(look(&mut watch, 2000..2004, |now| next(now, report(7, 1))), []);
    assert_eq!(look(&mut watch, 2004..3000, |now| next(now, report(8, 1))), []);
    assert_eq!(watch.up(), Up::Yes { playing: false });
}

#[test]
fn what_was_missing_before_a_sleep_gets_its_time_again() {
    let mut watch = Watch::new(true);
    worked(&mut watch);
    (0..4).for_each(|_| watch.budget.spend(0.0, -20_000.0));
    assert_eq!(look(&mut watch, 5..12, |now| seen(now, None, report(7, 2))), []);
    watch.has_slept();
    let acts = look(&mut watch, 12..25, |now| seen(now, None, report(7, 2)));
    assert_eq!(acts, [(20, Act::Revive { reason: "the extension's process is gone", extension_too: false })]);
}

#[test]
fn behind_full_screen_apps_and_asleep_nothing_counts() {
    let mut watch = Watch::new(true);
    worked(&mut watch);
    assert_eq!(look(&mut watch, 5..1000, |now| Seen { is_visible: false, ..seen(now, None, report(7, 0)) }), []);
    assert_eq!(look(&mut watch, 1000..2000, |now| Seen { is_awake: false, ..seen(now, None, report(7, 0)) }), []);
    // From the first look after that it has its eight seconds.
    assert_eq!(look(&mut watch, 2000..2010, |now| seen(now, None, report(7, 0))).first().map(|(at, _)| *at), Some(2008));
}

#[test]
fn a_version_that_says_it_differently_only_has_to_run() {
    let mut watch = Watch::new(false);
    let other = Report { layout: 2, problem: 4, ..report(3, 0) };
    assert_eq!(look(&mut watch, 0..500, |now| seen(now, Some(1), other)), []);
    assert_eq!(watch.up(), Up::Yes { playing: false });
}

#[test]
fn four_hours_and_ten_quiet_minutes_earn_new_tries() {
    let mut watch = Watch::new(true);
    (0..4).for_each(|_| watch.budget.spend(0.0, 0.0));
    let good = |now| seen(now, Some(1), report(7, 1));
    look(&mut watch, 0..14_000, good);
    assert!(watch.budget.is_spent());
    look(&mut watch, 14_000..14_500, good);
    assert!(!watch.budget.is_spent());
    (0..4).for_each(|_| watch.budget.spend(0.0, -20_000.0));
    look(&mut watch, 14_500..14_510, |now| seen(now, None, report(7, 1)));
    look(&mut watch, 14_510..15_100, good);
    assert!(watch.budget.is_spent());
}

#[test]
fn a_loop_that_cant_be_played_is_said_again_and_then_looked_at() {
    let mut watch = Watch::new(true);
    worked(&mut watch);
    // With the right revision: the picture is up, only it doesn't move.
    let broken = Report { problem: 4, ..report(7, 2) };
    assert_eq!(look(&mut watch, 5..500, |now| seen(now, Some(1), broken)), [(10, Act::Post), (15, Act::LookAtFilms)]);
    assert_eq!(watch.up(), Up::Yes { playing: false });
    // The next scene is looked at once more.
    let next = |now| Seen { revision: 8, ..seen(now, Some(1), Report { revision: 8, ..broken }) };
    assert_eq!(look(&mut watch, 500..900, next), [(505, Act::Post), (510, Act::LookAtFilms)]);
}

#[test]
fn a_scene_that_never_comes_up_ends_with_plain_pictures() {
    let mut watch = Watch::new(true);
    worked(&mut watch);
    // The process stays the same, whatever is ended.
    let acts = look(&mut watch, 5..2000, |now| Seen { revision: 8, ..seen(now, Some(1), report(7, 1)) });
    let revived = acts.iter().filter(|(_, act)| matches!(act, Act::Revive { extension_too: true, .. })).count();
    assert_eq!(revived, 4);
    let first = acts.iter().find(|(_, act)| *act != Act::Post).map(|(at, _)| *at);
    assert_eq!(first, Some(25), "said again first, three times");
    assert!(matches!(acts.last(), Some((_, Act::GiveUp { .. }))), "{acts:?}");
}

// Films

fn job(name: &str) -> Job {
    Job { name: name.into(), recipe: crate::engine::fake_mac::recipe("blue-sheets"), size: PixelSize::new(100, 100) }
}

fn next(studio: &mut Studio, now: f64) -> Option<String> {
    studio.next(now, None).0.map(|job| job.name)
}

#[test]
fn the_first_film_that_can_be_made_is() {
    let mut studio = Studio::default();
    studio.wants(vec![job("a"), job("b"), job("a")], 0.0);
    assert_eq!(studio.names().collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!((next(&mut studio, 4.0), studio.next(4.0, None).1), (None, Some(1.0)));
    assert_eq!(studio.next(5.0, None), (Some(job("a")), Some(10.0)), "for heat and Low Power Mode");
    studio.failed("a", &FilmError::Unreadable, 10.0);
    assert_eq!(next(&mut studio, 11.0).as_deref(), Some("b"));
    studio.wants(vec![job("a"), job("c")], 12.0);
    assert_eq!((next(&mut studio, 16.0), next(&mut studio, 17.0).as_deref()), (None, Some("c")));
    assert_eq!(next(&mut studio, 610.0).as_deref(), Some("a"));
    studio.failed("a", &FilmError::Unreadable, 610.0);
    studio.failed("a", &FilmError::Unreadable, 1210.0);
    studio.wants(vec![job("a")], 1210.0);
    assert_eq!(studio.next(9999.0, None).1, None, "three times are enough");
    studio.forgives();
    assert_eq!(next(&mut studio, 9999.0).as_deref(), Some("a"));
}

#[test]
fn a_mac_that_was_hot_cools_down() {
    let mut studio = Studio::default();
    studio.wants(vec![job("a")], 0.0);
    assert_eq!(studio.next(100.0, Some(Rest::Hot)).1, Some(60.0));
    assert_eq!(studio.next(160.0, None).1, Some(240.0));
    assert_eq!(next(&mut studio, 400.0).as_deref(), Some("a"));
}

// The scene

fn entry_of(name: &str) -> Entry {
    Entry::of(Path::new("/library/desktop").join(name).as_path())
}

#[test]
fn the_scene_is_written_as_the_extension_reads_it() {
    let folder = WallpaperFolder::new(scratch("scene"));
    let film = Some("/library/live/loops/a.mov".into());
    let mut scene = Scene { revision: 41, ..Scene::default() };
    scene.displays.insert("A".into(), Entry { film, crop: Some([0.0, 0.1, 1.0, 0.8]), ..entry_of("a.heic") });
    scene.displays.insert("B".into(), entry_of("b.heic"));
    scene.settle(&["A".into(), "B".into()], Some("A"), 5.0);
    scene.save(&folder).unwrap();
    let json: String = std::fs::read_to_string(Scene::file(&folder)).unwrap().split_whitespace().collect();
    let a = r#"{"crop":[0,0.1,1,0.8],"loop":"/library/live/loops/a.mov","seen":5,"still":"/library/desktop/a.heic"}"#;
    let b = r#"{"loop":null,"seen":5,"still":"/library/desktop/b.heic"}"#;
    assert_eq!(json, format!(r#"{{"displays":{{"A":{a},"B":{b}}},"other":{a},"revision":41,"version":1}}"#));
    assert_eq!(Scene::load(&folder), Some(scene));
    std::fs::write(Scene::file(&folder), br#"{"version": 2, "displays": {}}"#).unwrap();
    assert_eq!(Scene::load(&folder), None);
    std::fs::remove_dir_all(&folder.root).ok();
}

#[test]
fn a_display_that_is_away_keeps_its_picture_for_two_months() {
    let day = 86_400.0;
    let mut scene = Scene::default();
    scene.displays.insert("home".into(), entry_of("a.heic"));
    scene.displays.insert("work".into(), entry_of("b.heic"));
    scene.settle(&["home".into(), "work".into()], Some("work"), day);
    assert_eq!(scene.other.as_ref().map(Entry::name).as_deref(), Some("b.heic"));
    let before = scene.clone();
    scene.settle(&["home".into()], Some("home"), 50.0 * day);
    assert!(scene.displays.contains_key("work") && scene.on("unknown").map(Entry::name).as_deref() == Some("a.heic"));
    assert!(!scene.looks_like(&before));
    scene.settle(&["home".into()], Some("home"), 62.0 * day);
    assert_eq!(scene.displays.keys().collect::<Vec<_>>(), ["home"]);
    assert_eq!(scene.needed(), ["a.heic".to_owned()].into());
    // A clock that was years ahead doesn't throw anything away.
    scene.settle(&[], None, day);
    assert_eq!(scene.displays["home"].seen, day);
}

#[test]
fn a_picture_nobody_shows_any_more_isnt_kept_for_previews() {
    let mut scene = Scene::default();
    scene.displays.insert("home".into(), entry_of("a.heic"));
    scene.settle(&["home".into()], Some("home"), 0.0);
    scene.displays.insert("home".into(), entry_of("b.heic"));
    // The lid is closed: no display is the main one.
    scene.settle(&["home".into()], None, 1.0);
    assert_eq!(scene.needed(), ["b.heic".to_owned()].into());
    // Without any display the last one stays: a preview has to show something.
    scene.displays.clear();
    scene.settle(&[], None, 2.0);
    assert_eq!(scene.other.as_ref().map(Entry::name).as_deref(), Some("b.heic"));
}

// What was chosen

#[test]
fn what_was_chosen_is_known_after_a_restart() {
    let folder = WallpaperFolder::new(scratch("memo"));
    assert_eq!(Memo::load(&folder), Memo::default());
    let choice = Choice {
        at: 5.5,
        spaces: ["".to_owned(), "two".into()].into(),
        plain: [("two".to_owned(), 8.5)].into(),
        declined: true,
        other_app: Some("Bright Walls".into()),
    };
    let image = DesktopImage { file: "/Users/me/own.jpg".into(), scaling: Some(3), clips: Some(true) };
    let memo = Memo {
        version: "0.3.0 (7)".into(),
        worked: Some("0.3.0 (7)".into()),
        gave_up: None,
        displays: [("A".to_owned(), choice)].into(),
        left: [("B".to_owned(), Left { at: 6.0, image })].into(),
    };
    memo.save(&folder);
    assert_eq!(Memo::load(&folder), memo);
    // Half a file is none.
    std::fs::write(folder.root.join("live/choice.json"), b"{\"version\": \"0.").unwrap();
    assert_eq!(Memo::load(&folder), Memo::default());
    std::fs::remove_dir_all(&folder.root).ok();
}
