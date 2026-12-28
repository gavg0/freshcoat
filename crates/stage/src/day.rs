//! The day from midnight to midnight in minutes: where the six lights lie on it, how far a start can be moved, and what a
//! moved start means to the sun.

use std::ops::RangeInclusive;

use freshcoat_kit::{Date, LightStart, Schedule, SunLight, SunSetup, seconds_between};
use jiff::ToSpan;

pub const DAY: f32 = 1440.0;
/// Minutes a start moves in.
const STEP: f32 = 5.0;

pub fn wrap(minute: f32) -> f32 {
    minute.rem_euclid(DAY)
}

/// "17:35". Never a minute ahead of the schedule, which has seconds too.
pub fn text(minute: f32) -> String {
    let whole = wrap(minute + 0.001) as i32;
    format!("{:02}:{:02}", whole / 60, whole % 60)
}

/// The same time of day, on the day where it is closest to `last`.
pub fn nearest(minute: f32, last: f32) -> f32 {
    minute + ((last - minute) / DAY).round() * DAY
}

/// A light's share of the day. The night has two of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub light: SunLight,
    pub from: f32,
    pub to: f32,
}

/// The lights from 00:00 to 24:00, as they lie there.
pub fn pieces(starts: &[f32; 6]) -> Vec<Piece> {
    let ends = |index: usize| starts.get(index + 1).copied().unwrap_or(starts[0] + DAY);
    let mut found: Vec<Piece> = (0..6)
        .flat_map(|index| {
            [-DAY, 0.0, DAY].map(|day| Piece {
                light: SunLight::ALL[index],
                from: (starts[index] + day).clamp(0.0, DAY),
                to: (ends(index) + day).clamp(0.0, DAY),
            })
        })
        .filter(|piece| piece.to > piece.from)
        .collect();
    found.sort_by(|a, b| a.from.total_cmp(&b.from));
    found
}

pub fn light_at(minute: f32, starts: &[f32; 6]) -> SunLight {
    let minute = wrap(minute);
    let all = pieces(starts);
    all.iter().rfind(|piece| piece.from <= minute).map_or(SunLight::Night, |piece| piece.light)
}

/// The handle within reach, the nearest one when they stand close.
pub fn handle_at(x: f32, width: f32, starts: &[f32; 6], reach: f32) -> Option<usize> {
    let away = |index: usize| (x - wrap(starts[index]) / DAY * width).abs();
    (0..6).filter(|index| away(*index) <= reach).min_by(|a, b| away(*a).total_cmp(&away(*b)))
}

/// Where the sun stands at `minute`, 0 at the horizon and 1 at its highest. None while it is down.
pub fn height(minute: f32, [rise, set]: [f32; 2]) -> Option<f32> {
    let part = (minute - rise) / (set - rise).max(1.0);
    (0.0..=1.0).contains(&part).then(|| (part * std::f32::consts::PI).sin())
}

/// The lights stay in their order, five minutes apart at least.
pub struct LightOrder;

impl LightOrder {
    /// How far a start can go. None when its neighbours leave no room.
    pub fn range(index: usize, starts: &[f32; 6]) -> Option<RangeInclusive<f32>> {
        let before = if index == 0 { starts[5] - DAY } else { starts[index - 1] };
        let after = if index == 5 { starts[0] + DAY } else { starts[index + 1] };
        let mut low = ((before + STEP) / STEP).ceil() * STEP;
        let high = ((after - STEP) / STEP).floor() * STEP;
        if index == 0 {
            // Before midnight it would be another day's dawn.
            low = low.max(0.0);
        }
        (low <= high).then_some(low..=high)
    }

    pub fn snapped(minute: f32, range: &RangeInclusive<f32>) -> f32 {
        ((minute / STEP).round() * STEP).clamp(*range.start(), *range.end())
    }
}

/// A start in the hand.
#[derive(Clone, Debug, PartialEq)]
pub struct StartDrag {
    pub index: usize,
    range: Option<RangeInclusive<f32>>,
    pub start: f32,
    /// Where on the day it was taken, so it doesn't jump under the hand.
    taken: f32,
    last: f32,
}

impl StartDrag {
    pub fn new(index: usize, starts: &[f32; 6], pointer: f32) -> Self {
        let taken = nearest(pointer, starts[index]);
        Self { index, range: LightOrder::range(index, starts), start: starts[index], taken, last: taken }
    }

    /// The start for a hand at `pointer`. It can go on past midnight.
    pub fn moved(&mut self, pointer: f32) -> f32 {
        self.last = nearest(pointer, self.last);
        self.range.as_ref().map_or(self.start, |range| LightOrder::snapped(self.start + self.last - self.taken, range))
    }
}

/// The starts of one day, by the clock and by the sun.
#[derive(Clone, Debug)]
pub struct DayStarts {
    pub schedule: Schedule,
    pub day: Date,
}

impl DayStarts {
    pub fn new(schedule: Schedule, day: Date) -> Self {
        Self { schedule, day }
    }

    pub fn starts(&self, setup: &SunSetup) -> [f32; 6] {
        self.schedule.lights(setup, self.day).map(|span| self.minute(span.start))
    }

    /// What the clock says at `date`, counted from this day's midnight. On the day the clocks change too: 24 hours by the clock.
    pub fn minute(&self, date: Date) -> f32 {
        let zoned = |date: Date| date.to_zoned_datetime(self.schedule.zone.clone());
        let (there, today) = (zoned(date), zoned(self.day));
        let days = (there.date() - today.date()).get_days() as f32;
        let time = there.time();
        days * DAY + f32::from(time.hour()) * 60.0 + f32::from(time.minute()) + f32::from(time.second()) / 60.0
    }

    /// Sunrise and sunset.
    pub fn sun(&self) -> [f32; 2] {
        let sun = self.schedule.sun(self.day);
        [self.minute(sun.sunrise), self.minute(sun.sunset)]
    }

    /// The start that shows as `minute` on this day and goes with the sun on all others.
    pub fn start(&self, light: SunLight, minute: f32) -> LightStart {
        let anchor = LightStart::standard(light).anchor;
        let base = self.schedule.sun(self.day).date(LightStart::new(anchor, 0));
        let whole = minute.round() as i64;
        let (days, clock) = (whole.div_euclid(1440), whole.rem_euclid(1440));
        let today = self.day.to_zoned_datetime(self.schedule.zone.clone()).date();
        let wanted = today
            .checked_add(days.days())
            .ok()
            .and_then(|day| self.schedule.zone.to_timestamp(day.at((clock / 60) as i8, (clock % 60) as i8, 0, 0)).ok())
            .unwrap_or(self.day);
        // Rounded up: the minute it shows is the one it was let go at, not the one before.
        LightStart::new(anchor, (seconds_between(base, wanted) / 60.0 - 0.0001).ceil() as i64)
    }
}

#[cfg(test)]
#[path = "tests/day.rs"]
mod tests;
