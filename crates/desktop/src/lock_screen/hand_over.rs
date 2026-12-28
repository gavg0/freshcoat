//! Writing the scene, and choosing Freshcoat in macOS's settings where it should be and isn't.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use freshcoat_kit::DisplayInfo;

use super::{
    Inner, Wanted,
    choose::{Choose, Ending, Place},
    memo::{Choice, Left},
    refusal::LockScreenRefusal,
    scene::{Entry, Scene},
    store::Wish,
    whose::Verdict,
};
use crate::{
    later::{Running, offload, spawn},
    spaces::file_name,
    world::{DesktopImage, DesktopWorld},
};

/// Freshcoat is being chosen, on a thread of its own.
pub(super) struct Choosing {
    displays: Vec<String>,
    stop: Arc<AtomicBool>,
    /// Chosen all along, and only ended so macOS starts the extension again.
    pub is_revival: bool,
    /// What you put on a display meanwhile. The choice may have landed on top of it.
    instead: BTreeMap<String, DesktopImage>,
    _task: Running,
}

impl Choosing {
    pub fn is_for(&self, display: &str) -> bool {
        self.displays.iter().any(|id| id == display)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}

pub(super) fn short(display: &str) -> &str {
    display.get(..8).unwrap_or(display)
}

impl Inner {
    pub(super) const NO_SCENE: &'static str = "The lock screen's picture couldn't be saved";

    // The scene

    pub(super) fn change_scene(&self, change: impl FnOnce(&mut Scene)) -> io::Result<()> {
        let mut next = self.scene.borrow().clone();
        change(&mut next);
        let displays = self.displays();
        let connected: Vec<String> = displays.iter().map(|display| display.id.clone()).collect();
        let main = displays.iter().find(|display| display.is_main).map(|display| display.id.as_str());
        next.settle(&connected, main, self.agent.date());
        if next.looks_like(&self.scene.borrow()) {
            return Ok(());
        }
        next.revision = self.scene.borrow().revision.wrapping_add(1);
        next.save(&self.folder)?;
        let what: Vec<String> = next
            .displays
            .iter()
            .map(|(display, entry)| {
                let film = entry.film.as_deref().map_or("stands still".into(), |film| format!("loop {}", file_name(film)));
                format!("{} {} {film}", short(display), entry.name())
            })
            .collect();
        self.log.say(format!("revision {} written: {}", next.revision, what.join(", ")));
        *self.scene.borrow_mut() = next;
        self.agent.post();
        Ok(())
    }

    pub(super) fn shows(&self, display: &str, still: &Path) -> io::Result<()> {
        let is_up = self.scene.borrow().displays.get(display).is_some_and(|entry| entry.still == still);
        let has_recipe = || self.scene.borrow().displays.get(display).is_some_and(|entry| entry.recipe.is_some());
        if is_up && has_recipe() {
            return Ok(());
        }
        let entry = self.entry(still);
        self.change_scene(|scene| {
            scene.displays.insert(display.to_owned(), entry);
        })
    }

    /// Set past the extension.
    pub(super) fn sets(&self, world: &dyn DesktopWorld, image: &DesktopImage, display: &DisplayInfo) -> Result<(), String> {
        world.set(image, display)?;
        self.plain_at.borrow_mut().insert(display.id.clone(), self.agent.now());
        Ok(())
    }

    /// A picture that isn't Freshcoat's is on the display now.
    pub(super) fn leaves(&self, display: &str, image: &DesktopImage) {
        if !self.is_installed {
            return;
        }
        self.wanted.borrow_mut().remove(display);
        if self.has_used() && self.is_chosen_somewhere(display) || self.is_being_chosen(display) {
            let mut memo = self.memo.borrow_mut();
            memo.left.insert(display.to_owned(), Left { at: self.agent.date(), image: image.clone() });
            memo.save(&self.folder);
        }
        self.forgets(display);
        if let Some(choosing) = self.choosing.borrow_mut().as_mut().filter(|choosing| choosing.is_for(display)) {
            choosing.instead.insert(display.to_owned(), image.clone());
            if choosing.displays.iter().all(|id| choosing.instead.contains_key(id)) {
                choosing.stop();
            }
        }
        if self.scene.borrow().displays.contains_key(display) {
            // Without this the extension only keeps a picture it doesn't need.
            self.change_scene(|scene| {
                scene.displays.remove(display);
            })
            .ok();
        }
    }

    fn forgets(&self, display: &str) {
        let mut memo = self.memo.borrow_mut();
        if memo.displays.remove(display).is_some() {
            memo.save(&self.folder);
        }
    }

    // What the engine wants

    /// The engine gives a display this picture for good. A picture that is only tried on never comes here.
    pub(super) fn confirms(&self, display: &str, still: &Path) {
        if !self.is_installed {
            return;
        }
        self.round.borrow_mut().spread.insert(display.to_owned());
        let mut wanted = self.wanted.borrow_mut();
        if wanted.get(display).is_none_or(|wanted| wanted.still != still) {
            wanted.insert(display.to_owned(), Wanted { still: still.to_owned() });
        }
        let mut memo = self.memo.borrow_mut();
        if memo.left.remove(display).is_some() {
            memo.save(&self.folder);
        }
    }

    pub(super) fn wanted_displays(&self) -> Vec<DisplayInfo> {
        let wanted = self.wanted.borrow();
        let mut displays: Vec<_> = self.displays().into_iter().filter(|display| wanted.contains_key(&display.id)).collect();
        displays.sort_by_key(|display| !display.is_main);
        displays
    }

    pub(super) fn round_ends(&self) {
        if !self.is_installed || !self.has_begun.get() {
            return;
        }
        let round = self.round.take();
        let up: HashSet<String> = self.wanted.borrow().values().map(|wanted| file_name(&wanted.still)).collect();
        *self.ahead.borrow_mut() = round.drawn.into_iter().filter(|name| !up.contains(name)).collect();
        // With a picture tried on, or one that couldn't be drawn or set, nobody said what belongs there.
        if self.folder.read_state().try_on.is_none() {
            let status = self.folder.read_status();
            let has_picture = |id: &String| status.as_ref().is_some_and(|it| it.displays.get(id).is_some_and(|it| it.slot.is_some()));
            let is_cleared = |display: &&DisplayInfo| !round.spread.contains(&display.id) && !has_picture(&display.id);
            for display in self.wanted_displays().iter().filter(is_cleared) {
                self.wanted.borrow_mut().remove(&display.id);
                // Cleared, and something else picked since: the next picture is a new beginning.
                if !self.is_chosen_somewhere(&display.id) {
                    self.forgets(&display.id);
                }
            }
        }
        {
            let (scene, ahead) = (self.scene.borrow(), self.ahead.borrow());
            let used: HashSet<String> = scene.entries().map(Entry::name).chain(up).chain(ahead.iter().cloned()).collect();
            self.known.borrow_mut().retain(|name, _| used.contains(name));
        }
        if self.is_active() {
            self.refresh_films();
        }
        self.soon();
    }

    // Choosing

    /// Chooses Freshcoat where it should be and isn't. In how many seconds to look again.
    pub(super) fn keep_chosen(&self) -> Option<f64> {
        if !self.is_installed || !self.is_on.get() {
            return None;
        }
        let now = self.agent.now();
        let is_awake = self.agent.is_awake();
        let has_rested = self.watch.borrow_mut().wakes(now, self.agent.date(), is_awake);
        if self.has_fallen.get() {
            let has_worked = self.watch.borrow().has_worked;
            if !(has_rested && has_worked) {
                // Waking up is heard, but the displays may only follow a moment later.
                return (has_worked && !is_awake).then_some(60.0);
            }
            self.log.say("the displays woke: the extension gets another chance");
            self.has_fallen.set(false);
        }
        if self.refusal.borrow().is_some() || self.choosing.borrow().is_some() {
            return None;
        }
        let wanted = self.wanted_displays();
        if wanted.is_empty() {
            return None;
        }
        if !is_awake {
            return Some(60.0);
        }
        let calm = wanted.iter().filter_map(|display| self.plain_at.borrow().get(&display.id).map(|at| at + Self::LAG)).fold(now, f64::max);
        if calm > now {
            return Some(calm - now);
        }
        let store = self.store();
        let (mut is_new, mut is_lost, mut has_ours) = (store.is_none(), false, false);
        for DisplayInfo { id, .. } in store.iter().flat_map(|_| &wanted) {
            let Some(store) = &store else { break };
            match self.judge(store, id) {
                Verdict::Ours => {
                    has_ours = true;
                    self.accepts(store, id);
                }
                Verdict::Picked => self.declines(store, id),
                Verdict::Lost if self.memo.borrow().displays.contains_key(id) => is_lost = true,
                Verdict::Lost => is_new = true,
            }
            self.learns(store, id);
        }
        if wanted.iter().all(|display| self.is_declined(&display.id)) {
            self.is_forced.set(false);
            return None;
        }
        let is_update = has_ours && self.memo.borrow().version != self.version;
        if is_update {
            self.log.say(format!("this Freshcoat brings extension {}", self.version));
        }
        let is_forced = self.is_forced.replace(false) || is_update;
        if !(is_forced || is_new || is_lost) {
            return None;
        }
        // A picture that is only tried on would be gone, and so would one a full-screen app covers.
        if self.has_other_up(&wanted) {
            self.is_forced.set(is_forced && !is_update);
            return Some(60.0);
        }
        if !is_forced && !is_new {
            let budget = self.watch.borrow().budget;
            if !budget.allows(now) {
                return Some(if budget.is_spent() { 60.0 } else { 5.0 });
            }
            self.watch.borrow_mut().budget.spend(now, self.agent.date());
        }
        self.choose(is_forced, is_forced, false);
        None
    }

    fn has_other_up(&self, wanted: &[DisplayInfo]) -> bool {
        let Some(world) = self.world() else { return true };
        wanted.iter().filter(|display| !self.is_chosen(&display.id) && !self.is_declined(&display.id)).any(|display| {
            let Some(shown) = world.shown(display).filter(|shown| self.is_drawing(&shown.file)) else { return false };
            self.wanted.borrow().get(&display.id).is_some_and(|wanted| file_name(&wanted.still) != file_name(&shown.file))
        })
    }

    pub(super) fn choose(&self, ends_anyway: bool, extension_too: bool, is_revival: bool) {
        let wanted: Vec<DisplayInfo> = self.wanted_displays().into_iter().filter(|display| !self.is_declined(&display.id)).collect();
        let still = |display: &DisplayInfo| self.wanted.borrow().get(&display.id).map(|wanted| wanted.still.clone());
        let fresh = wanted.iter().filter(|display| !self.is_chosen(&display.id));
        let fresh: Vec<(String, Entry)> = fresh.filter_map(|display| Some((display.id.clone(), self.entry(&still(display)?)))).collect();
        if let Err(error) = self.change_scene(|scene| scene.displays.extend(fresh)) {
            self.log.say(format!("{}: {error}", Self::NO_SCENE));
            return self.refuses(LockScreenRefusal::of(Self::NO_SCENE, &error));
        }
        let ids: Vec<String> = wanted.iter().map(|display| display.id.clone()).collect();
        let others: Vec<String> = self.displays().into_iter().map(|display| display.id).filter(|id| !ids.contains(id)).collect();
        // The agent has nothing to be asked for when only pictures you cleared are up: they stay chosen all the same.
        if ids.is_empty() && !ends_anyway {
            return;
        }
        let mut spaces: BTreeSet<String> = self.store().iter().flat_map(|store| store.spaces().cloned().collect::<Vec<_>>()).collect();
        spaces.extend(ids.iter().flat_map(|id| self.agent.desktops(id).all));
        let at = self.agent.date();
        let memo = self.memo.borrow();
        let places = ids.iter().flat_map(|id| {
            let (all, choice) = (self.agent.desktops(id).all, memo.displays.get(id));
            let spaces: Vec<_> = if all.is_empty() { vec![None] } else { all.into_iter().map(Some).collect() };
            spaces.into_iter().map(move |space| {
                let since = choice.and_then(|choice| choice.since(space.as_deref())).unwrap_or(at);
                Place { space, display: id.clone(), since }
            })
        });
        let places = places.collect();
        drop(memo);
        self.is_about_to_choose(&ids, &spaces, at);
        let is_fresh = extension_too && !is_revival || self.memo.borrow().version != self.version;
        let wish = Wish { displays: ids.clone(), others, has_main: wanted.iter().any(|display| display.is_main), at };
        let stop = Arc::new(AtomicBool::new(false));
        let work = Choose {
            agent: self.agent.clone(),
            log: self.log.clone(),
            folder: self.folder.clone(),
            wish,
            places,
            ends_anyway,
            extension_too,
            is_fresh,
            stop: stop.clone(),
        };
        let (me, work) = (self.me.clone(), offload(move || work.run()));
        let task = spawn(Box::pin(async move {
            let ending = work.await.unwrap_or_else(|| Ending::Refused("Choosing Freshcoat's wallpaper failed.".into()));
            if let Some(me) = me.upgrade() {
                me.has_chosen(ending);
            }
        }));
        let choosing = Choosing { displays: ids, stop, is_revival, instead: BTreeMap::new(), _task: task };
        *self.choosing.borrow_mut() = Some(choosing);
    }

    /// Written down before macOS's settings are: whatever ends Freshcoat in between, a wallpaper picked after this is known for one.
    /// Where it was chosen before, what is known stays: from then on every other wallpaper is one that was picked.
    fn is_about_to_choose(&self, displays: &[String], spaces: &BTreeSet<String>, at: f64) {
        let mut memo = self.memo.borrow_mut();
        for display in displays {
            let choice = memo.displays.entry(display.clone());
            choice.or_insert_with(|| Choice { at, spaces: spaces.clone(), ..Choice::default() });
        }
        memo.save(&self.folder);
    }

    fn has_chosen(&self, ending: Ending) {
        let Some(choosing) = self.choosing.borrow_mut().take() else { return };
        self.store.borrow_mut().take();
        self.plain_at.borrow_mut().retain(|display, _| !choosing.displays.contains(display));
        self.watch.borrow_mut().restart(self.agent.now(), choosing.is_revival);
        let was_written = !matches!(ending, Ending::Stopped);
        if let Ending::Chosen(_) = &ending {
            let mut memo = self.memo.borrow_mut();
            memo.version = self.version.clone();
            memo.save(&self.folder);
        }
        let world = self.world();
        let displays = self.displays();
        for (id, image) in &choosing.instead {
            if let (Some(world), Some(display)) = (&world, displays.iter().find(|display| display.id == *id)) {
                self.log.say(format!("display {}: your own wallpaper again", short(id)));
                self.tries(&**world, image, display);
                if world.can_spread() {
                    world.spread(&image.file, display);
                }
            }
        }
        let is_mine = |id: &&String| !choosing.instead.contains_key(*id) && !self.has_pick(id);
        let mine: Vec<String> = choosing.displays.iter().filter(is_mine).cloned().collect();
        if !self.is_active() {
            if was_written {
                self.back_to_plain(&mine);
            }
        } else if let (Ending::Refused(reason), false) = (ending, mine.is_empty()) {
            self.refuses(reason);
            self.back_to_plain(&mine);
        }
        self.soon();
    }

    pub(super) fn refuses(&self, reason: LockScreenRefusal) {
        *self.refusal.borrow_mut() = Some(reason);
    }

    /// Whether macOS took it.
    pub(super) fn tries(&self, world: &dyn DesktopWorld, image: &DesktopImage, display: &DisplayInfo) -> bool {
        let done = self.sets(world, image, display);
        if let Err(error) = &done {
            self.log.say(format!("display {}: {} couldn't be set: {error}", short(&display.id), file_name(&image.file)));
        }
        done.is_ok()
    }
}
