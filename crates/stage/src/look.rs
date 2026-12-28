//! What the window shows, and the line that says so.

use freshcoat_kit::{Date, Mode, PictureID, PictureSlot, Recipe, SunLight, WallpaperCollection};
use freshcoat_model::{DarkText, Film, FilmTile, HomeText, WallpaperModel};
use gpui::{App, SharedString};

use crate::{
    day,
    page::{Scene, StagePage},
    turn::{Turn, turn},
};

/// `key` stays the same while only a number in the text runs.
pub(crate) struct Line {
    pub key: SharedString,
    pub text: SharedString,
}

impl Line {
    fn new(text: impl Into<SharedString>) -> Self {
        let text = text.into();
        Self { key: text.clone(), text }
    }
}

const ON_AND_STAYS: &str = "on your desktop until you go on";

impl StagePage {
    /// The picture under the mouse, or else the one a click keeps.
    pub(crate) fn looked_at(&self) -> Option<&PictureID> {
        self.pointed.as_ref().or(self.pinned.as_ref())
    }

    pub(crate) fn light_looked_at(&self) -> Option<SunLight> {
        self.pointed_light.or(self.light)
    }

    /// The minute the pointer stands at while it is away from now.
    pub(crate) fn minute(&self) -> Option<f32> {
        self.track.pointer.map(|pointer| day::wrap(pointer.at()))
    }

    pub(crate) fn on_stage(&self, scene: &Scene, cx: &App) -> Option<PictureSlot> {
        let model = self.model.read(cx);
        if scene.is_empty() {
            return None;
        }
        if scene.is_sun() {
            if let Some(id) = &self.pointed {
                return Some(PictureSlot::new(id.clone()));
            }
            if let Some(light) = self.pointed_light {
                return scene.all.sun_slot(light);
            }
            // Where the pointer is, the window shows what the desktop would: Night in place of a light that waits.
            if let Some(minute) = self.minute() {
                return seen(model, scene, self.asks_dark).sun_slot(day::light_at(minute, &self.track.shown));
            }
            if let Some(light) = self.light {
                return scene.all.sun_slot(light);
            }
        } else if let Some(id) = self.looked_at() {
            return Some(PictureSlot::new(id.clone()));
        }
        let now = model.slot_now(&scene.all);
        if !self.asks_dark || scene.waiting.is_now { now } else { in_dark(model, &scene.all, now) }
    }

    /// The film of the round that runs, by picture.
    pub(crate) fn film(&self, scene: &Scene, cx: &App) -> Vec<FilmTile> {
        let model = self.model.read(cx);
        let showing = freshcoat_kit::Showing::Collection(self.id.clone());
        let main = model.main_display().id;
        let mut displays = std::iter::once(&main).chain(model.displays().iter().map(|display| &display.id));
        let running = displays.find_map(|id| model.running(Some(id)).filter(|running| running.showing == showing));
        let (Some(running), Some(shown)) = (running, model.shown(&scene.all)) else { return Vec::new() };
        let collection = model.on_desktop(&scene.all);
        if collection.mode != Mode::Interval {
            return Vec::new();
        }
        let film = Film { collection: &collection, running, shown: &shown, now: model.now(), schedule: &model.schedule() };
        film.interval(&|id| model.picture(id).map(|picture| picture.name.clone()).unwrap_or_default())
    }

    pub(crate) fn line(&self, scene: &Scene, cx: &App) -> Line {
        let model = self.model.read(cx);
        if scene.is_empty() {
            return Line::new("Nothing in here yet.");
        }
        if let Some(problem) = self.problem(scene, model) {
            return Line::new(problem);
        }
        let mut line = match scene.all.mode {
            Mode::Sun => self.sun_line(scene, model),
            Mode::Interval => self.interval_line(scene, cx),
            Mode::Single => self.single_line(scene, model),
        };
        let shown = self.on_stage(scene, cx).and_then(|slot| model.recipe(&slot));
        if let Some(lack) = shown.and_then(|recipe| model.lack(&recipe)) {
            line.text = format!("{}. {}", line.text, lack.words()).into();
        }
        line
    }

    /// Why macOS doesn't show it, although it is set.
    fn problem(&self, scene: &Scene, model: &WallpaperModel) -> Option<String> {
        if !scene.is_running || self.looked_at().is_some() || self.minute().is_some() || self.light_looked_at().is_some() {
            return None;
        }
        let shows = |id: &String| model.collection_showing(Some(id)).is_some_and(|showing| showing.id == self.id);
        model.status()?.displays.iter().filter(|(id, _)| shows(id)).find_map(|(_, shown)| shown.problem.clone())
    }

    fn sun_line(&self, scene: &Scene, model: &WallpaperModel) -> Line {
        let text = HomeText::new(model.zone().clone());
        if let Some(id) = &self.pointed {
            return Line::new(format!("{}, not in any light", name_of(model, id)));
        }
        if let Some(minute) = self.minute().filter(|_| self.pointed_light.is_none()) {
            let light = day::light_at(minute, &self.track.shown);
            let waits = scene.waiting.lights.contains(&light);
            let name = if waits { format!("Night in place of {}", light.title()) } else { light.title().to_owned() };
            return Line { text: format!("{name}, {}", day::text(minute)).into(), key: format!("at {name}").into() };
        }
        if let Some(light) = self.light_looked_at() {
            let start = self.track.shown[light as usize];
            let end = self.track.shown.get(light as usize + 1).unwrap_or(&self.track.shown[0]);
            let text = format!("{}, {} to {}", light.title(), day::text(start), day::text(*end));
            return Line { text: text.into(), key: light.title().into() };
        }
        let Turn { light, stands_in_for, until, next } = turn(&scene.all, model);
        let until = until.map(|until| text.moment(until, model.now()));
        let name = match stands_in_for {
            Some(other) => format!("Night, in place of {}", other.title()),
            None => light.title().to_owned(),
        };
        Line::new(match (scene.is_running, until, next) {
            _ if scene.stays.is_some() => format!("{name}, {ON_AND_STAYS}"),
            (true, Some(until), _) => format!("{name}, on your desktop until {until}"),
            (true, None, _) => format!("{name}, on your desktop all day"),
            (false, Some(until), Some(next)) => format!("{name} until {until}, then {}", next.title()),
            (false, ..) => format!("{name} all day"),
        })
    }

    fn interval_line(&self, scene: &Scene, cx: &App) -> Line {
        let model = self.model.read(cx);
        let (all, count) = (&scene.all, scene.all.pictures.len());
        let now = model.shown(all);
        let looked = self.looked_at();
        let Some(id) = looked.cloned().or(self.on_stage(scene, cx).map(|slot| slot.picture)) else { return Line::new("") };
        let name = name_of(model, &id);
        let is_up = now.as_ref().is_some_and(|now| now.slot.picture == id);
        if let Some(now) = now.filter(|_| is_up) {
            let until = now.until.map(|until| HomeText::new(model.zone().clone()).moment(until, model.now()));
            return Line::new(match until {
                Some(until) => format!("{name}, on your desktop until {until}"),
                None if scene.stays.is_some() => format!("{name}, {ON_AND_STAYS}"),
                None if model.is_standing_in(all) => format!("{name}, on your desktop while macOS is dark"),
                None => format!("{name}, on your desktop until you add another"),
            });
        }
        if scene.waiting.is_now && scene.waiting.pictures.contains(&id) {
            return Line::new(format!("{name}, waits until it is light"));
        }
        let place = all.pictures.iter().position(|other| *other == id).unwrap_or(0) + 1;
        let time = self.film(scene, cx).into_iter().find(|tile| tile.slot.picture == id).and_then(|tile| tile.time);
        Line::new(match time {
            Some(time) if time.contains(' ') => format!("{name}, {place} of {count}, {time}"),
            Some(time) => format!("{name}, {place} of {count}, at {time}"),
            None if count == 1 => format!("{name}, the only one in here"),
            None => format!("{name}, {place} of {count}"),
        })
    }

    fn single_line(&self, scene: &Scene, model: &WallpaperModel) -> Line {
        let (all, waiting) = (&scene.all, &scene.waiting);
        let chosen = all.single.as_ref().or(all.pictures.first());
        let looked = self.looked_at();
        let Some(id) = looked.or(if self.asks_dark || waiting.is_now { waiting.up.as_ref() } else { chosen }) else {
            return Line::new("");
        };
        let name = name_of(model, id);
        let is_up = model.shown(all).is_some_and(|now| now.slot.picture == *id);
        if is_up && waiting.up.as_ref() == chosen && looked.is_none_or(|looked| Some(looked) == chosen) {
            return Line::new(format!("{name}, on your desktop until you change it"));
        }
        let chosen_name = chosen.map(|id| name_of(model, id));
        let words = DarkText::single(looked.map(String::as_str), chosen.map(String::as_str), waiting, chosen_name.as_deref());
        Line::new(format!("{name}, {words}"))
    }
}

/// The collection as the desktop would have it, also while you only ask what dark mode would do.
fn seen(model: &WallpaperModel, scene: &Scene, asks_dark: bool) -> WallpaperCollection {
    if asks_dark && !scene.waiting.is_now {
        let all = WallpaperCollection { dark_only: true, ..scene.all.clone() };
        return all.in_dark(|slot| model.slot_is_dark(slot) == Some(true));
    }
    model.on_desktop(&scene.all)
}

/// What dark mode would leave of `now`, or put up instead.
fn in_dark(model: &WallpaperModel, all: &WallpaperCollection, now: Option<PictureSlot>) -> Option<PictureSlot> {
    let dark = WallpaperCollection { dark_only: true, ..all.clone() }.in_dark(|slot| model.slot_is_dark(slot) == Some(true));
    match all.mode {
        Mode::Single => dark.single.or(dark.pictures.into_iter().next()).map(PictureSlot::new),
        Mode::Interval => {
            let now = now?;
            if dark.pictures.contains(&now.picture) {
                return Some(now);
            }
            let at = all.pictures.iter().position(|id| *id == now.picture).unwrap_or(0);
            let next = all.pictures[at..].iter().chain(&all.pictures[..at]).find(|id| dark.pictures.contains(id));
            next.cloned().map(PictureSlot::new)
        }
        Mode::Sun => dark.sun_slot(turn(all, model).light),
    }
}

pub(crate) fn name_of(model: &WallpaperModel, id: &str) -> String {
    model.picture(id).map(|picture| picture.name.clone()).unwrap_or_default()
}

/// Under every picture of an interval: when it comes. Not running yet, how long after the first.
pub(crate) fn times(
    collection: &WallpaperCollection,
    film: &[FilmTile],
    waits: &[PictureID],
    names: impl Fn(&str) -> String,
) -> Vec<(String, bool)> {
    let interval = collection.interval.in_range();
    let runs: Vec<&PictureID> = collection.pictures.iter().filter(|id| !waits.contains(id)).collect();
    collection
        .pictures
        .iter()
        .map(|id| {
            if waits.contains(id) {
                return ("waits".to_owned(), false);
            }
            if let Some(tile) = film.iter().find(|tile| tile.slot.picture == *id) {
                return match &tile.time {
                    Some(time) => (short_day(time, interval.minutes), tile.is_current),
                    None if tile.is_current => ("now".to_owned(), true),
                    None => ("later".to_owned(), false),
                };
            }
            let at = runs.iter().position(|other| *other == id).unwrap_or(0) as i64;
            let text = match at {
                _ if interval.random || runs.len() < 2 => names(id),
                0 => "first".to_owned(),
                at => format!("+{}", span(interval.minutes * at, interval.minutes % DAY == 0)),
            };
            (text, false)
        })
        .collect()
}

const DAY: i64 = 1440;

/// "45 min", "1 h 30 min", "22 h", then "1 d", "1 d 2 h". With a rhythm of `whole` days "1 day", "3 days".
fn span(minutes: i64, whole: bool) -> String {
    match (minutes / DAY, minutes % DAY / 60, minutes % 60) {
        (1, ..) if whole => "1 day".to_owned(),
        (days, ..) if whole => format!("{days} days"),
        (0, 0, minutes) => format!("{minutes} min"),
        (0, hours, 0) => format!("{hours} h"),
        (0, hours, minutes) => format!("{hours} h {minutes} min"),
        (days, 0, 0) => format!("{days} d"),
        (days, 0, minutes) => format!("{days} d {minutes} min"),
        (days, hours, 0) => format!("{days} d {hours} h"),
        // Under a tile there is no room for the third unit.
        (days, hours, minutes) => format!("{days} d {hours} h {minutes}"),
    }
}

/// "tomorrow 09:00" is too long under a small tile, and with a rhythm of days all of them have the same hour.
fn short_day(time: &str, minutes: i64) -> String {
    let Some((day, clock)) = time.rsplit_once(' ') else { return time.to_owned() };
    if minutes >= 1440 {
        return day.to_owned();
    }
    let short = |word: &str| word.chars().take(3).collect::<String>();
    match day.split_once(' ') {
        Some((date, month)) => format!("{date} {} {clock}", short(month)),
        None if day == "tomorrow" => format!("tmw {clock}"),
        None => format!("{} {clock}", short(day)),
    }
}

/// A light's picture, also while another one is held over it.
pub(crate) fn lit(model: &WallpaperModel, collection: &WallpaperCollection, light: SunLight) -> Option<Recipe> {
    collection.sun_slot(light).and_then(|slot| model.recipe(&slot))
}

/// The minutes of the day `now` is at.
pub(crate) fn minute_of(day: &day::DayStarts, now: Date) -> f32 {
    day::wrap(day.minute(now))
}

#[cfg(test)]
mod tests {
    use freshcoat_kit::{IntervalSetup, Running, Showing};

    use super::*;

    fn collection(count: usize, minutes: i64) -> WallpaperCollection {
        let pictures: Vec<String> = (0..count).map(|index| index.to_string()).collect();
        WallpaperCollection { interval: IntervalSetup::new(minutes), ..WallpaperCollection::new("", pictures) }
    }

    fn words(collection: &WallpaperCollection, film: &[FilmTile], waits: &[&str]) -> Vec<String> {
        let waits: Vec<String> = waits.iter().map(|id| (*id).to_owned()).collect();
        times(collection, film, &waits, |id| format!("Picture {id}")).into_iter().map(|(text, _)| text).collect()
    }

    #[test]
    fn before_it_is_set_the_times_count_from_the_first() {
        assert_eq!(words(&collection(4, 120), &[], &[]), ["first", "+2 h", "+4 h", "+6 h"]);
        assert_eq!(words(&collection(4, 120), &[], &["1"]), ["first", "waits", "+2 h", "+4 h"]);
        assert_eq!(words(&collection(1, 120), &[], &[]), ["Picture 0"]);
        assert_eq!(words(&collection(4, 1440), &[], &[]), ["first", "+1 day", "+2 days", "+3 days"]);
    }

    #[test]
    fn a_rhythm_out_of_range_counts_on() {
        let mut far = collection(4, 1);
        far.interval.minutes = i64::MAX;
        assert_eq!(words(&far, &[], &[]), ["first", "+36525 days", "+73050 days", "+109575 days"]);
    }

    #[test]
    fn a_long_row_goes_on_in_days_and_hours() {
        assert_eq!(words(&collection(15, 120), &[], &[])[11..], ["+22 h", "+1 d", "+1 d 2 h", "+1 d 4 h"]);
        let spans = [30, 90, 1470, 1530, 10_200].map(|minutes| span(minutes, false));
        assert_eq!(spans, ["30 min", "1 h 30 min", "1 d 30 min", "1 d 1 h 30", "7 d 2 h"]);
    }

    #[test]
    fn a_time_on_another_day_stays_short() {
        let tile = |id: &str, time: &str| FilmTile {
            id: id.into(),
            slot: PictureSlot::new(id),
            title: String::new(),
            time: Some(time.into()),
            is_current: time == "now",
            run: Some(Running::new(Showing::Collection("a".into()), freshcoat_kit::now())),
        };
        let film = [tile("0", "now"), tile("1", "18:27"), tile("2", "tomorrow 18:27"), tile("3", "Thursday 18:27")];
        assert_eq!(words(&collection(4, 720), &film, &[]), ["now", "18:27", "tmw 18:27", "Thu 18:27"]);
        assert_eq!(short_day("30 December 08:27", 720), "30 Dec 08:27");
        assert_eq!(words(&collection(4, 1440), &film, &[])[2..], ["tomorrow", "Thursday"]);
    }
}
