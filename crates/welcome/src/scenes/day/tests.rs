use freshcoat_model::fixtures::Fixture;
use gpui::{AppContext, IntoElement, Render, TestAppContext, VisualTestContext, div};

use super::*;

const FRAME: f32 = 1.0 / 60.0;

struct Bench(Entity<Day>);

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn day(cx: &mut TestAppContext) -> (Entity<Day>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        freshcoat_ui::init(cx);
        freshcoat_model::init(cx);
    });
    let (bench, cx) = cx.add_window_view(|window, cx| {
        let model = Fixture { has_mac_wallpapers: false, ..Fixture::default() }.model(cx);
        let mine = cx.new(|_| Mine::new(model.clone()));
        Bench(cx.new(|cx| Day::new(model, mine, window, cx)))
    });
    let day = bench.read_with(cx, |bench, _| bench.0.clone());
    frames(&day, 0.5, cx);
    (day, cx)
}

fn frames(day: &Entity<Day>, seconds: f32, cx: &mut VisualTestContext) {
    let tick = Tick { dt: FRAME, view: size(px(1440.0), px(900.0)), off: 0.0, is_told: true, is_on: true, is_leaving: false };
    for _ in 0..(seconds / FRAME) as usize {
        day.update_in(cx, |day, window, cx| _ = day.step(&tick, window, cx));
    }
}

fn at(place: [f32; 2]) -> gpui::Point<Pixels> {
    point(px(place[0]), px(place[1]))
}

#[gpui::test]
fn it_shows_itself_to_a_hand_that_never_moves(cx: &mut TestAppContext) {
    let (day, cx) = day(cx);
    frames(&day, 2.5, cx);
    day.read_with(cx, |day, _| assert!(!day.is_clock && day.sun > 0.2 && day.shown != Some(day.lights[0].clone())));
    frames(&day, 4.0, cx);
    day.read_with(cx, |day, _| assert!(day.is_clock && day.round.at() > 0.0));
    frames(&day, 12.0, cx);
    day.read_with(cx, |day, _| {
        assert!(day.runs == Runs::Rests && !day.reel.is_running());
        let part = (day.minutes / 30.0).fract();
        assert!((0.2..0.8).contains(&part), "the hand rests on a picture: {part}");
    });
}

#[gpui::test]
fn the_sun_follows_the_hand_and_never_turns_by_itself_again(cx: &mut TestAppContext) {
    let (day, cx) = day(cx);
    let place = |along: f32| day_path(0.0).arc(along);
    day.update(cx, |day, cx| {
        day.grabbed(Grab::Down(at(place(0.3))), cx);
        day.grabbed(Grab::Move(at(place(0.62))), cx);
    });
    frames(&day, 1.0, cx);
    day.update(cx, |day, cx| {
        assert!(day.is_held() && (day.sun_at() - 0.62).abs() < 1e-3);
        assert_eq!(day.shown.as_ref(), Some(&day.lights[SunLight::Golden as usize]));
        day.grabbed(Grab::Up(at(place(0.62))), cx);
    });
    frames(&day, 8.0, cx);
    day.read_with(cx, |day, _| assert!(!day.is_clock && !day.is_held() && day.sun > 0.9));
    day.update(cx, |day, cx| {
        day.grabbed(Grab::Down(point(px(300.0), px(200.0))), cx);
        assert!(!day.is_held(), "beside it there is nothing to hold");
    });
}

fn day_path(round: f32) -> Path {
    Path::new(Scale::new(1440.0, 900.0), round)
}

#[gpui::test]
fn the_time_stays_when_the_sun_becomes_a_clock_and_when_the_rhythm_changes(cx: &mut TestAppContext) {
    let (day, cx) = day(cx);
    day.update(cx, |day, _| {
        (day.sun, day.runs) = (0.5, Runs::Rests);
        let time = day.time();
        day.touched();
        day.turn(true);
        assert!((day.time() - time).abs() < 0.01);
        for direction in [-1; 5].into_iter().chain([1; 16]) {
            let (time, phase) = (day.time(), day.phase());
            day.set_step(direction);
            assert!((day.time() - time).abs() < 0.01 && way(day.phase(), phase).abs() < 1e-3);
        }
        assert_eq!(day.setup.minutes, 10080);
        day.turn(false);
        assert!((day.time() - time).abs() < 0.5, "{} {time}", day.time());
    });
}

#[gpui::test]
fn the_hand_goes_round_more_than_once(cx: &mut TestAppContext) {
    let (day, cx) = day(cx);
    day.update(cx, |day, cx| {
        day.touched();
        day.turn(true);
        day.round.snap(1.0);
        (day.minutes, day.runs) = (600.0, Runs::Rests);
        let ring = day_path(1.0);
        let place = |phase: f32| at(ring.handle(0.0, phase));
        let from = day.phase();
        day.grabbed(Grab::Down(place(from)), cx);
        for step in 0..=80 {
            day.grabbed(Grab::Move(place(from + step as f32 / 40.0)), cx);
        }
        assert!((day.minutes - 600.0 - 2.0 * 720.0).abs() < 0.5, "{}", day.minutes);
    });
    frames(&day, 0.3, cx);
    day.read_with(cx, |day, _| assert_eq!(day.wanted(), day.pool[day.dial().index(day.minutes) % day.pool.len()]));
}
