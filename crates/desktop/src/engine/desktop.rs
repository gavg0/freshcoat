use std::path::Path;

use std::collections::HashSet;

use freshcoat_kit::{DesktopStatus, DisplayInfo, seconds_between};

use super::{DesktopEngine, DesktopProblem, Engine, Scene, TryOnProblem, memory::Entry};
use crate::{
    spaces::file_name,
    world::{DesktopEvent, DesktopImage},
};

impl Engine {
    pub(super) fn put(&self, file: &Path, display: &DisplayInfo, trying: bool, comes_back: bool) -> Result<(), DesktopProblem> {
        let shown = self.world.shown(display);
        let name = file_name(file);
        let is_there = shown.as_ref().is_some_and(|shown| file_name(&shown.file) == name);
        if trying && !is_there {
            let earlier =
                shown.as_ref().and_then(|shown| self.borrowed.borrow().entry(&display.id, shown).map(|entry| entry.before.clone()));
            if !comes_back {
                // Nothing in Freshcoat could bring back what other Spaces show, so only the Space the try-on began on is used.
                if self.trying_on.borrow().contains(&display.id) && earlier.is_none() {
                    return Ok(());
                }
                if shown.as_ref().is_none_or(DesktopImage::is_stand_in) {
                    return Err(DesktopProblem::NothingToPutBack);
                }
            }
            if let Some(before) = earlier.or(shown) {
                let entry = Entry { display: display.id.clone(), file: name.clone(), before };
                self.borrowed.borrow_mut().add(entry).map_err(|error| DesktopProblem::Refused(error.to_string()))?;
            }
        }
        if trying {
            self.trying_on.borrow_mut().insert(display.id.clone());
        } else {
            self.borrowed.borrow_mut().forget(&display.id, &name);
        }
        if is_there { Ok(()) } else { self.set(&DesktopImage::filling(file), display) }
    }

    /// Replaces a picture that was only tried on with what was there before, and returns that. Anything else stays.
    pub(super) fn put_back(&self, display: &DisplayInfo) -> Result<Option<DesktopImage>, DesktopProblem> {
        let Some(shown) = self.world.shown(display) else { return Ok(None) };
        let Some(before) = self.borrowed.borrow().entry(&display.id, &shown).map(|entry| entry.before.clone()) else { return Ok(None) };
        if !before.file.exists() {
            return Err(DesktopProblem::BeforeIsGone);
        }
        self.set(&before, display)?;
        Ok(Some(before))
    }

    fn set(&self, image: &DesktopImage, display: &DisplayInfo) -> Result<(), DesktopProblem> {
        let now = self.world.now();
        {
            let mut sets = self.sets.borrow_mut();
            let recent = sets.entry(display.id.clone()).or_default();
            recent.retain(|date| seconds_between(*date, now).abs() < 60.0);
            if recent.len() >= DesktopEngine::SETS_PER_MINUTE {
                return Err(DesktopProblem::TooOften);
            }
            recent.push(now);
        }
        self.world.set(image, display).map_err(DesktopProblem::Refused)
    }

    pub(super) fn put_back_now(&self) {
        if !self.is_on.get() {
            return;
        }
        for display in self.world.displays() {
            // A try-on follows you, so desktops you left can still have it. With nothing set, or your own wallpaper there
            // before, nobody knows what the others showed.
            let Ok(Some(before)) = self.put_back(&display) else { continue };
            let is_set = self
                .written
                .borrow()
                .as_ref()
                .and_then(|written| written.displays.get(&display.id))
                .is_some_and(|shown| shown.slot.is_some());
            if is_set && self.is_drawing(&before) && self.world.can_spread() {
                self.world.spread(&before.file, &display);
            }
        }
    }

    /// One of Freshcoat's own drawings. macOS hands paths back with links resolved.
    pub(super) fn is_drawing(&self, image: &DesktopImage) -> bool {
        let folder = self.folder.desktop();
        let Some(parent) = image.file.parent() else { return false };
        parent == folder || folder.canonicalize().is_ok_and(|folder| parent == folder)
    }

    /// The names of the drawings that are up or may be put back.
    pub(super) fn needed_drawings(&self) -> HashSet<String> {
        let mut needed: HashSet<String> = self.borrowed.borrow().names().collect();
        needed.extend(self.world.displays().iter().filter_map(|display| Some(file_name(&self.world.shown(display)?.file))));
        // Behind a full-screen app, or while another picture is tried on, desktops keep what they were given last.
        if let Some(written) = &*self.written.borrow() {
            needed.extend(written.displays.values().filter_map(|shown| Some(file_name(shown.file.as_ref()?.as_ref()))));
        }
        needed
    }

    // Before a try-on, and your own wallpaper

    pub(super) fn try_on_problem(&self, id: &str) -> Option<TryOnProblem> {
        let displays = self.world.displays();
        if self.world.full_screen(&displays).contains(id) {
            return Some(TryOnProblem::FullScreen);
        }
        let display = displays.into_iter().find(|display| display.id == id)?;
        if self.is_set(&display) {
            return None;
        }
        let Some(shown) = self.world.shown(&display) else { return Some(TryOnProblem::Unnamed) };
        let before = self.borrowed.borrow().entry(id, &shown).map(|entry| entry.before.clone()).unwrap_or(shown);
        if before.is_stand_in() {
            Some(TryOnProblem::MovingLandscape)
        } else if !before.file.exists() {
            Some(TryOnProblem::FileIsGone)
        } else {
            None
        }
    }

    /// Whether Freshcoat has a picture for the display, which would come back after a try-on.
    fn is_set(&self, display: &DisplayInfo) -> bool {
        let plans = Scene::load(&self.folder).plans(vec![display.clone()], self.world.now(), self.world.zone(), None);
        plans.iter().any(|plan| plan.recipe.is_some())
    }

    /// Called before a picture is set for good. What a display showed when Freshcoat began with it counts, not what another
    /// Space still shows later.
    pub(super) fn remember_own(&self, display: &DisplayInfo) {
        let has_begun =
            |status: &DesktopStatus| status.displays.get(&display.id).is_some_and(|last| last.slot.is_some() && last.file.is_some());
        if self.own.borrow().images().contains_key(&display.id) && self.written.borrow().as_ref().is_some_and(has_begun) {
            return;
        }
        let Some(shown) = self.world.shown(display) else { return };
        let before = self.borrowed.borrow().entry(&display.id, &shown).map(|entry| entry.before.clone()).unwrap_or(shown);
        if !self.is_drawing(&before) {
            self.own.borrow_mut().remember(&display.id, &before);
        }
    }

    pub(super) fn put_back_own(&self) -> Vec<(String, Result<(), DesktopProblem>)> {
        // A round that is running may still hold a picture that isn't set any more.
        self.look(DesktopEvent::Changed);
        let displays = self.world.displays();
        let full_screen = self.world.full_screen(&displays);
        let main_runs = displays.iter().find(|display| display.is_main).or(displays.first()).is_some_and(|main| self.is_set(main));
        let known: Vec<_> =
            displays.into_iter().filter_map(|display| Some((self.own.borrow().images().get(&display.id)?.clone(), display))).collect();
        let back = known.into_iter().map(|(own, display)| {
            let done = self.give_back(&own, &display, full_screen.contains(&display.id));
            if done.is_ok() {
                self.own.borrow_mut().forget(&display.id);
            }
            (display.id, done)
        });
        let back: Vec<_> = back.collect();
        // The accent goes with the main display's picture. The next one that is set matches it again.
        if !main_runs {
            self.stop_following();
        }
        back
    }

    /// Before asking for it: whether it could come back. Displays that show something else by now aren't in it.
    pub(super) fn own_problems(&self) -> Vec<(String, Option<DesktopProblem>)> {
        let own = self.own.borrow();
        let shows_ours = |display: &DisplayInfo| self.world.shown(display).is_none_or(|shown| self.is_drawing(&shown));
        let known = self.world.displays().into_iter().filter(|display| own.images().contains_key(&display.id) && shows_ours(display));
        known.map(|display| (display.id.clone(), Self::lost(&own.images()[&display.id]))).collect()
    }

    fn lost(own: &DesktopImage) -> Option<DesktopProblem> {
        if own.is_stand_in() {
            return Some(DesktopProblem::MovingLandscape);
        }
        (!own.file.exists()).then_some(DesktopProblem::BeforeIsGone)
    }

    pub(super) fn give_back(&self, image: &DesktopImage, display: &DisplayInfo, is_behind: bool) -> Result<(), DesktopProblem> {
        if self.is_set(display) {
            return Err(DesktopProblem::StillRuns);
        }
        if is_behind {
            return Err(DesktopProblem::FullScreen);
        }
        let is_given = |shown: &DesktopImage| self.given.borrow().get(&display.id).is_some_and(|given| given.file == shown.file);
        // You picked something else since: that is yours now.
        if self.world.shown(display).is_some_and(|shown| !self.is_drawing(&shown) && !is_given(&shown) || shown.file == image.file) {
            return Ok(());
        }
        if let Some(problem) = Self::lost(image) {
            return Err(problem);
        }
        let is_drawing = self.is_drawing(image);
        if is_drawing {
            self.remember_own(display);
        }
        self.set(image, display)?;
        if !is_drawing {
            self.given.borrow_mut().insert(display.id.clone(), image.clone());
        }
        if self.world.can_spread() {
            self.world.spread(&image.file, display);
        }
        Ok(())
    }
}
