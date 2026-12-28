//! One picture of a collection: put up now, kept up while the rhythm waits, or let go again.

use freshcoat_kit::{Mode, PictureSlot, Running, Schedule, Showing, SunLight, WallpaperCollection};
use gpui::Context;

use super::WallpaperModel;
use crate::OnNow;

impl WallpaperModel {
    /// Whether the picture on a display stays although its collection would go on.
    pub fn stays(&self, on: Option<&str>) -> bool {
        let running = self.running(on).zip(self.collection_showing(on));
        running.is_some_and(|(running, own)| Schedule::staying(running, &self.on_desktop(own)).is_some())
    }

    /// How a display would run on if its picture stayed. None when nothing else would come anyway.
    fn stayed(&self, on: Option<&str>) -> Option<Running> {
        self.schedule().stayed(self.running(on)?, &self.on_desktop(self.collection_showing(on)?), self.now)
    }

    pub fn can_stay(&self, on: Option<&str>) -> bool {
        self.stayed(on).is_some()
    }

    /// "Stay with this one": the rhythm waits.
    pub fn stay(&mut self, on: Option<&str>, cx: &mut Context<Self>) {
        let Some(running) = self.stayed(on) else { return };
        if self.put_running(running, on, cx) {
            self.say_it_stays(on, cx);
        }
    }

    fn say_it_stays(&mut self, on: Option<&str>, cx: &mut Context<Self>) {
        if let (Some(own), Some(what)) = (self.collection_showing(on).map(|own| own.name.clone()), self.what_is_up(on)) {
            self.show_desktop_step(format!("{own} stays on {what}"), cx);
        }
    }

    /// "Go on": the rhythm runs again.
    pub fn go_on(&mut self, on: Option<&str>, cx: &mut Context<Self>) {
        let Some(running) = self.running(on).filter(|_| self.stays(on)) else { return };
        let running = Schedule::gone_on(running, self.now);
        if self.put_running(running, on, cx)
            && let Some(own) = self.collection_showing(on)
        {
            self.show_desktop_step(format!("{} goes on", own.name), cx);
        }
    }

    /// "Golden hour", "Coals": what is up on a display, as one would call it.
    fn what_is_up(&self, on: Option<&str>) -> Option<String> {
        let slot = self.showing(on)?.slot;
        match slot.light {
            Some(light) => Some(light.title().to_owned()),
            None => Some(self.picture(&slot.picture)?.name.clone()),
        }
    }

    /// Sun: the light the day has now, while another one is up because somebody skipped to it.
    pub fn light_of_day(&self, on: Option<&str>) -> Option<SunLight> {
        let own = self.on_desktop(self.collection_showing(on).filter(|own| own.mode == Mode::Sun)?);
        let (running, schedule) = (self.running(on)?, self.schedule());
        let (up, own_light) = (schedule.light_up(running, &own, self.now), schedule.light(&own.sun, self.now).light);
        (up != own_light && !self.stays(on) && own.sun_slot(up) != own.sun_slot(own_light)).then_some(own_light)
    }

    /// "Back to now": the light of the day again.
    pub fn back_to_day(&mut self, on: Option<&str>, cx: &mut Context<Self>) {
        let (Some(light), Some(running)) = (self.light_of_day(on), self.running(on)) else { return };
        let running = Schedule::gone_on(running, self.now);
        if self.put_running(running, on, cx) {
            self.show_desktop_step(format!("Back to {}", light.title()), cx);
        }
    }

    /// Runs a collection at one of its pictures or lights, on every display, or on `on` while each has its own, and says so.
    pub fn run(&mut self, running: Running, on: Option<&str>, cx: &mut Context<Self>) {
        if self.put_running(running, on, cx) {
            self.say_it_is_on(on, cx);
        }
    }

    pub fn skip(&mut self, on: Option<&str>, cx: &mut Context<Self>) {
        if let Some(skipped) = self.skipped(on) {
            self.run(skipped, on, cx);
        }
    }

    fn say_it_is_on(&mut self, on: Option<&str>, cx: &mut Context<Self>) {
        if let Some(what) = self.what_is_up(on) {
            self.show_desktop_step(format!("{what} is on now"), cx);
        }
    }

    /// Chooses the picture that stays up.
    pub fn choose(&mut self, id: &str, on: &OnNow, cx: &mut Context<Self>) {
        match on.collection.as_ref().and_then(|own| self.collection(&own.id)).cloned() {
            Some(stored) => self.keep_up(id, &stored.id, cx),
            None => _ = self.put_on(Showing::Picture(id.to_owned()), self.home_display().as_deref(), cx),
        }
    }

    /// A collection that starts at one of its pictures, or in one of its lights. None when it doesn't show that one now.
    fn running_at(&self, id: &str, light: Option<SunLight>, of: &WallpaperCollection, on: Option<&str>) -> Option<Running> {
        let (own, schedule) = (self.on_desktop(of), self.schedule());
        let fresh = Running::new(Showing::Collection(own.id.clone()), self.now);
        match own.mode {
            Mode::Single => own.single.as_ref().or(own.pictures.first()).is_some_and(|single| single == id).then_some(fresh),
            Mode::Interval => {
                let count = own.pictures.len() as i64;
                let running = self.running(on).filter(|running| running.showing == fresh.showing);
                let up = running.map_or(0, |running| schedule.position(&own, running, self.now).max(0));
                // The one before, when it is that: so the same comes next as then.
                let before = (up > 0).then(|| up - 1).filter(|before| Schedule::picture(&own, *before).as_deref() == Some(id));
                let round = up.checked_div(count)?;
                let there = || (0..count).map(|index| round * count + index).find(|at| Schedule::picture(&own, *at).as_deref() == Some(id));
                Some(Running { offset: before.or_else(there)?, ..fresh })
            }
            Mode::Sun => {
                let now = schedule.light(&own.sun, self.now).light;
                let shows = |light: &SunLight| own.sun_slot(*light).is_some_and(|slot| slot.picture == id);
                let mut round = std::iter::successors(Some(now), |light| Some(light.next())).take(SunLight::ALL.len());
                let light = light.or_else(|| round.find(shows)).filter(shows)?;
                Some(Running { held_light: (light != now).then_some(light), ..fresh })
            }
        }
    }

    /// The displays that run a collection.
    pub(super) fn displays_of(&self, collection: &str) -> Vec<String> {
        let is_it = |running: &Running| running.showing == Showing::Collection(collection.to_owned());
        let all = self.displays.iter().map(|display| &display.id);
        all.filter(|id| self.running(Some(id)).is_some_and(is_it)).cloned().collect()
    }

    /// Starts a collection at one of its pictures: `there`, where it runs already, or on `on` as for `set`. Says only what
    /// stands in the way.
    pub(super) fn start_at(
        &mut self,
        id: &str,
        light: Option<SunLight>,
        collection: &str,
        there: Vec<String>,
        on: Option<&str>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(mut stored) = self.collection(collection).cloned() else { return false };
        if stored.mode == Mode::Single && stored.single.as_deref() != Some(id) {
            stored.single = Some(id.to_owned());
            if !self.save_collection(&stored, cx) {
                return false;
            }
        }
        let shown_on = there.first().map(String::as_str).or(on);
        let Some(running) = self.running_at(id, light, &stored, shown_on) else {
            let name = self.picture(id).map(|picture| picture.name.clone()).unwrap_or_default();
            self.show(format!("{name} shows when macOS is light. {} has only its dark pictures up until then.", stored.name), cx);
            return false;
        };
        if there.is_empty() { self.set_running(running, on, cx) } else { self.put_on_all(running, &there, cx) }
    }

    fn put_on_all(&mut self, running: Running, displays: &[String], cx: &mut Context<Self>) -> bool {
        let mut next = self.state.clone();
        next.try_on = None;
        displays.iter().for_each(|display| self.put(running.clone(), Some(display), &mut next));
        self.write(next, true, cx)
    }

    /// "Show it now": one picture of a collection goes up, and the collection goes on from there.
    pub fn show_now(&mut self, id: &str, light: Option<SunLight>, collection: &str, on: Option<&str>, cx: &mut Context<Self>) -> bool {
        let there = self.displays_of(collection);
        let was_on = !there.is_empty();
        let before = self.before();
        let home = self.home_display();
        let on = on.or(home.as_deref());
        if !self.start_at(id, light, collection, there, on, cx) {
            return false;
        }
        if was_on {
            let there = self.displays_of(collection).into_iter().next();
            self.say_it_is_on(there.as_deref(), cx);
        } else {
            self.say_it_was_put_on(&Showing::Collection(collection.to_owned()), on, before, cx);
        }
        true
    }

    /// "Stay with this one" for any picture of a collection: where it runs its rhythm waits, and one that isn't on is set to
    /// that picture.
    pub fn stay_with(&mut self, id: &str, light: Option<SunLight>, collection: &str, cx: &mut Context<Self>) {
        let there = self.displays_of(collection);
        let Some(stored) = self.collection(collection).filter(|own| own.mode != Mode::Single && !there.is_empty()).cloned() else {
            return self.keep_up(id, collection, cx);
        };
        let own = self.on_desktop(&stored);
        let at = self.running_at(id, light, &stored, there.first().map(String::as_str));
        match at.and_then(|at| self.schedule().stayed(&at, &own, self.now)) {
            Some(running) => {
                if self.put_on_all(running, &there, cx) {
                    self.say_it_stays(there.first().map(String::as_str), cx);
                }
            }
            None => self.keep_up(id, collection, cx),
        }
    }

    /// The slot `stay_with` and `show_now` are asked about is what is up on some display.
    pub fn is_up(&self, slot: &PictureSlot, collection: &str) -> bool {
        self.displays_of(collection).iter().any(|display| self.showing(Some(display)).is_some_and(|now| now.slot == *slot))
    }
}
