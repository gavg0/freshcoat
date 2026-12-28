//! Without the extension again: switched off, given up, or your own wallpaper is back. Whatever is up stays up, only macOS draws it.

use freshcoat_kit::DisplayInfo;

use super::{Inner, Memo, hand_over::short, memo::Left, watch::Budget};
use crate::world::DesktopImage;

impl Inner {
    pub(super) const HEALS: u32 = 3;
    /// Seconds until the next look, behind a full-screen app and where macOS didn't take a plain picture several times.
    const COVERED: f64 = 60.0;
    const STUCK: f64 = 600.0;

    /// The same pictures, drawn by macOS again. For the displays the extension has, and these.
    pub(super) fn back_to_plain(&self, also: &[String]) {
        let Some(world) = self.world() else { return };
        let displays = self.displays();
        let covered = world.full_screen(&displays);
        let is_known = self.store().is_some();
        // While macOS's settings can't be read, what Freshcoat chose has to do.
        let was_chosen = |id: &String| self.has_used() && self.memo.borrow().displays.get(id).is_some_and(|choice| !choice.declined);
        // One that got another picture this moment isn't the extension's any more, whatever macOS's settings still say.
        let is_left = |id: &String| !self.is_settling(id) && if is_known { self.is_chosen_somewhere(id) } else { was_chosen(id) };
        for display in displays.iter().filter(|display| also.contains(&display.id) || is_left(&display.id)) {
            let wanted = self.wanted.borrow().get(&display.id).map(|wanted| wanted.still.clone());
            // What is up can be a picture that is only tried on: it stays, and what comes after it is the engine's.
            let up = self.scene.borrow().on(&display.id).map(|entry| entry.still.clone()).filter(|up| up.exists());
            let front = up.clone().or(wanted.clone());
            // Where only other desktops are the extension's, somebody picked the wallpaper in front.
            let is_free = also.contains(&display.id) || !is_known || self.is_chosen(&display.id);
            let behind = wanted.or_else(|| up.filter(|_| self.folder.read_state().try_on.is_none() && !self.has_pick(&display.id)));
            let behind = behind.filter(|_| world.can_spread());
            let is_done = if covered.contains(&display.id) {
                behind.is_some()
            } else {
                is_free && front.is_some_and(|front| self.tries(&*world, &DesktopImage::filling(front), display))
            };
            if let Some(behind) = behind {
                world.spread(&behind, display);
            }
            if is_done {
                self.plain_at.borrow_mut().insert(display.id.clone(), self.agent.now());
                self.log.say(format!("display {}: a plain picture again", short(&display.id)));
            }
        }
        self.undo_at.set(Some(self.agent.now() + Self::LAG));
    }

    /// Whether macOS took the plain pictures. In how many seconds to look.
    pub(super) fn undo(&self) -> Option<f64> {
        let (at, now) = (self.undo_at.get()?, self.agent.now());
        if now < at {
            return Some(at - now);
        }
        self.undo_at.set(None);
        if self.is_active() {
            return None;
        }
        let displays = self.displays();
        let covered = self.world()?.full_screen(&displays);
        let mut waits = Vec::new();
        let (hidden, seen): (Vec<_>, Vec<_>) = displays.iter().map(|DisplayInfo { id, .. }| id).partition(|id| covered.contains(*id));
        if hidden.into_iter().any(|id| self.is_chosen_somewhere(id)) {
            waits.push(Self::COVERED);
        }
        for id in seen.into_iter().filter(|id| self.is_chosen(id)) {
            let times = *self.heals.borrow_mut().entry(self.in_front(id)).and_modify(|times| *times += 1).or_insert(1);
            self.log.say(format!("display {}: macOS still has Freshcoat's extension chosen", short(id)));
            waits.push(if times < Self::HEALS { Self::LAG } else { Self::STUCK });
        }
        let wait = waits.into_iter().min_by(f64::total_cmp);
        if wait.is_some_and(|wait| wait != Self::COVERED) {
            self.back_to_plain(&[]);
        }
        self.undo_at.set(wait.map(|wait| now + wait));
        wait
    }

    pub(super) fn in_front(&self, display: &str) -> (String, Option<String>) {
        (display.to_owned(), self.agent.desktops(display).front)
    }

    /// Your own wallpaper, on a desktop that came to the front and still was the extension's. In how many seconds to look again.
    pub(super) fn heal(&self) -> Option<f64> {
        let left = self.memo.borrow().left.clone();
        if left.is_empty() || self.choosing.borrow().is_some() {
            return None;
        }
        let (world, displays, now) = (self.world()?, self.displays(), self.agent.now());
        let covered = world.full_screen(&displays);
        for display in displays.iter().filter(|display| !covered.contains(&display.id) && self.is_chosen(&display.id)) {
            let Some(Left { at, image }) = left.get(&display.id) else { continue };
            let chosen = self.store().and_then(|store| store.chosen(self.agent.desktops(&display.id).front.as_deref(), &display.id));
            if chosen.is_some_and(|chosen| chosen.at <= *at) {
                self.log.say(format!("display {}: your own wallpaper on this desktop too", short(&display.id)));
                self.tries(&*world, image, display);
            }
        }
        // You can be on the next desktop before macOS's settings say anything about this one.
        let settles = left.keys().filter_map(|id| self.plain_at.borrow().get(id).map(|at| at + Self::LAG - now));
        settles.filter(|wait| *wait > 0.0).max_by(f64::total_cmp)
    }

    pub(super) fn fall_back(&self) {
        self.has_fallen.set(true);
        self.watch.borrow_mut().budget.run_out(self.agent.now(), self.agent.date());
        // What was chosen where stays written down, so that what is picked until the next try is known for that.
        if !self.watch.borrow().has_worked {
            let mut memo = self.memo.borrow_mut();
            memo.gave_up = Some(self.version.clone());
            memo.save(&self.folder);
        }
        self.heals.borrow_mut().clear();
        self.back_to_plain(&[]);
        self.soon();
    }

    // The switch

    pub(super) fn switch(&self, on: bool) {
        if self.is_on.replace(on) == on {
            return;
        }
        self.log.say(format!("switched {}", if on { "on" } else { "off" }));
        if on {
            self.starts_over(false);
        } else {
            self.has_fallen.set(false);
            self.is_forced.set(false);
            self.refusal.take();
            self.heals.borrow_mut().clear();
            if let Some(choosing) = &*self.choosing.borrow() {
                choosing.stop();
            }
            if self.is_installed && self.has_begun.get() {
                self.back_to_plain(&[]);
            }
            self.forgets_choices(false);
        }
        self.soon();
    }

    pub(super) fn try_again(&self) {
        // A second click must not end the agent again right after the first one brought the extension up.
        if !self.is_on.get() || self.choosing.borrow().is_some() {
            return;
        }
        self.log.say("asked to try again");
        self.finds_picks();
        self.starts_over(true);
        self.is_forced.set(true);
        self.soon();
    }

    pub(super) fn film_again(&self) {
        self.studio.borrow_mut().forgives();
        self.watch.borrow_mut().forgets_film();
        self.soon();
    }

    /// None for all that are connected. One that is away keeps what was picked there.
    pub(super) fn use_again(&self, display: Option<&str>) {
        let meant =
            display.map_or_else(|| self.displays().into_iter().map(|display| display.id).collect(), |display| vec![display.to_owned()]);
        let mut memo = self.memo.borrow_mut();
        let before = memo.displays.len();
        memo.displays.retain(|id, choice| !choice.declined || !meant.contains(id));
        if memo.displays.len() != before {
            self.log.say("asked to be used again");
            memo.save(&self.folder);
        }
        drop(memo);
        self.soon();
    }

    fn starts_over(&self, keeps_declined: bool) {
        self.has_fallen.set(false);
        self.refusal.take();
        self.heals.borrow_mut().clear();
        self.undo_at.set(None);
        self.watch.borrow_mut().budget = Budget::default();
        self.studio.borrow_mut().forgives();
        self.forgets_choices(keeps_declined);
    }

    /// Where another wallpaper was picked Freshcoat only comes back when it is asked back, or switched off and on.
    fn forgets_choices(&self, keeps_declined: bool) {
        let mut memo = self.memo.borrow_mut();
        let mut next = Memo { gave_up: None, ..memo.clone() };
        next.displays.retain(|_, choice| keeps_declined && choice.declined);
        if self.is_installed && *memo != next {
            *memo = next;
            memo.save(&self.folder);
        }
    }
}
