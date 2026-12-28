use freshcoat_kit::*;
use jiff::tz::TimeZone;
use std::collections::{BTreeMap, BTreeSet};

fn berlin() -> TimeZone {
    TimeZone::get("Europe/Berlin").unwrap()
}

fn schedule() -> Schedule {
    Schedule::new(Place::new("Berlin", 52.5, 13.367), berlin())
}

fn at(text: &str) -> Date {
    crate::date(&format!("{text}:00+01:00"))
}

/// By the clock on the wall in Berlin, summer or winter.
fn local(text: &str) -> Date {
    let time: jiff::civil::DateTime = format!("{text}:00").parse().unwrap();
    berlin().to_ambiguous_timestamp(time).compatible().unwrap()
}

fn minutes(a: Date, b: Date) -> f64 {
    seconds_between(b, a).abs() / 60.0
}

fn collection(count: usize, interval: IntervalSetup) -> WallpaperCollection {
    let ids: Vec<_> = (0..count).map(|index| format!("p{index}")).collect();
    WallpaperCollection { id: "c".into(), interval, ..WallpaperCollection::new("C", ids) }
}

fn sun() -> WallpaperCollection {
    WallpaperCollection { mode: Mode::Sun, ..collection(1, IntervalSetup::default()) }
}

fn running(since: Date) -> Running {
    Running::new(Showing::Collection("c".into()), since)
}

fn shown(running: &Running, collection: &WallpaperCollection, now: Date) -> Now {
    schedule().now(running, Some(collection), now, None).unwrap()
}

#[test]
fn sun_times_match_the_almanac() {
    let winter = schedule().sun(at("2026-12-23T12:00"));
    assert!(minutes(winter.sunrise, at("2026-12-23T08:15")) < 3.0);
    assert!(minutes(winter.sunset, at("2026-12-23T15:55")) < 3.0);
    let summer = schedule().sun(at("2026-06-21T12:00"));
    assert!(minutes(summer.sunrise, at("2026-06-21T03:43")) < 3.0);
    assert!(minutes(summer.sunset, at("2026-06-21T20:33")) < 3.0);
}

#[test]
fn the_zone_table_knows_the_city() {
    let city = Place::time_zone_city(&berlin());
    assert!(city.name == "Berlin" && (city.latitude - 52.5).abs() < 0.01 && (city.longitude - 13.367).abs() < 0.01);
    let tokyo = Place::coordinates("+353916+1394441").unwrap();
    assert!((tokyo.0 - 35.654).abs() < 0.01 && (tokyo.1 - 139.745).abs() < 0.01);
    assert!(Place::coordinates("-3352+15113").unwrap().0 < 0.0);
    for text in ["", "+", "+52", "52", "+é2-1é", "+5230+013"] {
        assert_eq!(Place::coordinates(text), None, "{text}");
    }
    let middle = Place::time_zone_city(&TimeZone::get("Etc/GMT+3").unwrap());
    assert!(middle.latitude == 45.0 && middle.longitude == -45.0);
}

#[test]
fn lights_follow_each_other_all_year_everywhere() {
    for place in [Place::new("Berlin", 52.5, 13.4), Place::new("Tromsø", 69.6, 18.9), Place::new("Quito", 0.0, -78.0)] {
        let schedule = Schedule::new(place, berlin());
        for month in 1..=12 {
            let spans = schedule.lights(&SunSetup::default(), local(&format!("2026-{month:02}-21T12:00")));
            assert_eq!(spans.map(|span| span.light), SunLight::ALL);
            assert!(
                spans.windows(2).all(|pair| pair[0].end == pair[1].start && pair[0].start < pair[1].start),
                "{} {month}",
                schedule.place.name
            );
        }
    }
}

#[test]
fn night_lasts_past_midnight() {
    let light = |time: &str| schedule().light(&SunSetup::default(), at(time)).light;
    assert_eq!(light("2026-12-23T02:00"), SunLight::Night);
    assert_eq!(light("2026-12-23T12:00"), SunLight::Noon);
    assert_eq!(light("2026-12-23T23:30"), SunLight::Night);
}

#[test]
fn a_dragged_start_moves_with_the_season() {
    let winter = schedule().sun(at("2026-12-23T12:00"));
    let start = winter.start(adding(winter.sunset, 68.0 * 60.0), SunLight::Night);
    assert_eq!(start, LightStart::new(Anchor::Sunset, 68));
    assert_eq!(start.text(), "1 h 8 min after sunset");
    assert_eq!(LightStart::new(Anchor::Noon, 0).text(), "at solar noon");
    assert_eq!(LightStart::new(Anchor::Sunrise, -120).text(), "2 h before sunrise");
}

#[test]
fn an_interval_walks_through_the_pictures() {
    let (pictures, running) = (collection(3, IntervalSetup::new(120)), running(at("2026-12-23T10:00")));
    let show = |time: &str| shown(&running, &pictures, at(time));
    assert_eq!(show("2026-12-23T10:00").slot.picture, "p0");
    assert_eq!(show("2026-12-23T11:59").slot.picture, "p0");
    assert_eq!(show("2026-12-23T12:00").slot.picture, "p1");
    assert_eq!(show("2026-12-23T16:30").slot.picture, "p0");
    assert_eq!(show("2026-12-23T10:30").until, Some(at("2026-12-23T12:00")));
    assert_eq!(show("2026-12-23T10:30").next, Some(PictureSlot::new("p1")));
}

#[test]
fn daily_changes_happen_in_the_morning() {
    let (pictures, running) = (collection(3, IntervalSetup::new(1440)), running(at("2026-12-23T16:00")));
    let show = |time: &str| shown(&running, &pictures, at(time));
    assert_eq!(show("2026-12-24T08:59").slot.picture, "p0");
    assert_eq!(show("2026-12-24T09:00").slot.picture, "p1");
    assert_eq!(show("2026-12-25T10:00").slot.picture, "p2");
    assert_eq!(show("2026-12-23T17:00").until, Some(at("2026-12-24T09:00")));
}

#[test]
fn the_morning_stays_the_morning_when_the_clocks_change() {
    let pictures = collection(3, IntervalSetup::new(1440));
    for (set, day) in [("2026-03-28T16:00", "2026-03-29"), ("2026-10-24T16:00", "2026-10-25")] {
        let running = running(local(set));
        assert_eq!(shown(&running, &pictures, local(set)).until, Some(local(&format!("{day}T09:00"))));
        assert_eq!(shown(&running, &pictures, local(&format!("{day}T08:59"))).slot.picture, "p0");
        assert_eq!(shown(&running, &pictures, local(&format!("{day}T09:00"))).slot.picture, "p1");
    }
}

#[test]
fn a_day_that_starts_the_interval_on_the_change_keeps_its_time() {
    let pictures = collection(3, IntervalSetup::new(1440));
    for (set, next) in [("2026-03-29T01:00", "2026-03-29T09:00"), ("2026-10-25T01:00", "2026-10-25T09:00")] {
        assert_eq!(shown(&running(local(set)), &pictures, local(set)).until, Some(local(next)));
    }
}

#[test]
fn skipping_round_to_the_night_that_is_on_ends_at_dawn() {
    let (sun, now) = (sun(), local("2026-12-24T02:00"));
    let mut running = running(local("2026-12-20T12:00"));
    let natural = shown(&running, &sun, now);
    for _ in 0..6 {
        running = schedule().skipped(&running, &sun, now);
    }
    assert_eq!(running.held_light, Some(SunLight::Night));
    assert_eq!(shown(&running, &sun, now), natural);
    assert_eq!(shown(&running, &sun, local("2026-12-24T12:00")).slot.light, Some(SunLight::Noon));
}

#[test]
fn a_daily_collection_keeps_its_picture_and_its_morning() {
    let (old, now) = (collection(3, IntervalSetup::new(1440)), local("2026-12-26T12:00"));
    let mut new = old.clone();
    new.pictures.insert(0, "x".into());
    let running = running(local("2026-12-23T16:00"));
    let before = shown(&running, &old, now);
    let after = shown(&schedule().rebased(&running, &old, &new, now), &new, now);
    assert!(before.slot == after.slot && before.until == after.until && after.until == Some(local("2026-12-27T09:00")));
}

#[test]
fn a_picture_that_is_taken_out_makes_room_for_the_next() {
    let (old, now) = (collection(4, IntervalSetup::new(60)), at("2026-12-23T12:30"));
    let running = running(at("2026-12-23T10:00"));
    assert_eq!(shown(&running, &old, now).slot.picture, "p2");
    let mut new = old.clone();
    new.pictures.remove(2);
    let after = shown(&schedule().rebased(&running, &old, &new, now), &new, now);
    assert_eq!((after.slot.picture.as_str(), after.until), ("p3", Some(at("2026-12-23T13:00"))));
    // Another rhythm starts now, with the same picture.
    let slower = WallpaperCollection { interval: IntervalSetup::new(180), ..old.clone() };
    let after = shown(&schedule().rebased(&running, &old, &slower, now), &slower, now);
    assert_eq!((after.slot.picture.as_str(), after.until), ("p2", Some(at("2026-12-23T15:30"))));
}

#[test]
fn random_order_shows_every_picture_once_a_round_and_never_twice_in_a_row() {
    let pictures = collection(5, IntervalSetup { random: true, ..IntervalSetup::new(60) });
    let order: Vec<_> = (0..50).map(|position| Schedule::picture(&pictures, position).unwrap()).collect();
    assert!(order.chunks(5).all(|round| round.iter().collect::<BTreeSet<_>>().len() == 5));
    assert!(order.windows(2).all(|pair| pair[0] != pair[1]));
}

#[test]
fn skip_gives_the_next_picture_a_full_interval() {
    let (pictures, now) = (collection(3, IntervalSetup::new(120)), at("2026-12-23T11:30"));
    let after = shown(&schedule().skipped(&running(at("2026-12-23T10:00")), &pictures, now), &pictures, now);
    assert_eq!((after.slot.picture.as_str(), after.until), ("p1", Some(at("2026-12-23T13:30"))));
}

#[test]
fn skipping_a_light_holds_it_until_the_day_arrives() {
    let (sun, now) = (sun(), at("2026-12-23T12:00"));
    let light = |running: &Running, now: Date| shown(running, &sun, now).slot.light;
    let held = schedule().skipped(&running(at("2026-12-20T12:00")), &sun, now);
    assert_eq!(light(&held, now), Some(SunLight::Golden));
    // Golden hour comes by itself, then sunset follows as usual.
    assert_eq!(light(&held, at("2026-12-23T14:30")), Some(SunLight::Golden));
    assert_eq!(light(&held, at("2026-12-23T16:00")), Some(SunLight::Sunset));
    assert_eq!(light(&schedule().skipped(&held, &sun, now), now), Some(SunLight::Sunset));
}

#[test]
fn skipping_night_shows_tomorrows_dawn_until_its_over() {
    let (sun, now) = (sun(), at("2026-12-23T22:00"));
    let held = schedule().skipped(&running(now), &sun, now);
    assert_eq!(shown(&held, &sun, now).slot.light, Some(SunLight::Dawn));
    assert_eq!(shown(&held, &sun, at("2026-12-24T12:00")).slot.light, Some(SunLight::Noon));
}

#[test]
fn skip_passes_lights_that_look_the_same() {
    let (mut sun, now, running) = (sun(), at("2026-12-23T14:30"), running(at("2026-12-20T12:00")));
    sun.sun.swaps = BTreeMap::from([(SunLight::Golden, "x".into()), (SunLight::Sunset, "x".into())]);
    assert_eq!(shown(&running, &sun, now).slot.picture, "x");
    assert_eq!(schedule().skipped(&running, &sun, now).held_light, Some(SunLight::Night));
    sun.sun.swaps = SunLight::ALL.map(|light| (light, "x".to_owned())).into();
    assert_eq!(schedule().skipped(&running, &sun, now), running);
    assert_eq!(schedule().skipped(&running, &collection(1, IntervalSetup::default()), now), running);
}

/// Freshcoat never passes one; the documents still say it.
#[test]
fn a_focus_takes_over() {
    let mut pictures = collection(3, IntervalSetup::default());
    pictures.focus = vec![FocusRule { focus: "sleep".into(), name: "Sleep".into(), picture: "bone".into() }];
    let now = Date::now();
    let show = |focus| schedule().now(&running(now), Some(&pictures), now, focus).unwrap().slot.picture;
    assert_eq!((show(Some("sleep")), show(Some("work")), show(None)), ("bone".into(), "p0".into(), "p0".into()));
}

#[test]
fn a_picture_on_its_own_stays() {
    let now = Date::now();
    let picture = Running::new(Showing::Picture("a".into()), now);
    assert_eq!(schedule().now(&picture, None, now, None), Some(Now::still(PictureSlot::new("a"))));
    assert_eq!(schedule().now(&running(now), None, now, None), None);
    assert_eq!(schedule().now(&running(now), Some(&collection(0, IntervalSetup::default())), now, None), None);
}

#[test]
fn numbers_from_elsewhere_do_no_harm() {
    let now = at("2026-12-23T12:00");
    for minutes in [i64::MIN, -5, 0, 1, i64::MAX] {
        for day_start in [i64::MIN, -1, 1440, 100_000, i64::MAX] {
            for offset in [i64::MIN, i64::MAX] {
                let odd = collection(3, IntervalSetup { minutes, random: true, day_start });
                let running = Running { offset, ..running(at("2020-01-01T00:00")) };
                assert!(shown(&running, &odd, now).until.is_some());
                schedule().skipped(&running, &odd, now);
                schedule().rebased(&running, &odd, &collection(2, IntervalSetup::new(5)), now);
            }
        }
    }
    let mut sun = sun();
    sun.sun.starts = SunLight::ALL.map(|light| (light, LightStart::new(Anchor::Noon, i64::MIN))).into();
    shown(&running(now), &sun, now);
}

#[test]
fn intervals_read_like_sentences() {
    assert_eq!(IntervalSetup::new(120).text(), "every 2 h");
    assert_eq!(IntervalSetup::new(90).text(), "every 1 h 30 min");
    assert_eq!(IntervalSetup::new(1440).text(), "every day");
    assert_eq!(IntervalSetup::new(10080).text(), "every 7 days");
    assert_eq!(IntervalSetup::new(120).stepped(1).minutes, 180);
    assert_eq!(IntervalSetup::new(5).stepped(-1).minutes, 5);
}

fn moment(zone: &str, text: &str) -> Date {
    let time: jiff::civil::DateTime = format!("{text}:00").parse().unwrap();
    TimeZone::get(zone).unwrap().to_ambiguous_timestamp(time).compatible().unwrap()
}

/// In Havana the clocks go from 00:00 to 01:00, so that day has no 00:30.
#[test]
fn a_change_in_the_hour_the_clocks_jump_over_comes_that_day() {
    for (zone, eve, day, next) in
        [("America/Havana", "2026-03-07", "2026-03-08", "2026-03-09"), ("America/Santiago", "2026-09-05", "2026-09-06", "2026-09-07")]
    {
        let schedule = Schedule::new(Place::new("P", 0.0, 0.0), TimeZone::get(zone).unwrap());
        let daily = collection(3, IntervalSetup { day_start: 30, ..IntervalSetup::new(1440) });
        let at = |day: &str, time: &str| moment(zone, &format!("{day}T{time}"));
        let show = |since: Date, now: Date| {
            let now = schedule.now(&running(since), Some(&daily), now, None).unwrap();
            (now.slot.picture, now.until.unwrap())
        };
        assert_eq!(show(at(day, "01:05"), at(day, "04:00")), ("p0".into(), at(next, "00:30")), "{zone}");
        assert_eq!(show(at(eve, "00:10"), at(eve, "22:00")), ("p1".into(), at(day, "01:00")), "{zone}");
        assert_eq!(show(at(eve, "00:10"), at(next, "12:00")).0, "p0", "{zone}");
    }
}

/// On 29 March 2026 Berlin has no 02:30. That day changes at 03:00, and every day after it at 02:30 again.
#[test]
fn a_day_without_its_hour_moves_no_other_day() {
    for days in [1, 2, 7] {
        let rhythm = IntervalSetup { day_start: 150, ..IntervalSetup::new(1440 * days) };
        let old = collection(5, rhythm);
        for since in ["2026-03-26T10:00", "2026-03-28T10:00", "2026-03-29T01:00", "2026-03-29T03:00", "2026-03-29T10:00"] {
            let mut set = running(local(since));
            let mut now = local(since);
            for change in 0..40 {
                let next = shown(&set, &old, now).until.unwrap();
                let by_the_clock = next.to_zoned_datetime(berlin()).datetime();
                let is_jump = by_the_clock.date() == jiff::civil::date(2026, 3, 29);
                let wanted = if is_jump { jiff::civil::time(3, 0, 0, 0) } else { jiff::civil::time(2, 30, 0, 0) };
                assert_eq!(by_the_clock.time(), wanted, "every {days} days since {since}, change {change}: {by_the_clock}");
                if change > 0 {
                    assert_eq!(schedule().later(&rhythm, now, 1), next, "every {days} days since {since}, change {change}");
                }
                now = next;
                // Another picture in the collection keeps the one that is on and its rhythm.
                let mut more = old.clone();
                more.pictures.push("p9".into());
                let kept = schedule().rebased(&set, &old, &more, now);
                assert_eq!(shown(&kept, &more, now).until, shown(&set, &old, now).until, "every {days} days since {since}");
                assert_eq!(shown(&kept, &more, now).slot, shown(&set, &old, now).slot, "every {days} days since {since}");
                if change % 7 == 3 {
                    set = schedule().rebased(&set, &old, &old, now);
                }
            }
        }
    }
}

/// Every light ends after it starts and where the next one starts, and at any time the one that is on is on.
#[test]
fn a_day_has_no_holes_where_the_sun_never_sets_or_the_clock_is_far_from_the_sun() {
    let late_night = SunSetup { starts: [(SunLight::Night, LightStart::new(Anchor::Sunset, 700))].into(), ..SunSetup::default() };
    for (zone, latitude, longitude) in [
        ("Europe/Oslo", 69.65, 18.96),
        ("Arctic/Longyearbyen", 78.0, 16.0),
        ("Atlantic/Reykjavik", 64.15, -21.85),
        ("Antarctica/McMurdo", -77.83, 166.6),
        ("Pacific/Apia", -13.83, -171.73),
        ("Pacific/Kiritimati", 1.87, -157.33),
        ("Europe/Berlin", 35.65, 139.74),
        ("Europe/Berlin", 21.3, -157.85),
        ("Pacific/Auckland", 52.5, 13.4),
        ("Europe/Berlin", 52.5, 13.4),
    ] {
        let schedule = Schedule::new(Place::new("P", latitude, longitude), TimeZone::get(zone).unwrap());
        for setup in [&SunSetup::default(), &late_night] {
            let mut last: Option<LightSpan> = None;
            for step in 0..365 * 11 {
                let now = adding(moment(zone, "2026-01-01T00:00"), f64::from(step) * 7854.0);
                let span = schedule.light(setup, now);
                assert!(span.start <= now && now < span.end, "{zone} {longitude}: {now} is not in {span:?}");
                if let Some(last) = last.filter(|last| *last != span) {
                    assert!(last.end <= span.start && last.start < span.start, "{zone} {longitude}: {last:?} then {span:?}");
                }
                last = Some(span);
            }
        }
        for day in 0..365 {
            let spans = schedule.lights(&SunSetup::default(), adding(moment(zone, "2026-01-01T12:00"), f64::from(day) * 86_400.0));
            assert!(spans.iter().all(|span| span.start < span.end), "{zone} {longitude}: {spans:?}");
        }
    }
}

#[test]
fn midsummer_in_the_north_goes_from_dawn_to_dawn() {
    let schedule = Schedule::new(Place::new("Tromsø", 69.65, 18.96), TimeZone::get("Europe/Oslo").unwrap());
    let light = |time: &str| schedule.light(&SunSetup::default(), moment("Europe/Oslo", time)).light;
    assert_eq!(light("2026-06-21T00:43"), SunLight::Night);
    assert_eq!(light("2026-06-21T00:50"), SunLight::Dawn);
    assert_eq!(light("2026-06-21T12:00"), SunLight::Noon);
}

#[test]
fn the_sun_of_a_place_beyond_the_date_line_is_todays() {
    for (zone, latitude, longitude) in [("Pacific/Apia", -13.83, -171.73), ("Pacific/Kiritimati", 1.87, -157.33)] {
        let schedule = Schedule::new(Place::new("P", latitude, longitude), TimeZone::get(zone).unwrap());
        let noon = schedule.sun(moment(zone, "2026-12-23T03:00")).noon;
        assert!(minutes(noon, moment(zone, "2026-12-23T12:25")) < 15.0, "{zone}: {noon}");
        assert_eq!(schedule.light(&SunSetup::default(), moment(zone, "2026-12-23T03:00")).light, SunLight::Night);
    }
}

/// A light held with Skip is found although its day began the evening before.
#[test]
fn skipping_round_reaches_every_light_far_from_home() {
    let schedule = Schedule::new(Place::new("Tokyo", 35.65, 139.74), berlin());
    let sun = sun();
    for hour in 0..24 {
        let now = local(&format!("2026-12-23T{hour:02}:10"));
        let mut running = running(now);
        for _ in 0..6 {
            running = schedule.skipped(&running, &sun, now);
            let shown = schedule.now(&running, Some(&sun), now, None).unwrap();
            assert!(shown.until.is_some_and(|until| until > now) && shown.slot.light == running.held_light, "{hour} {running:?}");
        }
    }
}

#[test]
fn a_rhythm_out_of_range_never_looks_back() {
    let now = at("2026-12-23T12:00");
    for minutes in [i64::MIN, -100, 0, 1440, i64::MAX] {
        for day_start in [i64::MIN, -1, 0, 1440, 100_000, i64::MAX] {
            let odd = collection(3, IntervalSetup { minutes, random: false, day_start });
            let until = shown(&running(at("2026-12-20T00:00")), &odd, now).until.unwrap();
            assert!(until > now, "{minutes} {day_start}: {until}");
        }
    }
    // Midnight at the other end of the day is midnight.
    let late = collection(3, IntervalSetup { day_start: 1440, ..IntervalSetup::new(1440) });
    assert_eq!(shown(&running(now), &late, now).until, Some(at("2026-12-24T00:00")));
    assert_eq!(IntervalSetup { minutes: -100, ..IntervalSetup::default() }.text(), "every 1 min");
    assert_eq!(IntervalSetup { minutes: i64::MAX, ..IntervalSetup::default() }.text(), "every 36525 days");
}

/// A daily rhythm goes by the calendar, a shorter one by the clock's own pace.
#[test]
fn later_changes_keep_the_morning() {
    let daily = IntervalSetup::new(1440);
    let next = local("2026-03-28T09:00");
    assert_eq!(schedule().later(&daily, next, 3), local("2026-03-31T09:00"));
    assert_eq!(schedule().later(&IntervalSetup::new(2000), next, 3), local("2026-03-31T09:00"));
    assert_eq!(schedule().later(&IntervalSetup::new(720), local("2026-03-28T21:00"), 1), local("2026-03-29T10:00"));
    let odd = IntervalSetup { minutes: i64::MAX, day_start: i64::MIN, random: false };
    assert!(schedule().later(&odd, next, i64::MAX) > next);
}

#[test]
fn a_picture_stays_until_the_rhythm_goes_on() {
    let four = collection(4, IntervalSetup::new(60));
    let start = local("2026-12-28T10:00");
    let run = running(start);
    let later = local("2026-12-28T12:10");
    let up = |running: &Running, now: Date| shown(running, &four, now).slot.picture;
    assert_eq!(up(&run, later), "p2");
    let stays = schedule().stayed(&run, &four, later).unwrap();
    let week = local("2027-01-04T09:00");
    assert_eq!(shown(&stays, &four, week), Now::still(PictureSlot::new("p2")));
    assert_eq!(schedule().stayed(&stays, &four, week), None, "it stays already");

    let on = Schedule::gone_on(&stays, week);
    assert_eq!((up(&on, week), shown(&on, &four, week).until), ("p2".into(), Some(local("2027-01-04T10:00"))));
    assert_eq!(shown(&on, &four, week).next.unwrap().picture, "p3");
    // Skip goes on as well, from the one that stayed.
    let skipped = schedule().skipped(&stays, &four, week);
    assert_eq!((up(&skipped, week), skipped.stays), ("p3".into(), None));
    assert_eq!(schedule().stayed(&running(start), &collection(1, IntervalSetup::new(60)), later), None, "nothing else would come");
}

#[test]
fn what_stays_ends_with_its_picture_or_its_rhythm() {
    let four = collection(4, IntervalSetup::new(60));
    let (start, now) = (local("2026-12-28T10:00"), local("2026-12-28T12:10"));
    let stays = schedule().stayed(&running(start), &four, now).unwrap();
    let with = |change: &dyn Fn(&mut WallpaperCollection)| {
        let mut new = four.clone();
        change(&mut new);
        let next = schedule().rebased(&stays, &four, &new, now);
        (shown(&next, &new, now).slot.picture, next.stays.is_some())
    };
    assert_eq!(with(&|new| new.pictures.swap(0, 2)), ("p2".into(), true));
    assert_eq!(with(&|new| new.interval.minutes = 30), ("p2".into(), true));
    assert_eq!(with(&|new| new.pictures.retain(|id| id != "p2")), ("p3".into(), false));
    assert_eq!(with(&|new| new.mode = Mode::Sun), ("p0".into(), false));
}

#[test]
fn a_light_stays_too() {
    let sun = sun();
    let noon = local("2026-12-28T12:30");
    let run = running(noon);
    assert_eq!(shown(&run, &sun, noon).slot.light, Some(SunLight::Noon));
    let ahead = schedule().skipped(&run, &sun, noon);
    let stays = schedule().stayed(&ahead, &sun, noon).unwrap();
    let night = local("2026-12-28T23:30");
    assert_eq!(shown(&stays, &sun, night), Now::still(PictureSlot::lit("p0", SunLight::Golden)));
    assert_eq!(schedule().light_up(&stays, &sun, night), SunLight::Golden);
    assert_eq!(schedule().skipped(&stays, &sun, night).held_light, Some(SunLight::Sunset));
    assert_eq!(shown(&Schedule::gone_on(&stays, night), &sun, night).slot.light, Some(SunLight::Night));
}

#[test]
fn what_stays_and_what_was_left_are_read_and_written() {
    let mut state = DesktopState { shared: Some(running(local("2026-12-28T10:00"))), ..DesktopState::default() };
    let plain = serde_json::to_string(&state).unwrap();
    assert!(!plain.contains("stays") && !plain.contains("left"), "an older version finds what it knows: {plain}");
    state.shared.as_mut().unwrap().stays = Some(PictureSlot::lit("p0", SunLight::Golden));
    let left = Left {
        at: local("2026-12-28T11:00"),
        shared: state.shared.clone(),
        separate: false,
        displays: BTreeMap::new(),
        is_own_back: false,
    };
    state.left = Some(left);
    let again: DesktopState = serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
    assert_eq!(again, state);
    let strange = r#"{"shared":{"showing":{"picture":"a"},"stays":7},"left":"yes","separate":false,"displays":{}}"#;
    let read: DesktopState = serde_json::from_str(strange).unwrap();
    assert!(read.left.is_none() && read.shared.unwrap().stays.is_none());
}
