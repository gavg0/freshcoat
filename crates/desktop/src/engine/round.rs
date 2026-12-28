use std::collections::{BTreeMap, BTreeSet, HashSet};

use freshcoat_kit::{Date, DesktopStatus, DesktopStatusDisplay, DisplayInfo, PictureSlot, Recipe, TryOn, adding, seconds_between};
use freshcoat_render::{AccentMatch, RenderError, ToneMeter};

use super::{DesktopEngine, DesktopProblem, Engine, Scene, scene::Plan};
use crate::{later::offload, spaces::file_name, world::DesktopEvent};

/// Why a display's part of a round ended early.
pub(super) enum Stop {
    /// This round is out of date.
    Round,
    Problem {
        text: String,
        retry_in: f64,
    },
}

impl From<DesktopProblem> for Stop {
    fn from(problem: DesktopProblem) -> Self {
        let retry_in = if problem == DesktopProblem::TooOften { 61.0 } else { DesktopEngine::RETRY_AFTER };
        Self::Problem { text: problem.to_string(), retry_in }
    }
}

/// What a round has found out so far.
struct Round {
    try_on: Option<TryOn>,
    full_screen: BTreeSet<String>,
    drawn: HashSet<String>,
    retry_in: Option<f64>,
}

impl Engine {
    pub(super) async fn run(&self) {
        let folder = self.folder.clone();
        let Some(scene) = offload(move || Scene::load(&folder)).await else { return };
        if self.is_stale() {
            return;
        }
        let is_dark = self.world.is_dark();
        let dark = if is_dark { Some(self.dark(&scene).await) } else { None };
        if self.is_stale() {
            return;
        }
        let now = self.world.now();
        let plans = scene.plans(self.world.displays(), now, self.world.zone(), dark.as_ref());
        let displays: Vec<DisplayInfo> = plans.iter().map(|plan| plan.display.clone()).collect();
        let lasts = |try_on: &TryOn| try_on.until > now && seconds_between(now, try_on.until) <= DesktopEngine::LONGEST_TRY_ON;
        let mut round = Round {
            try_on: scene.state.try_on.clone().filter(lasts),
            full_screen: self.world.full_screen(&displays),
            drawn: HashSet::new(),
            retry_in: None,
        };
        if round.try_on.is_none() {
            self.trying_on.borrow_mut().clear();
        }
        let mut wakes: Vec<Date> = round.try_on.iter().map(|try_on| try_on.until).collect();

        let mut shown = BTreeMap::new();
        for plan in &plans {
            let Some(entry) = self.show(plan, &mut round).await else { return };
            shown.insert(plan.display.id.clone(), entry);
        }
        let status = DesktopStatus::new(shown, now);

        let follows = self.world.accent_follows();
        let main = plans.iter().find(|plan| plan.display.is_main).or(plans.first());
        if !follows {
            self.stop_following();
        } else if let Some(main) = main {
            match &main.recipe {
                Some(recipe) if status.displays[&main.display.id].problem.is_none() => self.match_accent(recipe).await,
                Some(_) => (),
                None => self.forget_picture(),
            }
            if self.is_stale() {
                return;
            }
        }

        for plan in &plans {
            let Some(until) = plan.until else { continue };
            if !self.is_near(until, now, &mut wakes) {
                continue;
            }
            let Some(next) = &plan.next else { continue };
            self.draw_ahead(next, &plan.display, &mut round).await;
            if follows && main.is_some_and(|main| main.display.id == plan.display.id) {
                self.world.tone(next).await;
            }
            if self.is_stale() {
                return;
            }
        }

        match round.retry_in {
            Some(wait) if !self.has_retried.get() && self.retry.get().is_none() => self.retry.set(Some(adding(now, wait))),
            Some(_) => (),
            None => self.retry.set(None),
        }
        self.write(status);

        // macOS switches between light and dark at any moment, and then the other picture has to be there already.
        if scene.has_dark_only() {
            let others = if is_dark { None } else { Some(self.dark(&scene).await) };
            if self.is_stale() {
                return;
            }
            let others = scene.plans(displays.clone(), now, self.world.zone(), others.as_ref());
            for (plan, other) in plans.iter().zip(others) {
                if other.recipe == plan.recipe && other.next == plan.next {
                    continue;
                }
                let is_near = other.until.is_some_and(|until| self.is_near(until, now, &mut wakes));
                for recipe in other.recipe.iter().chain(other.next.iter().filter(|_| is_near)) {
                    self.draw_ahead(recipe, &plan.display, &mut round).await;
                    if self.is_stale() {
                        return;
                    }
                }
            }
        }
        self.world.coming(scene.coming(&plans));
        self.trim(round.drawn);
        self.set_alarm(&wakes);
    }

    /// Whether a change is close enough to draw what comes after it. Notes when to look again either way.
    fn is_near(&self, until: Date, now: Date, wakes: &mut Vec<Date>) -> bool {
        let is_near = seconds_between(now, until) <= DesktopEngine::AHEAD;
        wakes.push(if is_near { until } else { adding(until, -DesktopEngine::AHEAD) });
        is_near
    }

    /// The pictures of collections with `dark_only` that can be on while macOS is dark.
    async fn dark(&self, scene: &Scene) -> BTreeSet<PictureSlot> {
        let mut dark = BTreeSet::new();
        let slots: BTreeSet<PictureSlot> =
            scene.collections.values().filter(|collection| collection.dark_only).flat_map(|c| c.shows()).collect();
        for slot in slots {
            if self.is_stale() {
                break;
            }
            let is_dark = match scene.pictures.get(&slot.picture).and_then(|picture| picture.counts_as_dark_in(slot.light)) {
                Some(own) => own,
                None => match scene.recipe(&slot) {
                    Some(recipe) => self.world.tone(&recipe).await.is_some_and(|tone| tone.is_dark()),
                    None => false,
                },
            };
            if is_dark {
                dark.insert(slot);
            }
        }
        dark
    }

    /// One display's part. None ends the round.
    async fn show(&self, plan: &Plan, round: &mut Round) -> Option<DesktopStatusDisplay> {
        let display = &plan.display;
        let mut entry = DesktopStatusDisplay { slot: plan.slot.clone(), next: plan.until, ..Default::default() };
        let trying = round.try_on.clone().filter(|try_on| try_on.display.as_ref().is_none_or(|id| *id == display.id));
        // The front is left alone, but the desktops behind it get the picture, so leaving full screen shows it at once.
        let is_behind = round.full_screen.contains(&display.id);
        if is_behind && (trying.is_some() || plan.recipe.is_none() || !self.world.can_spread()) {
            if let Some(last) = self.written.borrow().as_ref().and_then(|written| written.displays.get(&display.id)) {
                entry.file = last.file.clone();
                entry.problem = last.problem.clone();
            }
            return Some(entry);
        }
        match self.change(plan, trying.as_ref(), is_behind, round).await {
            Ok(file) => entry.file = file,
            Err(Stop::Round) => return None,
            Err(Stop::Problem { text, retry_in }) => {
                if self.is_stale() {
                    return None;
                }
                round.retry_in = Some(retry_in);
                entry.problem = Some(text);
                // The right picture can't be shown, but a picture you only tried on must not stay either.
                if trying.is_none() && !is_behind {
                    self.put_back(display).ok();
                }
            }
        }
        Some(entry)
    }

    async fn change(&self, plan: &Plan, trying: Option<&TryOn>, is_behind: bool, round: &mut Round) -> Result<Option<String>, Stop> {
        let display = &plan.display;
        let Some(recipe) = trying.map(|try_on| &try_on.recipe).or(plan.recipe.as_ref()) else {
            self.put_back(display)?;
            return Ok(None);
        };
        let file = self.world.draw(recipe, display.size).await.map_err(|error| match error {
            RenderError::Cancelled => Stop::Round,
            error => Stop::Problem { text: error.to_string(), retry_in: DesktopEngine::RETRY_AFTER },
        })?;
        if self.is_stale() {
            return Err(Stop::Round);
        }
        round.drawn.insert(file_name(&file));
        if trying.is_some_and(|try_on| try_on.until <= self.world.now()) {
            self.again.set(true);
            return Err(Stop::Round);
        }
        if trying.is_none() {
            self.remember_own(display);
        }
        if is_behind {
            self.borrowed.borrow_mut().forget(&display.id, &file_name(&file));
        } else {
            self.put(&file, display, trying.is_some(), plan.recipe.is_some())?;
        }
        if trying.is_none() && self.world.can_spread() {
            self.world.spread(&file, display);
        }
        Ok(Some(file.to_string_lossy().into_owned()))
    }

    async fn draw_ahead(&self, recipe: &Recipe, display: &DisplayInfo, round: &mut Round) {
        if let Ok(file) = self.world.draw(recipe, display.size).await {
            round.drawn.insert(file_name(&file));
        }
    }

    pub(super) fn set_alarm(&self, wakes: &[Date]) {
        let now = self.world.now();
        // A moment that has already passed is looked at again in a second, then less and less often: no loops.
        let is_late = wakes.iter().any(|date| *date <= now);
        self.late_wakes.set(if is_late { self.late_wakes.get().saturating_add(1) } else { 0 });
        let soonest = adding(now, 4_f64.powi((self.late_wakes.get() - 1).max(0)).min(900.0));
        let next = wakes.iter().map(|date| (*date).max(soonest)).chain(self.retry.get()).chain(self.follow_up.get()).min();
        let me = self.me.clone();
        let ring = move || {
            if let Some(engine) = me.upgrade() {
                engine.look(DesktopEvent::Alarm);
            }
        };
        self.world.alarm(next, std::rc::Rc::new(ring));
    }

    fn write(&self, status: DesktopStatus) {
        let is_known = self.written.borrow().as_ref().is_some_and(|written| DesktopStatus { at: status.at, ..written.clone() } == status);
        if !is_known && self.folder.save_status(&status).is_ok() {
            *self.written.borrow_mut() = Some(status);
        }
    }

    fn trim(&self, drawn: HashSet<String>) {
        if drawn.is_subset(&self.trimmed_for.borrow()) {
            return;
        }
        let mut keeping = self.needed_drawings();
        keeping.extend(drawn.iter().cloned());
        *self.trimmed_for.borrow_mut() = drawn;
        self.world.trim(keeping);
    }

    // The accent. Read from disk each time: it has to survive a crash anyway, and then there is only one truth.

    /// Once for each picture: an accent you pick yourself meanwhile stays until the next one.
    async fn match_accent(&self, recipe: &Recipe) {
        let picture = ToneMeter::key(recipe);
        let is_done = |last: &Option<AccentMatch>| last.as_ref().is_some_and(|last| last.picture.as_ref() == Some(&picture));
        if is_done(&AccentMatch::read(&self.folder)) {
            return;
        }
        let Some(tone) = self.world.tone(recipe).await else { return };
        if self.is_stale() || !self.world.accent_follows() {
            return;
        }
        let (last, now) = (AccentMatch::read(&self.folder), self.world.accent());
        if is_done(&last) {
            return;
        }
        let next = AccentMatch::next(&picture, tone.accent, last.as_ref(), &now);
        if next.write(&self.folder).is_ok() && !next.is_up(&now) {
            self.world.set_accent(&now.with(tone.accent, last.as_ref()));
        }
    }

    fn forget_picture(&self) {
        if let Some(last) = AccentMatch::read(&self.folder).filter(|last| last.picture.is_some()) {
            AccentMatch { picture: None, ..last }.write(&self.folder).ok();
        }
    }

    /// Switched off: your own accent comes back.
    pub(super) fn stop_following(&self) {
        let Some(last) = AccentMatch::read(&self.folder) else { return };
        if let Some(back) = last.back(&self.world.accent()) {
            self.world.set_accent(&back);
        }
        AccentMatch::remove(&self.folder);
    }
}
