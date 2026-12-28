//! For Undo: what the desktop and the accent were, and putting that back.

use std::collections::BTreeMap;

use freshcoat_render::{AccentMatch, AccentSetup};

use super::{DesktopProblem, Engine};
use crate::world::{DesktopEvent, DesktopImage};

impl Engine {
    pub(super) fn all_shown(&self) -> BTreeMap<String, DesktopImage> {
        let displays = self.world.displays().into_iter();
        let shown = displays.filter_map(|display| {
            let shown = self.world.shown(&display)?;
            let before = self.borrowed.borrow().entry(&display.id, &shown).map(|entry| entry.before.clone());
            Some((display.id, before.unwrap_or(shown)))
        });
        shown.collect()
    }

    pub(super) fn show_again(
        &self,
        displays: &[String],
        images: &BTreeMap<String, DesktopImage>,
    ) -> Vec<(String, Result<(), DesktopProblem>)> {
        // As in `put_back_own`.
        self.look(DesktopEvent::Changed);
        let mut connected = self.world.displays();
        let full_screen = self.world.full_screen(&connected);
        connected.retain(|display| displays.contains(&display.id));
        let is_there = |image: &&DesktopImage| !self.is_drawing(image) || image.file.exists();
        let back = connected.into_iter().filter_map(|display| {
            let image = images.get(&display.id).filter(is_there).cloned();
            let image = image.or_else(|| self.own.borrow().images().get(&display.id).cloned())?;
            let done = self.give_back(&image, &display, full_screen.contains(&display.id));
            if done.is_ok() && !self.is_drawing(&image) {
                self.own.borrow_mut().forget(&display.id);
            }
            Some((display.id, done))
        });
        back.collect()
    }

    pub(super) fn accent(&self) -> (AccentSetup, Option<AccentMatch>) {
        (self.world.accent(), AccentMatch::read(&self.folder))
    }

    pub(super) fn match_again(&self, (accent, matched): &(AccentSetup, Option<AccentMatch>)) {
        if !self.world.accent_follows() {
            return;
        }
        let (now, last) = self.accent();
        let back = match last {
            Some(last) => AccentMatch { before: accent.clone(), ..last }.back(&now),
            // It went to yours when your own wallpaper came back.
            None => matched.as_ref().and_then(|matched| matched.back(accent)).filter(|given| *given == now).map(|_| accent.clone()),
        };
        // First, as in `match_accent`. Also when you picked another accent: it stays until the next picture.
        let is_kept = match matched {
            Some(matched) => matched.write(&self.folder).is_ok(),
            None => {
                AccentMatch::remove(&self.folder);
                true
            }
        };
        if let Some(back) = back.filter(|_| is_kept) {
            self.world.set_accent(&back);
        }
    }
}
