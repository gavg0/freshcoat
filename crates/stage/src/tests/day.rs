use freshcoat_kit::{Anchor, Place};
use jiff::{civil::date, tz::TimeZone};

use super::*;

/// 07:45, 08:50, 11:00, 14:30, 16:05, 17:35
const STARTS: [f32; 6] = [465.0, 530.0, 660.0, 870.0, 965.0, 1055.0];

fn on(day: Date) -> DayStarts {
    let zone = TimeZone::get("Europe/Berlin").unwrap();
    DayStarts::new(Schedule::new(Place::new("Frankfurt", 50.11, 8.68), zone), day)
}

fn winter() -> DayStarts {
    on(Date::from_second(1_798_039_620).unwrap())
}

fn at(year: i16, month: i8, day: i8, hour: i8) -> Date {
    TimeZone::get("Europe/Berlin").unwrap().to_timestamp(date(year, month, day).at(hour, 0, 0, 0)).unwrap()
}

#[test]
fn times_read_as_a_clock() {
    assert_eq!([1055.0, 1055.99, 1445.0, -10.0].map(text), ["17:35", "17:35", "00:05", "23:50"]);
}

#[test]
fn a_drag_over_midnight_goes_on() {
    assert_eq!([nearest(5.0, 1435.0), nearest(1435.0, 5.0), nearest(700.0, 720.0)], [1445.0, -5.0, 700.0]);
}

#[test]
fn starts_stay_in_order_and_five_minutes_apart() {
    assert_eq!(LightOrder::range(5, &STARTS), Some(970.0..=1900.0));
    assert_eq!(LightOrder::range(2, &STARTS), Some(535.0..=865.0));
    assert_eq!(LightOrder::range(0, &STARTS), Some(0.0..=525.0));
}

#[test]
fn limits_are_full_five_minutes_inside_the_neighbours() {
    assert_eq!(LightOrder::range(1, &[465.3, 480.0, 502.9, 870.0, 965.0, 1055.0]), Some(475.0..=495.0));
    assert_eq!(LightOrder::range(1, &[465.0, 470.0, 474.0, 870.0, 965.0, 1055.0]), None);
}

#[test]
fn dawn_never_leaves_its_day() {
    let low = |night: f32| *LightOrder::range(0, &[100.0, 530.0, 660.0, 870.0, 965.0, night]).unwrap().start();
    assert_eq!([low(1300.0), low(1480.0)], [0.0, 45.0]);
}

#[test]
fn a_handle_follows_the_pointer_in_five_minute_steps() {
    let mut drag = StartDrag::new(5, &STARTS, 1060.0);
    let found = [1060.0, 1062.0, 1064.0, 700.0, 1200.0, 1430.0, 10.0].map(|pointer| drag.moved(pointer));
    assert_eq!(found, [1055.0, 1055.0, 1060.0, 970.0, 1195.0, 1425.0, 1445.0]);
}

#[test]
fn past_the_end_of_the_track_the_night_begins_after_midnight() {
    let mut drag = StartDrag::new(5, &STARTS, 1055.0);
    assert_eq!(drag.moved(1470.0), 1470.0);
    let mut starts = STARTS;
    starts[5] = 1470.0;
    let found = pieces(&starts);
    assert_eq!((found[0].light, found[0].from, found[0].to), (SunLight::Sunset, 0.0, 30.0));
    assert_eq!((found[1].light, found[1].from, found[1].to), (SunLight::Night, 30.0, 465.0));
    assert_eq!(found.last().map(|last| (last.light, last.to)), Some((SunLight::Sunset, DAY)));
}

#[test]
fn a_handle_without_room_stays() {
    let mut drag = StartDrag::new(1, &[465.0, 470.0, 474.0, 870.0, 965.0, 1055.0], 470.0);
    assert_eq!(drag.moved(600.0), 470.0);
}

#[test]
fn the_nearest_handle_wins_over_the_pieces() {
    let hit = |minute: f32, starts: &[f32; 6]| handle_at(minute, DAY, starts, 9.0);
    assert_eq!([hit(1055.0, &STARTS), hit(1063.0, &STARTS), hit(1080.0, &STARTS)], [Some(5), Some(5), None]);
    let close = [465.0, 470.0, 660.0, 870.0, 965.0, 1055.0];
    assert_eq!([hit(466.0, &close), hit(469.0, &close)], [Some(0), Some(1)]);
    // The handle of a night that begins after midnight stands at the other end.
    assert_eq!(hit(12.0, &[465.0, 530.0, 660.0, 870.0, 965.0, 1450.0]), Some(5));
}

#[test]
fn the_night_lies_at_both_ends() {
    let found = pieces(&STARTS);
    let lights: Vec<_> = found.iter().map(|piece| piece.light).collect();
    let [dawn, morning, noon, golden, sunset, night] = SunLight::ALL;
    assert_eq!(lights, [night, dawn, morning, noon, golden, sunset, night]);
    assert_eq!((found[0].from, found[6].to), (0.0, DAY));
    assert!(found.windows(2).all(|pair| pair[0].to == pair[1].from));
    assert_eq!(
        [10.0, 464.9, 465.0, 720.0, 1054.0, 1055.0, 1439.0, 1445.0].map(|minute| light_at(minute, &STARTS)),
        [night, night, dawn, noon, sunset, night, night, night]
    );
}

#[test]
fn the_sun_is_up_between_sunrise_and_sunset() {
    let sun = [500.0, 980.0];
    assert_eq!([height(499.0, sun), height(981.0, sun)], [None, None]);
    assert!((height(740.0, sun).unwrap() - 1.0).abs() < 1e-6 && height(500.0, sun).unwrap() < 1e-6);
}

#[test]
fn a_saved_start_gives_the_time_that_was_shown() {
    let day = winter();
    for (index, light) in SunLight::ALL.into_iter().enumerate() {
        let range = LightOrder::range(index, &STARTS).unwrap();
        for minute in (*range.start() as i32..=range.end().min(1500.0) as i32).step_by(5) {
            let mut setup = SunSetup::default();
            for (other, start) in SunLight::ALL.into_iter().zip(STARTS) {
                setup.starts.insert(other, day.start(other, start));
            }
            setup.starts.insert(light, day.start(light, minute as f32));
            assert_eq!(text(day.starts(&setup)[index]), text(minute as f32), "{light:?}");
        }
    }
}

#[test]
fn each_light_keeps_its_moment_of_the_sun() {
    let day = winter();
    let anchors = SunLight::ALL.map(|light| day.start(light, 700.0).anchor);
    assert_eq!(anchors, [Anchor::Sunrise, Anchor::Sunrise, Anchor::Noon, Anchor::Sunset, Anchor::Sunset, Anchor::Sunset]);
    assert_eq!(day.start(SunLight::Night, 1055.0).text(), "1 h 10 min after sunset");
}

#[test]
fn a_night_after_midnight_stays_after_midnight() {
    let day = winter();
    let mut setup = SunSetup::default();
    setup.starts.insert(SunLight::Night, day.start(SunLight::Night, 1470.0));
    assert!((1470.0..1471.0).contains(&day.starts(&setup)[5]));
}

#[test]
fn the_day_the_clocks_change_has_24_hours_too() {
    // 29 March 2026 has 23 hours, 25 October 25.
    for (month, date) in [(3, 29), (10, 25)] {
        for hour in [1, 12, 23] {
            let day = on(at(2026, month, date, hour));
            assert_eq!(day.minute(at(2026, month, date, 18)), 1080.0);
            let starts = day.starts(&SunSetup::default());
            assert!(starts.windows(2).all(|pair| pair[0] < pair[1]) && starts[0] > 0.0 && starts[5] < DAY);
            let found = pieces(&starts);
            assert_eq!((found.len(), found[0].from, found[6].to), (7, 0.0, DAY));
            for light in SunLight::ALL {
                let index = light as usize;
                let mut setup = SunSetup::default();
                setup.starts.insert(light, day.start(light, (starts[index] / 5.0).round() * 5.0));
                assert_eq!(text(day.starts(&setup)[index]), text((starts[index] / 5.0).round() * 5.0));
            }
        }
    }
}
