//! Makes the real desktop follow `state.json`.
//!
//! Everything that happens ends in `look`, which runs one round after another: read the folder, work out what every display
//! should show, draw it, set it, write `status.json`, and set the one alarm for the next moment that matters.

mod before;
mod desktop;
mod memory;
mod problem;
mod round;
mod scene;

use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    rc::{Rc, Weak},
};

use freshcoat_kit::{Date, DesktopStatus, WallpaperFolder, adding};
use freshcoat_render::{AccentMatch, AccentSetup};

pub use problem::{DesktopProblem, TryOnProblem};

use crate::{
    later::{Running, run_until, spawn},
    world::{DesktopEvent, DesktopImage, DesktopWorld},
};
use memory::{Borrowed, Own};
use scene::Scene;

/// One runs at a time, on the main thread. Dropping it stops it.
pub struct DesktopEngine(Rc<Engine>);

struct Engine {
    folder: WallpaperFolder,
    world: Box<dyn DesktopWorld>,
    me: Weak<Engine>,
    events: RefCell<Option<Box<dyn Any>>>,
    is_on: Cell<bool>,

    round: RefCell<Option<Running>>,
    /// Which round is the current one. One that was stopped can still be on its way out.
    turn: Cell<u64>,
    again: Cell<bool>,
    follow_up: Cell<Option<Date>>,
    retry: Cell<Option<Date>>,
    has_retried: Cell<bool>,

    written: RefCell<Option<DesktopStatus>>,
    borrowed: RefCell<Borrowed>,
    own: RefCell<Own>,
    /// Your own wallpapers that Freshcoat put back, by display.
    given: RefCell<BTreeMap<String, DesktopImage>>,
    trying_on: RefCell<HashSet<String>>,
    sets: RefCell<HashMap<String, Vec<Date>>>,
    trimmed_for: RefCell<HashSet<String>>,
    late_wakes: Cell<i32>,
}

impl DesktopEngine {
    /// Set and drawn this long before it is due. In seconds, like all of these.
    pub const AHEAD: f64 = 120.0;
    pub const RETRY_AFTER: f64 = 30.0;
    /// A try-on that says it lasts longer than this is broken and doesn't count.
    pub const LONGEST_TRY_ON: f64 = 300.0;
    pub const SETS_PER_MINUTE: usize = 60;

    pub fn new(folder: WallpaperFolder, world: impl DesktopWorld + 'static) -> Self {
        Self(Rc::new_cyclic(|me| Engine {
            borrowed: RefCell::new(Borrowed::new(&folder)),
            own: RefCell::new(Own::new(&folder)),
            folder,
            world: Box::new(world),
            me: me.clone(),
            events: RefCell::default(),
            is_on: Cell::default(),
            round: RefCell::default(),
            turn: Cell::default(),
            again: Cell::default(),
            follow_up: Cell::default(),
            retry: Cell::default(),
            has_retried: Cell::default(),
            given: RefCell::default(),
            written: RefCell::default(),
            trying_on: RefCell::default(),
            sets: RefCell::default(),
            trimmed_for: RefCell::default(),
            late_wakes: Cell::default(),
        }))
    }

    pub fn start(&self) {
        let engine = &self.0;
        if engine.is_on.replace(true) {
            return;
        }
        *engine.written.borrow_mut() = engine.folder.read_status();
        *engine.borrowed.borrow_mut() = Borrowed::new(&engine.folder);
        *engine.own.borrow_mut() = Own::new(&engine.folder);
        let me = engine.me.clone();
        let events = engine.world.watch(Rc::new(move |event| {
            if let Some(engine) = me.upgrade() {
                engine.look(event);
            }
        }));
        *engine.events.borrow_mut() = Some(events);
        engine.look(DesktopEvent::Started);
    }

    pub fn stop(&self) {
        let engine = &self.0;
        engine.is_on.set(false);
        engine.again.set(false);
        let events = engine.events.take();
        drop(events);
        let round = engine.round.take();
        drop(round);
        engine.world.alarm(None, Rc::new(|| ()));
    }

    pub fn is_on(&self) -> bool {
        self.0.is_on.get()
    }

    /// Something may have changed. Cheap to call often: news during a round starts one more after it.
    pub fn look(&self, event: DesktopEvent) {
        self.0.look(event);
    }

    /// Blocks until nothing is running. For tests: the app never waits for a round.
    pub fn settle(&self) {
        run_until(|| self.0.round.borrow().is_none());
    }

    /// Ends a try-on without waiting for anything, for the moment before Freshcoat quits.
    pub fn put_back_now(&self) {
        self.0.put_back_now();
    }

    /// The file names of the drawings that must stay on disk: they are up, or wait under a picture that is only tried on.
    pub fn needed_drawings(&self) -> HashSet<String> {
        self.0.needed_drawings()
    }

    /// Whether a picture can be tried on a display now, and why not. Ask before windows are hidden for it.
    pub fn try_on_problem(&self, display: &str) -> Option<TryOnProblem> {
        self.0.try_on_problem(display)
    }

    /// Your own wallpapers from before Freshcoat first set one, by display.
    pub fn own_wallpapers(&self) -> BTreeMap<String, DesktopImage> {
        self.0.own.borrow().images().clone()
    }

    /// The connected displays your own wallpaper could go back to, and what stands in its way.
    pub fn own_wallpaper_problems(&self) -> Vec<(String, Option<DesktopProblem>)> {
        self.0.own_problems()
    }

    /// Puts your own wallpapers back on every connected display, and your own accent, and says for each display whether that
    /// worked. Clear what is set first: a display Freshcoat still has a picture for is left alone.
    pub fn put_back_own_wallpapers(&self) -> Vec<(String, Result<(), DesktopProblem>)> {
        self.0.put_back_own()
    }

    /// What the connected displays show now, without a picture that is only tried on. For `show_again`.
    pub fn shown(&self) -> BTreeMap<String, DesktopImage> {
        self.0.all_shown()
    }

    /// Puts these pictures back on `displays`, or your own wallpaper where none of them is known or its drawing is gone. Clear what
    /// is set there first, as for `put_back_own_wallpapers`. A display nothing is known of isn't in the answer.
    pub fn show_again(&self, displays: &[String], images: &BTreeMap<String, DesktopImage>) -> Vec<(String, Result<(), DesktopProblem>)> {
        self.0.show_again(displays, images)
    }

    /// macOS's accent now, and what it was matched to. For `match_again`.
    pub fn accent(&self) -> (AccentSetup, Option<AccentMatch>) {
        self.0.accent()
    }

    /// Puts that accent back, unless you picked another one since.
    pub fn match_again(&self, accent: &(AccentSetup, Option<AccentMatch>)) {
        self.0.match_again(accent);
    }
}

impl Drop for DesktopEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Engine {
    fn look(&self, event: DesktopEvent) {
        if !self.is_on.get() {
            return;
        }
        let now = self.world.now();
        if event == DesktopEvent::Clock {
            // By a clock set back both could be far away. The round that starts now does their work.
            self.retry.set(None);
            self.follow_up.set(None);
        }
        let is_due = |date: Option<Date>| date.is_some_and(|date| date <= now);
        let is_alarm = event == DesktopEvent::Alarm;
        // Only the retry itself uses up the one retry; every real event earns a new one.
        if is_alarm && is_due(self.retry.get()) {
            self.retry.set(None);
            self.has_retried.set(true);
        } else if !(is_alarm && self.follow_up.get().is_some()) {
            self.has_retried.set(false);
        }
        if matches!(event, DesktopEvent::Space | DesktopEvent::Appearance) {
            self.follow_up.set(Some(adding(now, 0.5)));
        } else if is_due(self.follow_up.get()) {
            self.follow_up.set(None);
        }
        self.again.set(true);
        self.start_round();
    }

    fn start_round(&self) {
        if self.round.borrow().is_some() {
            return;
        }
        let Some(engine) = self.me.upgrade() else { return };
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        let round = spawn(Box::pin(async move {
            let is_mine = || engine.turn.get() == turn && engine.is_on.get();
            while is_mine() && engine.again.replace(false) {
                engine.run().await;
            }
            if engine.turn.get() == turn {
                let done = engine.round.take();
                drop(done);
            }
        }));
        *self.round.borrow_mut() = Some(round);
    }

    /// Stopped, or something new happened: whatever this round still wants to do is out of date.
    fn is_stale(&self) -> bool {
        !self.is_on.get() || self.again.get()
    }
}

#[cfg(test)]
#[path = "../tests/fake_mac.rs"]
pub(crate) mod fake_mac;

#[cfg(test)]
#[path = "../tests/engine.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/engine_spaces.rs"]
mod space_tests;

#[cfg(test)]
#[path = "../tests/engine_try_on.rs"]
mod try_on_tests;

#[cfg(test)]
#[path = "../tests/engine_accent.rs"]
mod accent_tests;

#[cfg(test)]
#[path = "../tests/engine_dark.rs"]
mod dark_tests;

#[cfg(test)]
#[path = "../tests/engine_own.rs"]
mod own_tests;

#[cfg(test)]
#[path = "../tests/engine_before.rs"]
mod before_tests;
