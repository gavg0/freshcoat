use crate::{
    Date, PictureID, adding,
    collection::{IntervalSetup, Mode, PictureSlot, SunLight, SunSetup, WallpaperCollection},
    random::{Dice, RandomNumberGenerator},
    seconds_between,
    state::{Place, Running, Showing},
    sun_clock::{SunDay, start_of_day},
};
use jiff::{
    ToSpan, Unit, civil,
    tz::{AmbiguousOffset, TimeZone},
};

/// What runs when. No state, no clock of its own: the pages and the engine ask the same questions and get the same answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    pub place: Place,
    /// Whose clock and calendar count.
    pub zone: TimeZone,
}

/// One light of a day, from its start to the next one's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LightSpan {
    pub light: SunLight,
    pub start: Date,
    pub end: Date,
}

/// What a display shows now, and when that changes. `next` is `None` when it never does.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Now {
    pub slot: PictureSlot,
    pub until: Option<Date>,
    /// What comes after `until`.
    pub next: Option<PictureSlot>,
}

impl Now {
    /// Something that stays.
    pub fn still(slot: PictureSlot) -> Self {
        Self { slot, until: None, next: None }
    }
}

/// How many changes happened, and when the next one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticks {
    pub count: i64,
    pub next: Date,
}

const DAY: f64 = 86_400.0;

impl Schedule {
    pub fn new(place: Place, zone: TimeZone) -> Self {
        Self { place, zone }
    }

    /// In the Mac's time zone.
    pub fn local(place: Place) -> Self {
        Self::new(place, TimeZone::system())
    }

    /// When this day began.
    pub fn midnight(&self, day: Date) -> Date {
        start_of_day(day, &self.zone)
    }

    pub fn sun(&self, day: Date) -> SunDay {
        SunDay::new(day, &self.place, &self.zone)
    }

    /// The same time by the clock, this many days on.
    fn adding_days(&self, days: i64, to: Date) -> Date {
        let days = days.clamp(-3_000_000, 3_000_000);
        let moved = to.to_zoned_datetime(self.zone.clone()).checked_add(days.days());
        moved.map_or_else(|_| adding(to, days as f64 * DAY), |zoned| zoned.timestamp())
    }

    // Sun

    /// The six lights of the calendar day `day` falls in, dawn first; night runs into the next day's dawn.
    /// Starts are kept in order, at least five minutes apart, whatever the season does to them. Where the sun doesn't set, the
    /// night has these five minutes before dawn.
    pub fn lights(&self, setup: &SunSetup, day: Date) -> [LightSpan; 6] {
        let mut starts = self.ordered(setup, day);
        let next_dawn = self.ordered(setup, self.adding_days(1, day))[0];
        for (before, start) in (1..=5).zip(starts.iter_mut().rev()) {
            *start = (*start).min(adding(next_dawn, f64::from(before) * -300.0));
        }
        std::array::from_fn(|index| LightSpan {
            light: SunLight::ALL[index],
            start: starts[index],
            end: starts.get(index + 1).copied().unwrap_or(next_dawn),
        })
    }

    fn ordered(&self, setup: &SunSetup, day: Date) -> [Date; 6] {
        let sun = self.sun(day);
        let mut last: Option<Date> = None;
        SunLight::ALL.map(|light| {
            let wanted = sun.date(setup.start(light));
            let start = last.map_or(wanted, |last| wanted.max(adding(last, 300.0)));
            last = Some(start);
            start
        })
    }

    /// The days around `date`, dawn to dawn, from the one it falls in. That can be yesterday's before dawn, and tomorrow's in
    /// the evening where the clock is far from the sun.
    fn days(&self, setup: &SunSetup, date: Date) -> impl Iterator<Item = [LightSpan; 6]> {
        (-2..=3).map(move |days| self.lights(setup, self.adding_days(days, date))).skip_while(move |day| day[5].end <= date)
    }

    /// The six lights from dawn to dawn with `now` in them.
    pub fn day(&self, setup: &SunSetup, now: Date) -> [LightSpan; 6] {
        self.days(setup, now).next().unwrap_or_else(|| self.lights(setup, now))
    }

    /// The light that is on at `date`, and the ones after it for at least two days.
    pub fn coming(&self, setup: &SunSetup, date: Date) -> impl Iterator<Item = LightSpan> {
        self.days(setup, date).flatten().skip_while(move |span| span.end <= date)
    }

    pub fn light(&self, setup: &SunSetup, now: Date) -> LightSpan {
        self.coming(setup, now).next().unwrap_or_else(|| self.lights(setup, now)[5])
    }

    // Interval

    /// The order pictures come in: as listed, or a new shuffle every round. A round never starts with the picture the last one ended on.
    pub fn order(pictures: &[PictureID], random: bool, round: i64, salt: &str) -> Vec<PictureID> {
        if !random || pictures.len() <= 2 {
            return pictures.to_vec();
        }
        let shuffled = |round: i64| Dice::new(stable_hash(&format!("{salt}#{round}"))).shuffled(pictures);
        let mut order = shuffled(round);
        if round > 0 && order.first() == shuffled(round - 1).last() {
            order.swap(0, 1);
        }
        order
    }

    /// How many changes happened since `since`, and when the next one is.
    pub fn ticks(&self, setup: &IntervalSetup, since: Date, now: Date) -> Ticks {
        let setup = setup.in_range();
        if setup.minutes < 1440 {
            let step = setup.minutes as f64 * 60.0;
            let count = ((seconds_between(since, now) / step) as i64).max(0);
            return Ticks { count, next: adding(since, (count + 1) as f64 * step) };
        }
        let days = setup.minutes / 1440;
        let first = days_on(self.first_day(setup.day_start, since), days - 1);
        let change = |count: i64| self.change(days_on(first, count * days), setup.day_start);
        if now < change(0) {
            return Ticks { count: 0, next: change(0) };
        }
        let gone = first.until((Unit::Day, self.day_of(now))).map_or(0, |span| i64::from(span.get_days())) / days;
        let count = if change(gone) > now { gone } else { gone + 1 };
        Ticks { count, next: change(count) }
    }

    /// When the change comes that is `steps` after the one at `next`, or before it.
    pub fn later(&self, setup: &IntervalSetup, next: Date, steps: i64) -> Date {
        let setup = setup.in_range();
        if setup.minutes < 1440 {
            return adding(next, steps as f64 * setup.minutes as f64 * 60.0);
        }
        self.change(days_on(self.day_of(next), steps.saturating_mul(setup.minutes / 1440)), setup.day_start)
    }

    fn day_of(&self, date: Date) -> civil::Date {
        date.to_zoned_datetime(self.zone.clone()).date()
    }

    /// The day of the first change of a daily rhythm after `date`.
    fn first_day(&self, day_start: i64, date: Date) -> civil::Date {
        let today = self.day_of(date);
        if self.change(today, day_start) > date { today } else { days_on(today, 1) }
    }

    /// The change of a daily rhythm on a day. Always from the day and never from another change: after a day whose clock jumps
    /// over 02:30 it is 02:30 again.
    fn change(&self, day: civil::Date, day_start: i64) -> Date {
        self.on_day(day, day_start).unwrap_or(Date::MAX)
    }

    /// A minute of the day by the clock. One the clocks jump over is the moment they do.
    fn on_day(&self, day: civil::Date, minute: i64) -> Option<Date> {
        let wanted = self.zone.to_ambiguous_timestamp(day.to_datetime(civil::Time::midnight().saturating_add(minute.minutes())));
        if matches!(wanted.offset(), AmbiguousOffset::Gap { .. }) {
            return self.zone.following(wanted.earlier().ok()?).next().map(|change| change.timestamp());
        }
        wanted.compatible().ok()
    }

    /// The picture at one position since the collection was set.
    pub fn picture(collection: &WallpaperCollection, position: i64) -> Option<PictureID> {
        let pictures = &collection.pictures;
        let count = i64::try_from(pictures.len()).ok().filter(|count| *count > 0)?;
        let position = position.max(0);
        let order = Self::order(pictures, collection.interval.random, position / count, &collection.id);
        order.into_iter().nth((position % count) as usize)
    }

    /// Which position of the order is up now.
    pub fn position(&self, collection: &WallpaperCollection, running: &Running, now: Date) -> i64 {
        if Self::staying(running, collection).is_some() {
            return running.offset;
        }
        running.offset.saturating_add(self.ticks(&collection.interval, running.since, now).count)
    }

    // Both

    /// What stays up although the rhythm would go on. Not when the collection doesn't show it any more.
    pub fn staying<'a>(running: &'a Running, collection: &WallpaperCollection) -> Option<&'a PictureSlot> {
        running.stays.as_ref().filter(|slot| collection.mode != Mode::Single && collection.shows().contains(slot))
    }

    /// What is up now stays until `gone_on`. None when nothing else would come.
    pub fn stayed(&self, running: &Running, collection: &WallpaperCollection, now: Date) -> Option<Running> {
        let shown = self.now(running, Some(collection), now, None)?;
        shown.until?;
        let (offset, held_light) = match collection.mode {
            Mode::Sun => (0, Some(self.light_up(running, collection, now))),
            _ => (self.position(collection, running, now), None),
        };
        Some(Running { showing: running.showing.clone(), since: now, offset, held_light, stays: Some(shown.slot) })
    }

    /// The rhythm runs again: from the picture that stayed, or with the light of the day.
    pub fn gone_on(running: &Running, now: Date) -> Running {
        Running { since: now, held_light: None, stays: None, ..running.clone() }
    }

    /// Sun: the light that is up, which isn't the day's own after a skip.
    pub fn light_up(&self, running: &Running, collection: &WallpaperCollection, now: Date) -> SunLight {
        if let Some(light) = running.held_light.filter(|_| Self::staying(running, collection).is_some()) {
            return light;
        }
        self.held(running, &collection.sun, now).unwrap_or_else(|| self.light(&collection.sun, now)).light
    }

    fn held(&self, running: &Running, setup: &SunSetup, now: Date) -> Option<LightSpan> {
        let held = running.held_light?;
        self.upcoming(held, setup, running.since).filter(|span| now < span.end)
    }

    /// `collection` is what `running.showing` points at; pictures that no longer exist are left out before calling this.
    /// `focus` is always `None` in Freshcoat.
    pub fn now(&self, running: &Running, collection: Option<&WallpaperCollection>, now: Date, focus: Option<&str>) -> Option<Now> {
        if let Showing::Picture(id) = &running.showing {
            return Some(Now::still(PictureSlot::new(id.clone())));
        }
        let collection = collection?;
        if let Some(rule) = focus.and_then(|focus| collection.focus.iter().find(|rule| rule.focus == focus)) {
            return Some(Now::still(PictureSlot::new(rule.picture.clone())));
        }
        if let Some(slot) = Self::staying(running, collection) {
            return Some(Now::still(slot.clone()));
        }
        match collection.mode {
            Mode::Single => collection.single.as_ref().or(collection.pictures.first()).map(|id| Now::still(PictureSlot::new(id.clone()))),
            Mode::Interval if collection.pictures.len() <= 1 => {
                collection.pictures.first().map(|id| Now::still(PictureSlot::new(id.clone())))
            }
            Mode::Interval => {
                let ticks = self.ticks(&collection.interval, running.since, now);
                let position = running.offset.saturating_add(ticks.count);
                Some(Now {
                    slot: PictureSlot::new(Self::picture(collection, position)?),
                    until: Some(ticks.next),
                    next: Self::picture(collection, position.saturating_add(1)).map(PictureSlot::new),
                })
            }
            Mode::Sun => {
                let natural = self.light(&collection.sun, now);
                let held = running.held_light.filter(|held| *held != natural.light);
                let shown = held.and_then(|_| self.held(running, &collection.sun, now)).unwrap_or(natural);
                Some(Now { slot: collection.sun_slot(shown.light)?, until: Some(shown.end), next: collection.sun_slot(shown.light.next()) })
            }
        }
    }

    /// The first time `light` runs after `since`, or the time it is running then. Before dawn that began yesterday.
    fn upcoming(&self, light: SunLight, setup: &SunSetup, since: Date) -> Option<LightSpan> {
        self.coming(setup, since).find(|span| span.light == light)
    }

    /// The same picture stays up when a running collection gets other pictures or another rhythm.
    pub fn rebased(&self, running: &Running, old: &WallpaperCollection, new: &WallpaperCollection, now: Date) -> Running {
        let is_this = matches!(&running.showing, Showing::Collection(id) if *id == new.id);
        let both_run = old.mode == Mode::Interval && new.mode == Mode::Interval && !new.pictures.is_empty();
        if is_this && running.stays.is_some() && (old.mode != new.mode || Self::staying(running, new).is_none() && !both_run) {
            // Another rhythm was chosen, or what stayed is gone.
            return Self::gone_on(running, now);
        }
        if !is_this || !both_run || (old.pictures == new.pictures && old.interval == new.interval) {
            return running.clone();
        }
        let ticks = self.ticks(&old.interval, running.since, now);
        let position = self.position(old, running, now);
        let Some(shown) = Self::picture(old, position) else { return running.clone() };
        let order = Self::order(&new.pictures, new.interval.random, 0, &new.id);
        // Taken out itself: the one that moved up to its place.
        let offset = order.iter().position(|id| *id == shown).map_or_else(|| position.max(0) % order.len() as i64, |index| index as i64);
        let stays = running.stays.clone().filter(|_| Self::staying(running, new).is_some());
        let at = |since: Date| Running { showing: running.showing.clone(), since, offset, held_light: None, stays: stays.clone() };
        if running.stays.is_some() {
            return at(now);
        }
        if old.interval.minutes != new.interval.minutes || old.interval.day_start != new.interval.day_start {
            return at(now);
        }
        if ticks.count == 0 {
            return at(running.since);
        }
        at(self.later(&old.interval, ticks.next, -1))
    }

    /// Skip: the next picture now, with a full interval ahead of it, or the next light that
    /// looks different until the day has caught up. `running` as it is when nothing else would come.
    pub fn skipped(&self, running: &Running, collection: &WallpaperCollection, now: Date) -> Running {
        match collection.mode {
            Mode::Interval if collection.pictures.len() > 1 => {
                let offset = self.position(collection, running, now).saturating_add(1);
                Running { offset, ..Running::new(running.showing.clone(), now) }
            }
            Mode::Single | Mode::Interval => running.clone(),
            Mode::Sun => {
                let shown = self.light_up(running, collection, now);
                // In dark mode several lights can show the night.
                let looks = collection.sun_slot(shown);
                let next = std::iter::successors(Some(shown.next()), |light| Some(light.next()))
                    .take(5)
                    .find(|l| collection.sun_slot(*l) != looks);
                match next {
                    Some(light) => Running { held_light: Some(light), ..Running::new(running.showing.clone(), now) },
                    None => running.clone(),
                }
            }
        }
    }
}

fn days_on(day: civil::Date, days: i64) -> civil::Date {
    day.saturating_add(days.clamp(-3_000_000, 3_000_000).days())
}

fn stable_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3))
}
