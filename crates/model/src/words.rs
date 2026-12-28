//! The sentences several pages say.

use freshcoat_desktop::DesktopProblem;
use freshcoat_kit::{
    Date, DisplayInfo, IntervalSetup, Mode, PhotoBase, PhotoBaseSource, Showing, SunLight, WallpaperCollection, seconds_between,
};
use freshcoat_render::MacAccent;
use freshcoat_ui::Icon;
use jiff::tz::TimeZone;

use crate::WallpaperModel;

/// The sentences on the main page, and what a collection holds in words.
#[derive(Clone)]
pub struct HomeText {
    pub zone: TimeZone,
}

impl HomeText {
    pub const SINGLE: &str = "Stays until you change it";
    /// A collection whose rhythm waits.
    pub const STAYS: &str = "Stays until you go on";
    pub const EMPTY: &str = "No pictures in it yet";
    pub const STAND_IN: &str = "Stays while macOS is dark";
    pub const SHUFFLE: &str = "A new picture with every press. Keep the ones you like.";

    pub fn new(zone: TimeZone) -> Self {
        Self { zone }
    }

    /// "17:35"
    pub fn clock(&self, date: Date) -> String {
        date.to_zoned_datetime(self.zone.clone()).strftime("%H:%M").to_string()
    }

    /// "17:35", and the day with it when it isn't today's: "tomorrow 18:00", "Monday 09:00", "30 December 09:00". In the next
    /// fifteen hours, as long as a winter night, the clock is enough.
    pub fn moment(&self, date: Date, now: Date) -> String {
        const SOON: f64 = 15.0 * 3600.0;
        let clock = self.clock(date);
        let there = self.day(date);
        match (there - self.day(now)).get_days() {
            ..=0 => clock,
            1 if seconds_between(now, date) < SOON => clock,
            1 => format!("tomorrow {clock}"),
            2..7 => format!("{} {clock}", there.strftime("%A")),
            _ => format!("{} {clock}", there.strftime("%-d %B")),
        }
    }

    /// `moment` for the small pictures that come next: "07:49" for a whole day, in which that can only be one moment, then
    /// "Wed 07:49", and after a week "30 Dec".
    pub fn brief(&self, date: Date, now: Date) -> String {
        const DAY: f64 = 24.0 * 3600.0;
        let there = self.day(date);
        match seconds_between(now, date) {
            ..DAY => self.clock(date),
            _ if (there - self.day(now)).get_days() < 7 => format!("{} {}", there.strftime("%a"), self.clock(date)),
            _ => there.strftime("%-d %b").to_string(),
        }
    }

    fn day(&self, date: Date) -> jiff::civil::Date {
        date.to_zoned_datetime(self.zone.clone()).date()
    }

    /// "today", "yesterday", "Monday", "3 December": since when something is so.
    pub fn since(&self, date: Date, now: Date) -> String {
        let there = self.day(date);
        match (self.day(now) - there).get_days() {
            ..=0 => "today".to_owned(),
            1 => "yesterday".to_owned(),
            2..7 => there.strftime("%A").to_string(),
            _ => there.strftime("%-d %B").to_string(),
        }
    }

    /// "Left alone since today"
    pub fn alone(&self, since: Date, now: Date) -> String {
        format!("Left alone since {}", self.since(since, now))
    }

    /// "Sunset until 17:35, then Night"
    pub fn sun(&self, light: SunLight, until: Date, now: Date) -> String {
        format!("{} until {}, then {}", light.title(), self.moment(until, now), light.next().title())
    }

    /// "Until 18:27, then Quiet Sun"
    pub fn interval(&self, until: Option<Date>, next: Option<&str>, now: Date) -> String {
        let Some(until) = until else { return "Stays until you add another picture".to_owned() };
        let until = format!("Until {}", self.moment(until, now));
        next.map_or(until.clone(), |next| format!("{until}, then {next}"))
    }

    /// "Skip to Night"
    pub fn skip(next: Option<&str>) -> String {
        next.map_or("Skip".to_owned(), |next| format!("Skip to {}", Self::short(next, 22)))
    }

    pub fn short(name: &str, limit: usize) -> String {
        if name.chars().count() <= limit {
            return name.to_owned();
        }
        let start: String = name.chars().take(limit.saturating_sub(1)).collect();
        format!("{}…", start.trim())
    }

    /// "from Glass Works, until 18:27", "from Posters on MacBook Pro, until 09:00". A lone picture: "until you change it".
    pub fn from(collection: Option<&str>, display: Option<&str>, when: &str) -> String {
        // What comes last tells when, and must not fall off the end.
        let collection = collection.map(|name| Self::short(name, 30));
        match (collection, display) {
            (Some(collection), Some(display)) => format!("from {collection} on {display}, {when}"),
            (Some(collection), None) => format!("from {collection}, {when}"),
            (None, Some(display)) => format!("on {display}, {when}"),
            (None, None) => when.to_owned(),
        }
    }

    /// "14, every 2 h", "with the sun", "one of 7": the line under a collection's name.
    pub fn rhythm(collection: &WallpaperCollection, count: usize) -> String {
        match (collection.mode, count) {
            (_, 0) => "no pictures yet".to_owned(),
            (Mode::Sun, _) => "with the sun".to_owned(),
            (_, 1) => "one picture".to_owned(),
            (Mode::Interval, _) => format!("{count}, {}", collection.interval.text()),
            (Mode::Single, _) => format!("one of {count}"),
        }
    }

    /// Under a display on the stage. While nothing is set there, the picture on it is only what it could show.
    pub fn shown(text: &ScreenText, is_set: bool) -> &str {
        text.problem.as_deref().unwrap_or(if is_set { &text.title } else { "Not set yet" })
    }

    /// After "Leave my desktop alone". `own` is your wallpaper from before, by display, and what stands in its way.
    pub fn left_alone(own: &[(String, Option<DesktopProblem>)]) -> String {
        let rest = match own.first() {
            Some(_) if own.iter().any(|(_, problem)| problem.is_none()) => "Its last picture is still up.".to_owned(),
            Some((_, Some(problem))) => problem.to_string(),
            _ => "The last picture stays until you choose another in System Settings.".to_owned(),
        };
        format!("Freshcoat leaves your desktop alone. {rest}")
    }

    /// How putting your own wallpaper back went, by display.
    pub fn own_back(done: &[(String, Result<(), DesktopProblem>)], displays: &[DisplayInfo]) -> String {
        let failed: Vec<_> = done.iter().filter_map(|(display, done)| Some((display, done.as_ref().err()?))).collect();
        let Some((_, problem)) = failed.first() else {
            return if done.is_empty() { "Freshcoat doesn't know what was there before." } else { "Your own wallpaper is back." }
                .to_owned();
        };
        if failed.len() == done.len() {
            return problem.to_string();
        }
        let name = |id: &str| displays.iter().find(|display| display.id == id).map_or("another display", |display| &display.name);
        let names: Vec<_> = failed.iter().map(|(display, _)| name(display)).collect();
        format!("Your own wallpaper is back, but not on {}. {problem}", names.join(" and "))
    }

    /// "11 collections, 78 pictures"
    pub fn library(collections: usize, pictures: usize) -> String {
        if collections == 0 {
            return "None yet".to_owned();
        }
        let many = |count: usize, what: &str| format!("{count} {what}{}", if count == 1 { "" } else { "s" });
        format!("{}, {}", many(collections, "collection"), many(pictures, "picture"))
    }

    /// `picture` is the one the stage takes apart. None: a fresh one. `has_ideas`: some of its strips only show what could go on top.
    pub fn studio(picture: Option<&str>, has_ideas: bool) -> String {
        let more = match picture.map(|name| Self::short(name, 24)) {
            Some(name) if has_ideas => format!("Try one on {name}."),
            Some(name) => format!("This is {name}."),
            None => "Change every one.".to_owned(),
        };
        format!("Pictures are made of layers. {more}")
    }

    pub fn photos(copying: bool) -> &'static str {
        if copying { "Copying…" } else { "Drop a photo or video anywhere to see it in twelve finishes." }
    }

    /// Under the photo on the stage, while it is shown without a finish.
    pub fn origin(photo: &PhotoBase) -> &'static str {
        if matches!(photo.source, PhotoBaseSource::Mac(_)) { "Comes with macOS" } else { "Your newest photo" }
    }

    /// "Two screens, the same on both"
    pub fn screens(displays: &[DisplayInfo], separate: bool, is_set: bool) -> String {
        let count = displays.len();
        if count < 2 {
            let only = displays.first().map(|display| format!("{}, {}", display.name, display.size.text()));
            return only.unwrap_or_else(|| "No screen connected".to_owned());
        }
        let number = ["Two", "Three", "Four", "Five", "Six"].get(count - 2).map_or(count.to_string(), |word| (*word).to_owned());
        let what = match (is_set, separate, count) {
            (false, ..) => "nothing set yet",
            (true, true, _) => "one each",
            (true, false, 2) => "the same on both",
            (true, false, _) => "the same on all",
        };
        format!("{number} screens, {what}")
    }
}

/// "every 2 h", "with the sun", "one picture", and its icon. None is a lone picture.
pub fn rhythm_label(collection: Option<&WallpaperCollection>) -> (Icon, String) {
    match collection {
        Some(collection) if collection.mode == Mode::Interval => (mode_icon(Mode::Interval), collection.interval.text()),
        Some(collection) if collection.mode == Mode::Sun => (mode_icon(Mode::Sun), "with the sun".to_owned()),
        _ => (mode_icon(Mode::Single), "one picture".to_owned()),
    }
}

/// "every 30 minutes", "every hour", "every day": where there is room for whole words.
pub fn every(interval: &IntervalSetup) -> String {
    let some = |count: i64, one: &str| if count == 1 { format!("every {one}") } else { format!("every {count} {one}s") };
    match interval.in_range().minutes {
        minutes if minutes % 1440 == 0 => some(minutes / 1440, "day"),
        minutes if minutes % 60 == 0 => some(minutes / 60, "hour"),
        minutes if minutes < 60 => some(minutes, "minute"),
        _ => interval.text(),
    }
}

pub fn mode_icon(mode: Mode) -> Icon {
    match mode {
        Mode::Single => Icon::Photo,
        Mode::Interval => Icon::Timer,
        Mode::Sun => Icon::Sun,
    }
}

/// What a display shows, in words.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenText {
    pub title: String,
    pub icon: Icon,
    pub rhythm: String,
    /// "next one at 09:00"
    pub next: Option<String>,
    pub problem: Option<String>,
}

impl ScreenText {
    pub fn new(display: &str, model: &WallpaperModel) -> Self {
        let problem = model.status().and_then(|status| status.displays.get(display)).and_then(|shown| shown.problem.clone());
        let text = |title: Option<&str>, or: &str, mode: Option<Mode>, rhythm: &str| Self {
            title: title.unwrap_or(or).to_owned(),
            icon: mode_icon(mode.unwrap_or(Mode::Single)),
            rhythm: rhythm.to_owned(),
            next: None,
            problem: problem.clone(),
        };
        let Some(running) = model.running(Some(display)) else {
            if let Some(since) = model.left_alone_at() {
                let left = model.left_over(Some(display)).map(|left| left.name);
                let said = HomeText::new(model.zone().clone()).alone(since, model.now());
                return text(left.as_deref(), "Your own wallpaper", None, &said);
            }
            let first = model.collections().first();
            let name = first.map(|collection| collection.name.as_str());
            return text(name, "Your own wallpaper", first.map(|collection| collection.mode), "not set yet");
        };
        let title = model.title_of(&running.showing).map(str::to_owned).or_else(|| Some(model.left_over(Some(display))?.name));
        let title = title.as_deref();
        let collection = model.collection_showing(Some(display));
        let said = |rhythm: &str| text(title, "Deleted", collection.map(|collection| collection.mode), rhythm);
        let Some(now) = model.showing(Some(display)) else {
            let is_gone = model.title_of(&running.showing).is_none();
            return said(if is_gone { "deleted, its last picture stays" } else { "no pictures in it yet" });
        };
        if model.stays(Some(display)) {
            return said("stays until you go on");
        }
        let time = |until: Date| Self::time(until, model.now(), model.zone());
        match collection.map(|collection| collection.mode) {
            Some(Mode::Interval) => {
                Self { next: now.until.map(|until| format!("next one {}", time(until))), ..said(&rhythm_label(collection).1) }
            }
            Some(Mode::Sun) => {
                let next = now.until.zip(model.next_light(Some(display)));
                Self { next: next.map(|(until, light)| format!("{} {}", light.title(), time(until))), ..said("with the sun") }
            }
            Some(Mode::Single) | None => said("one picture"),
        }
    }

    /// "at 09:00", "tomorrow at 09:00", "on Saturday at 09:00"
    pub fn time(date: Date, now: Date, zone: &TimeZone) -> String {
        let text = HomeText::new(zone.clone());
        match text.moment(date, now).split_once(' ').map(|(day, _)| day) {
            None => format!("at {}", text.clock(date)),
            Some("tomorrow") => format!("tomorrow at {}", text.clock(date)),
            Some(_) => format!("on {} at {}", text.day(date).strftime("%A"), text.clock(date)),
        }
    }
}

/// The row of accents under an open collection.
pub struct AccentText;

impl AccentText {
    /// Whether the fitting accent needs no click: it is there already, or it comes when this collection is on the main display.
    /// Not when you picked another one for the picture that is up, and not from a second display.
    pub fn comes_by_itself(chosen: Option<MacAccent>, fitting: Option<MacAccent>, collection: &str, model: &WallpaperModel) -> bool {
        if !model.accent_follows() || chosen.is_none() || chosen != fitting {
            return false;
        }
        let showing = Showing::Collection(collection.to_owned());
        if !model.is_showing(&showing) {
            return true;
        }
        if model.running(None).is_none_or(|running| running.showing != showing) {
            return false;
        }
        // Until the engine has set this picture, the accent is still the last one's.
        let set = model.status().and_then(|status| status.displays.get(&model.main_display().id)?.slot.clone());
        chosen == model.accent() || set != model.showing(None).map(|now| now.slot)
    }

    /// What follows the accent's name in the row.
    pub fn after(chosen: MacAccent, fitting: Option<MacAccent>, current: Option<MacAccent>, comes: bool) -> &'static str {
        if current == Some(chosen) {
            " is the accent"
        } else if fitting != Some(chosen) {
            " as the accent"
        } else if comes {
            " comes with this picture"
        } else {
            " would fit as the accent"
        }
    }
}
