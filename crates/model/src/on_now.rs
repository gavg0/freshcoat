//! What is on, what comes next, and the words for both.

use std::collections::BTreeSet;

use freshcoat_kit::{
    Date, LightSpan, Mode, Now, PictureID, PictureSlot, Running, Schedule, Showing, SunLight, SunSetup, WallpaperCollection,
};
use gpui::Context;

use crate::{HomeText, WallpaperModel};

/// What the main display shows, or the first collection as if it were set while nothing is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnNow {
    pub showing: Option<Showing>,
    pub running: Option<Running>,
    /// As it runs now (`WallpaperModel::on_desktop`): for showing, never to save. None for a lone picture.
    pub collection: Option<WallpaperCollection>,
    /// None when there is nothing to show: an emptied collection, or no collections at all.
    pub now: Option<Now>,
    pub is_set: bool,
    /// Empty when there is nothing to show.
    pub title: String,
}

impl OnNow {
    pub fn mode(&self) -> Mode {
        self.collection.as_ref().map_or(Mode::Single, |collection| collection.mode)
    }

    /// Its rhythm waits.
    pub fn stays(&self) -> bool {
        self.running.as_ref().zip(self.collection.as_ref()).is_some_and(|(running, own)| Schedule::staying(running, own).is_some())
    }
}

/// One picture of a day or a round.
#[derive(Clone, Debug, PartialEq)]
pub struct FilmTile {
    pub id: String,
    pub slot: PictureSlot,
    pub title: String,
    /// "08:50", "now". None for pictures that don't follow a clock.
    pub time: Option<String>,
    pub is_current: bool,
    /// What makes this tile the one that is on.
    pub run: Option<Running>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BarText {
    pub title: String,
    pub line: String,
    /// The picture couldn't be put up, and the line says why.
    pub is_problem: bool,
}

type Name<'a> = &'a dyn Fn(&str) -> String;

/// A collection that runs, at a moment.
#[derive(Clone, Copy)]
pub struct Film<'a> {
    pub collection: &'a WallpaperCollection,
    pub running: &'a Running,
    pub shown: &'a Now,
    pub now: Date,
    pub schedule: &'a Schedule,
}

impl Film<'_> {
    /// The day the strip shows: dawn to the next dawn, with `now` in it. Before dawn that is still yesterday.
    pub fn day(setup: &SunSetup, now: Date, schedule: &Schedule) -> [LightSpan; 6] {
        schedule.day(setup, now)
    }

    /// Which light is up. A light you skipped to counts, although the day isn't there yet.
    pub fn light(setup: &SunSetup, running: &Running, shown: &Now, now: Date, schedule: &Schedule) -> SunLight {
        let natural = schedule.light(setup, now);
        if Some(natural.end) == shown.until { natural.light } else { running.held_light.unwrap_or(natural.light) }
    }

    fn text(&self) -> HomeText {
        HomeText::new(self.schedule.zone.clone())
    }

    /// Runs the same from now on, in a light that isn't the day's own.
    fn lit(&self, light: SunLight) -> Running {
        let natural = self.schedule.light(&self.collection.sun, self.now).light;
        Running { held_light: (light != natural).then_some(light), ..Running::new(self.running.showing.clone(), self.now) }
    }

    fn at(&self, offset: i64) -> Running {
        Running { offset, ..Running::new(self.running.showing.clone(), self.now) }
    }

    fn stays(&self) -> bool {
        Schedule::staying(self.running, self.collection).is_some()
    }

    /// When the light that is up is over the next time.
    fn after_this_light(&self) -> Date {
        let up = self.schedule.light_up(self.running, self.collection, self.now);
        let mut coming = self.schedule.coming(&self.collection.sun, self.now);
        coming.find(|span| span.light == up).map_or(self.now, |span| span.end)
    }

    fn position(&self) -> i64 {
        self.schedule.position(self.collection, self.running, self.now).max(0)
    }

    fn order(&self, round: i64) -> Vec<PictureID> {
        Schedule::order(&self.collection.pictures, self.collection.interval.random, round, &self.collection.id)
    }

    pub fn sun(&self) -> Vec<FilmTile> {
        let sun = &self.collection.sun;
        let current = Self::light(sun, self.running, self.shown, self.now, self.schedule);
        let text = self.text();
        let tile = |span: LightSpan| {
            let is_current = span.light == current;
            Some(FilmTile {
                id: span.light.title().to_owned(),
                slot: self.collection.sun_slot(span.light)?,
                title: span.light.title().to_owned(),
                time: Some(if is_current { "now".to_owned() } else { text.clock(span.start) }),
                is_current,
                run: Some(self.lit(span.light)),
            })
        };
        Self::day(sun, self.now, self.schedule).into_iter().filter_map(tile).collect()
    }

    /// The round that runs now, in its order, each with the time it comes up. In random order the ones that were on
    /// already come back at a time nobody knows yet.
    pub fn interval(&self, name: Name) -> Vec<FilmTile> {
        let count = self.collection.pictures.len() as i64;
        if count == 0 {
            return Vec::new();
        }
        let interval = &self.collection.interval;
        let (round, up) = (self.position() / count, self.position() % count);
        let text = self.text();
        let tile = |(index, id): (i64, PictureID)| {
            let comes = self.shown.until.filter(|_| index > up || !interval.random);
            let time = if index == up {
                (count > 1).then(|| "now".to_owned())
            } else {
                comes.map(|next| {
                    let steps = (index - up + count) % count - 1;
                    text.moment(self.schedule.later(interval, next, steps), self.now)
                })
            };
            FilmTile {
                id: format!("{index}-{id}"),
                title: name(&id),
                slot: PictureSlot::new(id),
                time,
                is_current: index == up,
                run: Some(self.at(round.saturating_mul(count).saturating_add(index))),
            }
        };
        (0..).zip(self.order(round)).map(tile).collect()
    }

    /// The lights after the one that is up, into the next day. One that looks like the one before it is no change.
    pub fn sun_next(&self) -> Vec<FilmTile> {
        // While a light stays, nobody knows when the others come.
        let stays = self.stays();
        let Some(until) = self.shown.until.or_else(|| stays.then(|| self.after_this_light())) else { return Vec::new() };
        let spans = self.schedule.coming(&self.collection.sun, until).take(SunLight::ALL.len() - 1);
        let (text, mut last) = (self.text(), self.shown.slot.clone());
        spans
            .filter_map(|span| {
                let slot = self.collection.sun_slot(span.light).filter(|slot| *slot != last)?;
                last = slot.clone();
                Some(FilmTile {
                    id: span.light.title().to_owned(),
                    slot,
                    title: span.light.title().to_owned(),
                    time: (!stays).then(|| text.brief(span.start, self.now)),
                    is_current: false,
                    run: Some(self.lit(span.light)),
                })
            })
            .collect()
    }

    /// The pictures after the one that is up, into the next round, each of them once.
    pub fn interval_next(&self, name: Name) -> Vec<FilmTile> {
        let count = self.collection.pictures.len() as i64;
        if count < 2 || self.shown.until.is_none() && !self.stays() {
            return Vec::new();
        }
        let text = self.text();
        let mut seen = BTreeSet::from([self.shown.slot.picture.clone()]);
        (1..count)
            .filter_map(|step| {
                let place = self.position().saturating_add(step);
                let id = self.order(place / count).into_iter().nth((place % count) as usize)?;
                if !seen.insert(id.clone()) {
                    return None;
                }
                let time = self.shown.until.map(|until| self.schedule.later(&self.collection.interval, until, step - 1));
                Some(FilmTile {
                    id: format!("{place}-{id}"),
                    title: name(&id),
                    slot: PictureSlot::new(id),
                    time: time.map(|time| text.brief(time, self.now)),
                    is_current: false,
                    run: Some(self.at(place)),
                })
            })
            .collect()
    }

    pub fn single(pictures: impl IntoIterator<Item = PictureID>, current: Option<&str>, name: Name) -> Vec<FilmTile> {
        let tile = |id: PictureID| FilmTile {
            title: name(&id),
            time: None,
            is_current: Some(id.as_str()) == current,
            run: None,
            slot: PictureSlot::new(id.clone()),
            id,
        };
        pictures.into_iter().map(tile).collect()
    }
}

impl WallpaperModel {
    /// What the main display shows, or the first collection as if it were on.
    pub fn on_now(&self) -> OnNow {
        if let Some(on) = self.on_display(None) {
            return on;
        }
        let sets: Vec<_> = self.collections().iter().map(|collection| self.on_desktop(collection)).collect();
        let first = sets.iter().find(|collection| !collection.pictures.is_empty()).or(sets.first());
        first.map_or(OnNow::default(), |first| self.as_if_on(&Showing::Collection(first.id.clone())))
    }

    /// What a display shows; None is the main one. Nothing while nothing is set there.
    pub fn on_display(&self, display: Option<&str>) -> Option<OnNow> {
        let running = self.running(display)?;
        Some(OnNow { is_set: true, ..self.on(running)? })
    }

    /// A picture or a collection as if it were put on now.
    pub fn as_if_on(&self, showing: &Showing) -> OnNow {
        self.on(&Running::new(showing.clone(), self.now())).unwrap_or_default()
    }

    fn on(&self, running: &Running) -> Option<OnNow> {
        let title = self.title_of(&running.showing)?.to_owned();
        let collection = match &running.showing {
            Showing::Collection(id) => self.collection(id).map(|collection| self.on_desktop(collection)),
            Showing::Picture(_) => None,
        };
        let now = self.now_of(running);
        Some(OnNow { showing: Some(running.showing.clone()), running: Some(running.clone()), collection, now, is_set: false, title })
    }

    fn name_of(&self, id: &str) -> String {
        self.picture(id).map(|picture| picture.name.clone()).unwrap_or_default()
    }

    /// Asks the film of what is on. None when there is nothing to show, or a lone picture.
    fn with_film<T>(&self, on: &OnNow, ask: impl FnOnce(Film) -> T) -> Option<T> {
        let (collection, running, shown) = (on.collection.as_ref()?, on.running.as_ref()?, on.now.as_ref()?);
        Some(ask(Film { collection, running, shown, now: self.now(), schedule: &self.schedule() }))
    }

    pub fn film(&self, on: &OnNow) -> Vec<FilmTile> {
        let Some(shown) = &on.now else { return Vec::new() };
        let name = |id: &str| self.name_of(id);
        let film = self.with_film(on, |film| match film.collection.mode {
            Mode::Sun => film.sun(),
            Mode::Interval => film.interval(&name),
            Mode::Single => Film::single(film.collection.pictures.clone(), Some(&shown.slot.picture), &name),
        });
        let library = || self.newest().into_iter().map(|picture| picture.id.clone());
        film.unwrap_or_else(|| Film::single(library(), Some(&shown.slot.picture), &name))
    }

    /// When it changes and to what, in a sentence.
    pub fn line(&self, on: &OnNow) -> String {
        let Some(shown) = on.now.as_ref().filter(|_| on.running.is_some()) else { return HomeText::EMPTY.to_owned() };
        let Some(collection) = &on.collection else { return HomeText::SINGLE.to_owned() };
        // `collection` has only what runs now: whether that is all of it, the stored one knows.
        if self.collection(&collection.id).is_some_and(|stored| self.is_standing_in(stored)) {
            return HomeText::STAND_IN.to_owned();
        }
        if on.stays() {
            return HomeText::STAYS.to_owned();
        }
        let text = HomeText::new(self.zone().clone());
        match collection.mode {
            Mode::Single => HomeText::SINGLE.to_owned(),
            Mode::Interval => {
                let next = shown.next.as_ref().and_then(|next| self.picture(&next.picture)).map(|next| next.name.as_str());
                text.interval(shown.until, next, self.now())
            }
            Mode::Sun => {
                let light = self.with_film(on, |film| Film::light(&collection.sun, film.running, shown, film.now, film.schedule));
                match light.zip(shown.until) {
                    Some((light, until)) => text.sun(light, until, self.now()),
                    None => HomeText::SINGLE.to_owned(),
                }
            }
        }
    }

    /// What comes after the picture that is up, in order. In a single collection nothing does: there it is what else you
    /// can put up. A lone picture has neither.
    pub fn up_next(&self, on: &OnNow) -> Vec<FilmTile> {
        if on.is_set { self.coming(on) } else { Vec::new() }
    }

    /// The same for what isn't on: how it would go on.
    pub fn coming(&self, on: &OnNow) -> Vec<FilmTile> {
        let name = |id: &str| self.name_of(id);
        let next = self.with_film(on, |film| match film.collection.mode {
            Mode::Sun => film.sun_next(),
            Mode::Interval => film.interval_next(&name),
            Mode::Single => {
                // In dark mode a bright one would only be saved: nothing on the desktop would change.
                let shows = |id: &PictureID| {
                    !self.is_dark() || !film.collection.dark_only || self.slot_is_dark(&PictureSlot::new(id.clone())) == Some(true)
                };
                let others = film.collection.pictures.iter().filter(|id| **id != film.shown.slot.picture && shows(id));
                Film::single(others.cloned(), None, &name)
            }
        });
        next.unwrap_or_default()
    }

    /// The name and the line in the On now bar.
    pub fn bar_text(&self, on: &OnNow) -> BarText {
        let plain = |title: &str, line: String| BarText { title: title.to_owned(), line, is_problem: false };
        let main = self.main_display();
        if !on.is_set {
            if let Some(left) = self.left_over(self.home_display().as_deref()) {
                let text = HomeText::new(self.zone().clone());
                let line = match left.alone {
                    Some(since) => format!("{}. {} is still up.", text.alone(since, self.now()), left.whose()),
                    None => format!("Deleted. {} stays until you set another.", left.whose()),
                };
                return plain(&left.name, line);
            }
            // The other display has something: only this one is still free.
            if self.state().separate && self.displays().iter().any(|display| self.running(Some(&display.id)).is_some()) {
                return plain(&format!("Nothing set on {} yet", main.name), "Freshcoat leaves it alone until you do.".to_owned());
            }
            return plain("Nothing set yet", "Freshcoat leaves your desktop alone until you do.".to_owned());
        }
        let Some(shown) = &on.now else { return plain(&on.title, HomeText::EMPTY.to_owned()) };
        let text = HomeText::new(self.zone().clone());
        let place = (self.state().separate && self.displays().len() > 1).then_some(main.name.as_str());
        let name = self.picture(&shown.slot.picture).map_or(on.title.as_str(), |picture| &picture.name);
        let problem = self.status().and_then(|status| status.displays.get(&main.id)?.problem.clone());
        let from = on.collection.as_ref().map(|collection| collection.name.as_str());
        let said = |title: &str, when: &str| BarText {
            title: title.to_owned(),
            is_problem: problem.is_some(),
            line: problem.clone().unwrap_or_else(|| HomeText::from(from, place, when)),
        };
        let until = shown.until.map(|until| format!("until {}", text.moment(until, self.now())));
        let Some(collection) = &on.collection else { return said(name, "until you change it") };
        let stored = self.collection(&collection.id);
        if stored.is_some_and(|stored| self.is_standing_in(stored)) {
            return said(name, "while macOS is dark");
        }
        let until = if on.stays() { Some("until you go on".to_owned()) } else { until };
        match collection.mode {
            Mode::Single => said(name, "until you change it"),
            Mode::Interval => said(name, until.as_deref().unwrap_or("the only picture in it")),
            Mode::Sun => {
                let light = self.with_film(on, |film| Film::light(&collection.sun, film.running, shown, film.now, film.schedule));
                let light = light.unwrap_or(SunLight::Night);
                // In dark mode the night stands in for a light that is too bright.
                let own = stored.and_then(|stored| self.usable(stored).sun_slot(light));
                if own.is_some_and(|own| own != shown.slot) {
                    return said(SunLight::Night.title(), &format!("in place of {}", light.title()));
                }
                said(light.title(), until.as_deref().unwrap_or("until you change it"))
            }
        }
    }

    /// What Skip goes to. None when there is nothing to skip.
    pub fn skip_target(&self, on: &OnNow) -> Option<String> {
        let next = on.now.as_ref().filter(|_| on.is_set)?.next.as_ref()?;
        match self.skipped(None)?.held_light {
            Some(light) => Some(light.title().to_owned()),
            None => Some(self.picture(&next.picture)?.name.clone()),
        }
    }

    /// The display the main page sets: every one, or the main one while each has its own.
    pub fn home_display(&self) -> Option<String> {
        self.state().separate.then(|| self.main_display().id)
    }

    /// Sets it on the main display. Displays with a picture of their own keep it, also one that isn't connected.
    pub fn set_home(&mut self, showing: Showing, cx: &mut Context<Self>) {
        self.set(showing, self.home_display().as_deref(), cx);
    }
}
