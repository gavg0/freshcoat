//! Whose wallpaper is up, going by macOS's settings: Freshcoat's, one somebody picked, or one macOS put there.

use std::rc::Rc;

use super::{
    Inner,
    agent::{Desktops, Mark},
    hand_over::short,
    memo::Choice,
    store::{Chosen, Store},
};
use crate::owner::app_of;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Ours,
    /// macOS lost it, or never had it: a new display, a new Space.
    Lost,
    /// Somebody chose another wallpaper after Freshcoat did.
    Picked,
}

impl Inner {
    /// macOS writes its settings a moment after a picture was set. Until then they say what was there before.
    pub(super) const LAG: f64 = 3.0;

    pub(super) fn store(&self) -> Option<Rc<Store>> {
        let mark: Mark = self.agent.store_mark()?;
        if let Some((known, store)) = &*self.store.borrow()
            && *known == mark
        {
            return store.clone();
        }
        let store = self.agent.read_store().ok().and_then(|bytes| Store::read(&bytes)).map(Rc::new);
        *self.store.borrow_mut() = Some((mark, store.clone()));
        store
    }

    /// Whether there ever was a scene. Without one nothing here can be the extension's.
    pub(super) fn has_used(&self) -> bool {
        self.scene.borrow().other.is_some()
    }

    /// Whether the extension may still show what the scene says, also on a display that is away.
    pub(super) fn is_used(&self) -> bool {
        self.is_active() || self.has_used() && self.store().is_none_or(|store| store.has_ours())
    }

    pub(super) fn is_settling(&self, display: &str) -> bool {
        self.plain_at.borrow().get(display).is_some_and(|at| self.agent.now() - at < Self::LAG)
    }

    /// Whether the extension draws the Space in front of a display, or is about to.
    pub(super) fn is_chosen(&self, display: &str) -> bool {
        if !self.is_installed || !self.has_used() {
            return false;
        }
        if self.is_active() && self.is_being_chosen(display) {
            return true;
        }
        let is_ours = || self.store().is_some_and(|store| store.is_ours(self.agent.desktops(display).front.as_deref(), display));
        !self.is_settling(display) && is_ours()
    }

    pub(super) fn is_being_chosen(&self, display: &str) -> bool {
        self.choosing.borrow().as_ref().is_some_and(|choosing| choosing.is_for(display))
    }

    pub(super) fn is_chosen_somewhere(&self, display: &str) -> bool {
        let Some(store) = self.store().filter(|_| self.has_used()) else { return false };
        let desktops = self.agent.desktops(display);
        desktops.front.iter().chain(&desktops.all).any(|space| store.is_ours(Some(space), display)) || store.is_ours(None, display)
    }

    pub(super) fn judge(&self, store: &Store, display: &str) -> Verdict {
        if self.others(store, display).is_empty() {
            return Verdict::Ours;
        }
        if self.is_declined(display) || !self.picks(store, display).is_empty() { Verdict::Picked } else { Verdict::Lost }
    }

    /// The Spaces of a display that aren't the extension's.
    fn others(&self, store: &Store, display: &str) -> Vec<Option<String>> {
        let mut spaces: Vec<Option<String>> = self.agent.desktops(display).all.into_iter().map(Some).collect();
        if spaces.is_empty() {
            spaces.push(None);
        }
        spaces.retain(|space| !store.is_ours(space.as_deref(), display));
        spaces
    }

    /// Those that were given another wallpaper after Freshcoat was chosen, and which one.
    fn picks(&self, store: &Store, display: &str) -> Vec<(Option<String>, Chosen)> {
        let memo = self.memo.borrow();
        let Some(choice) = memo.displays.get(display) else { return Vec::new() };
        let picked = |space: Option<String>| {
            let since = choice.since(space.as_deref())?;
            let chosen = store.chosen(space.as_deref(), display).filter(|chosen| chosen.at > since + 1.0)?;
            // Nobody picks one of Freshcoat's drawings: that was an older Freshcoat, or this one while macOS had lost the choice.
            let is_drawing = chosen.file.as_ref().is_some_and(|file| self.is_drawing(file));
            (!is_drawing).then_some((space, chosen))
        };
        self.others(store, display).into_iter().filter_map(picked).collect()
    }

    /// Whether somebody picked another wallpaper on one of the display's desktops.
    pub(super) fn has_pick(&self, display: &str) -> bool {
        self.store().is_some_and(|store| self.judge(&store, display) == Verdict::Picked)
    }

    /// The engine sets a picture on Spaces that aren't the extension's. Its own setting looks like a pick a
    /// moment later, so this is the time to find out.
    pub(super) fn notes_loss(&self, display: &str) {
        if self.is_settling(display) {
            return;
        }
        let Some(store) = self.store() else { return };
        match self.judge(&store, display) {
            Verdict::Ours => (),
            Verdict::Picked => self.declines(&store, display),
            Verdict::Lost => {
                let Desktops { front, all } = self.agent.desktops(display);
                // Where nothing is the extension's any more, the engine sets its picture on every Space.
                let given = if self.is_chosen_somewhere(display) { Vec::new() } else { all };
                let mut memo = self.memo.borrow_mut();
                let Some(choice) = memo.displays.get_mut(display) else { return };
                let until = self.agent.date() + Self::LAG;
                for space in given.into_iter().chain(front) {
                    choice.spaces.insert(space.clone());
                    choice.plain.insert(space, until);
                }
                memo.save(&self.folder);
            }
        }
    }

    pub(super) fn declines(&self, store: &Store, display: &str) {
        let picks = self.picks(store, display);
        let mut memo = self.memo.borrow_mut();
        let Some(choice) = memo.displays.get_mut(display).filter(|choice| !choice.declined) else { return };
        choice.declined = true;
        choice.other_app = picks.iter().find_map(|(_, chosen)| app_of(chosen.file.as_deref()?, &self.folder.root));
        memo.save(&self.folder);
        for (space, Chosen { provider, file, .. }) in &picks {
            let space = space.as_deref().map(|space| format!(" on Space {}", short(space))).unwrap_or_default();
            let file = file.as_deref().map(|file| format!(", {}", file.display())).unwrap_or_default();
            self.log.say(format!("display {}: another wallpaper was set{space} ({provider}{file})", short(display)));
        }
    }

    /// While Freshcoat was given up nobody looked.
    pub(super) fn finds_picks(&self) {
        let Some(store) = self.store() else { return };
        let known: Vec<String> = self.memo.borrow().displays.keys().cloned().collect();
        for display in known.iter().filter(|display| self.judge(&store, display) == Verdict::Picked) {
            self.declines(&store, display);
        }
    }

    pub(super) fn is_declined(&self, display: &str) -> bool {
        self.memo.borrow().displays.get(display).is_some_and(|choice| choice.declined)
    }

    /// When what the extension has on a display was chosen last.
    fn chosen_at(&self, store: &Store, display: &str) -> f64 {
        let all = self.agent.desktops(display).all;
        let spaces = all.iter().map(|space| Some(space.as_str())).chain([None]);
        let ours = spaces.filter(|space| store.is_ours(*space, display)).filter_map(|space| store.chosen(space, display));
        ours.map(|chosen| chosen.at).fold(0.0, f64::max)
    }

    /// Picked again in System Settings.
    pub(super) fn accepts(&self, store: &Store, display: &str) {
        let at = self.chosen_at(store, display);
        let mut memo = self.memo.borrow_mut();
        match memo.displays.get_mut(display) {
            Some(choice) if !choice.declined => return,
            Some(choice) => {
                (choice.at, choice.declined, choice.other_app) = (at, false, None);
                self.log.say(format!("display {}: Freshcoat was picked again", short(display)));
            }
            // Chosen, and nobody wrote it down: the file was lost.
            None => drop(memo.displays.insert(display.to_owned(), Choice { at, ..Choice::default() })),
        }
        memo.save(&self.folder);
    }

    /// macOS gives a new Space what its display has. From then on another wallpaper there is one that was picked.
    pub(super) fn learns(&self, store: &Store, display: &str) {
        let mut ours = self.agent.desktops(display).all;
        ours.retain(|space| store.is_ours(Some(space), display));
        let mut memo = self.memo.borrow_mut();
        let Some(choice) = memo.displays.get_mut(display) else { return };
        let before = choice.spaces.len();
        choice.spaces.extend(ours);
        if choice.spaces.len() > before {
            memo.save(&self.folder);
        }
    }
}
