//! The lock screen that moves: while it is on, Freshcoat's own wallpaper extension draws the desktop instead of macOS.
//!
//! The engine knows nothing of it. It works on a `LockScreenWorld`, which writes `live/scene.json` for the extension where
//! `LiveWorld` would set a file, and keeps Freshcoat chosen as macOS's wallpaper. Whatever goes wrong ends with the same picture
//! set the plain way.

mod agent;
mod ahead;
mod choose;
mod films;
mod give_back;
mod hand_over;
mod log;
mod memo;
mod pluginkit;
mod real;
mod refusal;
mod scene;
mod state;
mod store;
mod studio;
mod watch;
mod whose;
mod world;

use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::Arc,
};

use freshcoat_kit::{DisplayInfo, PixelSize, Recipe, WallpaperFolder};
use freshcoat_motion::Loops;
use freshcoat_render::PictureCache;

use crate::{
    Rest,
    later::{Running, spawn},
    real::RealMac,
    world::{DesktopImage, DesktopWorld},
};
use agent::{Agent, Mark, NoAgent};
pub use ahead::{Ahead, FilmSetup, Limit};
use films::{Films, LiveFilms};
use hand_over::Choosing;
use log::Log;
use memo::Memo;
pub use real::{lock_screen_report, moving_landscape};
pub use refusal::LockScreenRefusal;
use scene::{Entry, Scene};
pub use state::{LockScreenPicture, LockScreenState, LoopState};
use store::Store;
use studio::Studio;
use watch::{Act, Report, Seen, Up, Watch};
pub use world::LockScreenWorld;

/// The extension's bundle id, which is its name in macOS's store too.
const PROVIDER: &str = match option_env!("FRESHCOAT_LIVE_ID") {
    Some(id) => id,
    None => "dev.gavg.freshcoat.live",
};
/// Which of its wallpapers. There is only this one.
const CHOICE: &str = "freshcoat";

/// One per app: the engine's world and the pages share it. Main thread only. Clones are the same one.
#[derive(Clone)]
pub struct LockScreen(Rc<Inner>);

impl LockScreen {
    /// `mac` None (lab, development build): reads everything, changes nothing, and its state is `NotInstalled`.
    pub fn new(mac: Option<RealMac>, loops: Arc<Loops>, cache: Arc<PictureCache>, is_on: bool, setup: FilmSetup) -> Self {
        let folder = cache.shelf.folder.clone();
        let agent: Arc<dyn Agent> = match mac {
            Some(mac) => Arc::new(real::RealAgent::new(mac, &folder)),
            None => Arc::new(NoAgent),
        };
        let log = if mac.is_some() { Log::new(&folder.root, true) } else { Log::none() };
        let own = Self::with(agent, Arc::new(LiveFilms { loops, cache }), folder, log, is_on);
        own.0.setup.set(setup);
        own
    }

    fn with(agent: Arc<dyn Agent>, films: Arc<dyn Films>, folder: WallpaperFolder, log: Log, is_on: bool) -> Self {
        let memo = Memo::load(&folder);
        let is_installed = agent.is_installed();
        let version = agent.version();
        Self(Rc::new_cyclic(|me| Inner {
            me: me.clone(),
            scene: RefCell::new(Scene::load(&folder).unwrap_or_default()),
            has_fallen: Cell::new(memo.gave_up.as_ref() == Some(&version)),
            watch: RefCell::new(Watch::new(memo.worked.as_ref() == Some(&version))),
            memo: RefCell::new(memo),
            agent,
            films,
            folder,
            log: Arc::new(log),
            is_installed,
            version,
            is_on: Cell::new(is_on),
            has_begun: Cell::default(),
            world: RefCell::default(),
            known: RefCell::default(),
            wanted: RefCell::default(),
            round: RefCell::default(),
            ahead: RefCell::default(),
            coming: RefCell::default(),
            setup: Cell::default(),
            stocked: Cell::default(),
            plain_at: RefCell::default(),
            heals: RefCell::default(),
            undo_at: Cell::default(),
            store: RefCell::default(),
            choosing: RefCell::default(),
            is_forced: Cell::default(),
            refusal: RefCell::default(),
            studio: RefCell::default(),
            report: Cell::default(),
            changed: RefCell::default(),
            told: RefCell::default(),
            turning: RefCell::default(),
            alarm: RefCell::default(),
            ear: RefCell::default(),
        }))
    }

    /// Wraps the world the engine works on.
    pub fn world<W: DesktopWorld + 'static>(&self, world: W) -> LockScreenWorld<W> {
        LockScreenWorld::new(self.clone(), world)
    }

    /// Called on the main thread whenever `state` or `pictures` changed, at most about ten times a second while a loop is made.
    /// Never from inside one of these functions.
    pub fn on_change(&self, changed: impl Fn() + 'static) {
        *self.0.changed.borrow_mut() = Some(Rc::new(changed));
    }

    /// The switch in Settings. Keeping the setting and the engine's `look` afterwards are the caller's.
    pub fn switch(&self, on: bool) {
        self.0.switch(on);
    }

    pub fn is_on(&self) -> bool {
        self.0.is_on.get()
    }

    /// After `NotStarted` or `Refused`: chooses again and gives everything new tries. Displays where another wallpaper was picked
    /// stay as they are. Does nothing while Freshcoat is being chosen or switched off.
    pub fn try_again(&self) {
        self.0.try_again();
    }

    /// Films that failed are tried once more. Nothing else changes.
    pub fn film_again(&self) {
        self.0.film_again();
    }

    /// How many films are made ahead, what they may take, and when they are made.
    pub fn set_films(&self, setup: FilmSetup) {
        self.0.set_films(setup);
    }

    /// Freshcoat comes back to a display where another wallpaper was picked, or to all of them.
    pub fn use_again(&self, display: Option<&str>) {
        self.0.use_again(display);
    }

    pub fn state(&self) -> LockScreenState {
        self.0.state()
    }

    /// What is up on every connected display and how far its loop is.
    pub fn pictures(&self) -> Vec<LockScreenPicture> {
        self.0.pictures()
    }

    /// How far the loops of the running collections are.
    pub fn ahead(&self) -> Ahead {
        self.0.stocked.get()
    }

    /// Why films that should be made aren't for the moment.
    pub fn rest(&self) -> Option<Rest> {
        self.0.studio.borrow().rest
    }

    /// The file names of loops and stills that have to stay on disk.
    pub fn needed(&self) -> HashSet<String> {
        self.0.needed()
    }
}

/// A picture the engine set for good on a display.
#[derive(Clone, Debug)]
struct Wanted {
    still: PathBuf,
}

/// What the engine did in its last round, or in the one that is running.
#[derive(Default)]
struct Round {
    drawn: Vec<String>,
    spread: HashSet<String>,
}

/// One of Freshcoat's own drawings. macOS hands paths back with links resolved.
fn is_drawing(folder: &WallpaperFolder, file: &Path) -> bool {
    let folder = folder.desktop();
    let Some(parent) = file.parent() else { return false };
    parent == folder || folder.canonicalize().is_ok_and(|folder| parent == folder)
}

type Told = (LockScreenState, Vec<LockScreenPicture>, Ahead, Option<Rest>);

struct Inner {
    me: Weak<Inner>,
    agent: Arc<dyn Agent>,
    films: Arc<dyn Films>,
    folder: WallpaperFolder,
    log: Arc<Log>,
    is_installed: bool,
    version: String,

    is_on: Cell<bool>,
    /// The extension doesn't work here at the moment: plain pictures, as if it was off.
    has_fallen: Cell<bool>,
    /// The engine runs.
    has_begun: Cell<bool>,
    world: RefCell<Option<Rc<dyn DesktopWorld>>>,

    scene: RefCell<Scene>,
    /// Which recipe and size a drawing's file name stands for.
    known: RefCell<HashMap<String, (Recipe, PixelSize)>>,
    /// By display.
    wanted: RefCell<BTreeMap<String, Wanted>>,
    round: RefCell<Round>,
    ahead: RefCell<Vec<String>>,
    /// Everything the running collections show, for each display.
    coming: RefCell<Vec<(Recipe, PixelSize)>>,
    setup: Cell<FilmSetup>,
    stocked: Cell<Ahead>,

    /// When a display was last given a picture past the extension. macOS's store takes a moment to say so.
    plain_at: RefCell<HashMap<String, f64>>,
    /// How often a display was taken back from the extension while this is off, for each Space.
    heals: RefCell<HashMap<(String, Option<String>), u32>>,
    undo_at: Cell<Option<f64>>,
    store: RefCell<Option<(Mark, Option<Rc<Store>>)>>,
    memo: RefCell<Memo>,
    choosing: RefCell<Option<Choosing>>,
    is_forced: Cell<bool>,
    refusal: RefCell<Option<LockScreenRefusal>>,

    watch: RefCell<Watch>,
    studio: RefCell<Studio>,
    /// What the log said last.
    report: Cell<Option<(Option<i32>, u64)>>,

    changed: RefCell<Option<Rc<dyn Fn()>>>,
    told: RefCell<Option<Told>>,
    turning: RefCell<Option<Running>>,
    alarm: RefCell<Option<Box<dyn Any>>>,
    ear: RefCell<Option<Box<dyn Any>>>,
}

impl Inner {
    fn is_active(&self) -> bool {
        self.is_installed && self.is_on.get() && !self.has_fallen.get()
    }

    fn world(&self) -> Option<Rc<dyn DesktopWorld>> {
        self.world.borrow().clone()
    }

    fn displays(&self) -> Vec<DisplayInfo> {
        self.world().map(|world| world.displays()).unwrap_or_default()
    }

    fn is_drawing(&self, file: &Path) -> bool {
        is_drawing(&self.folder, file)
    }

    /// Looks at everything on the main queue's next turn, never in here: pages and the engine call in the middle of their work.
    fn soon(&self) {
        if self.turning.borrow().is_some() {
            return;
        }
        let me = self.me.clone();
        let turning = spawn(Box::pin(async move {
            let Some(me) = me.upgrade() else { return };
            let ended = me.turning.take();
            me.turn();
            drop(ended);
        }));
        *self.turning.borrow_mut() = Some(turning);
    }

    fn turn(&self) {
        if self.has_begun.get() {
            let waits = [self.undo(), self.heal(), self.keep_chosen(), self.watch_over(), self.film()];
            let ring = {
                let me = self.me.clone();
                move || {
                    if let Some(me) = me.upgrade() {
                        me.soon();
                    }
                }
            };
            let wait = waits.into_iter().flatten().min_by(f64::total_cmp);
            let alarm = wait.map(|wait| self.agent.alarm(wait.max(0.1), Rc::new(ring)));
            drop(self.alarm.replace(alarm));
        }
        self.tell();
    }

    fn tell(&self) {
        let now = (self.state(), self.pictures(), self.stocked.get(), self.studio.borrow().rest);
        let last = self.told.replace(Some(now.clone()));
        if last.as_ref() == Some(&now) {
            return;
        }
        if last.is_none_or(|(state, ..)| state != now.0) {
            self.log.say(format!("state: {:?}", now.0));
        }
        let changed = self.changed.borrow().clone();
        if let Some(changed) = changed {
            changed();
        }
    }

    /// Process and report, and how long until the next look.
    fn watch_over(&self) -> Option<f64> {
        if !self.is_active() {
            return None;
        }
        let displays = self.displays();
        let is_any_ours = displays.iter().any(|display| self.is_chosen(&display.id));
        let (now, is_awake) = (self.agent.now(), self.agent.is_awake());
        if self.choosing.borrow().is_some() || !is_any_ours {
            self.watch.borrow_mut().wakes(now, self.agent.date(), is_awake);
            return None;
        }
        let covered = self.world()?.full_screen(&displays);
        let (process, bits) = (self.agent.process(), self.agent.report());
        let said = Some((process, bits));
        if self.report.replace(said) != said {
            let Report { revision, surfaces, playing, problem, .. } = Report::read(bits);
            let process = process.map_or("not running".to_owned(), |id| format!("process {id}"));
            self.log.say(format!("extension: {process}, revision {revision}, {surfaces} surfaces, {playing} playing, problem {problem}"));
        }
        let seen = Seen {
            now,
            date: self.agent.date(),
            is_awake,
            is_visible: displays.iter().any(|display| !covered.contains(&display.id)),
            process,
            report: Report::read(bits),
            revision: self.scene.borrow().revision,
        };
        if !seen.report.has_broken_film() {
            self.studio.borrow_mut().unplayable.clear();
        }
        let had_worked = self.watch.borrow().has_worked;
        let (act, wait) = self.watch.borrow_mut().look(seen);
        if !had_worked && self.watch.borrow().has_worked {
            self.log.say(format!("the extension {} works on this Mac", self.version));
            let mut memo = self.memo.borrow_mut();
            (memo.worked, memo.gave_up) = (Some(self.version.clone()), None);
            memo.save(&self.folder);
        }
        match act {
            Act::Nothing => (),
            Act::Post => {
                let what = if seen.report.has_broken_film() { "has a loop that can't be played" } else { "isn't up yet" };
                self.log.say(format!("revision {} {what}: said again", seen.revision));
                self.agent.post();
            }
            Act::LookAtFilms => self.look_at_films(),
            Act::Revive { reason, extension_too } => {
                self.log.say(format!("{reason}: macOS starts it again"));
                self.choose(true, extension_too, true);
                return None;
            }
            Act::GiveUp { reason } => {
                self.log.say(format!("{reason}: plain pictures from now on"));
                self.fall_back();
                return None;
            }
        }
        Some(wait)
    }

    fn state(&self) -> LockScreenState {
        if !self.is_installed {
            return LockScreenState::NotInstalled;
        }
        if !self.is_on.get() {
            return LockScreenState::Off;
        }
        if let Some(reason) = &*self.refusal.borrow() {
            return LockScreenState::Refused(reason.clone());
        }
        if self.has_fallen.get() {
            return LockScreenState::NotStarted;
        }
        if self.choosing.borrow().as_ref().is_some_and(|choosing| !choosing.is_revival) {
            return LockScreenState::Starting;
        }
        let ours: Vec<String> = self.displays().into_iter().map(|display| display.id).filter(|id| self.is_chosen(id)).collect();
        if !ours.is_empty() {
            return match self.watch.borrow().up() {
                Up::Yes { playing } => LockScreenState::On { playing },
                Up::Waiting => LockScreenState::Starting,
                Up::Late => LockScreenState::NotStarted,
            };
        }
        let wanted = self.wanted_displays();
        if wanted.is_empty() {
            // Nothing is set in Freshcoat: there is nothing to start.
            return LockScreenState::On { playing: false };
        }
        let memo = self.memo.borrow();
        let declined = |display: &DisplayInfo| memo.displays.get(&display.id).filter(|choice| choice.declined);
        if let Some(declined) = wanted.iter().map(declined).collect::<Option<Vec<_>>>() {
            return LockScreenState::Refused(LockScreenRefusal::Picked(declined.iter().find_map(|choice| choice.other_app.clone())));
        }
        // macOS lost the choice several times, and the next try is minutes away.
        if self.watch.borrow().budget.wait(self.agent.now()).is_none_or(|wait| wait > Watch::LATE) {
            return LockScreenState::NotStarted;
        }
        LockScreenState::Starting
    }

    fn pictures(&self) -> Vec<LockScreenPicture> {
        let Some(world) = self.world() else { return Vec::new() };
        let picture = |display: DisplayInfo| {
            let entry = self.up(&world, &display)?;
            let movement = self.movement(&entry);
            let is_declined = self.is_on.get() && self.is_declined(&display.id);
            let other_app =
                self.memo.borrow().displays.get(&display.id).filter(|_| is_declined).and_then(|choice| choice.other_app.clone());
            Some(LockScreenPicture { display: display.id, still: entry.still, recipe: entry.recipe, movement, is_declined, other_app })
        };
        world.displays().into_iter().filter_map(picture).collect()
    }

    /// What the display shows, by the extension or without it.
    fn up(&self, world: &Rc<dyn DesktopWorld>, display: &DisplayInfo) -> Option<Entry> {
        if self.is_active() && self.is_chosen(&display.id) {
            return self.scene.borrow().on(&display.id).cloned();
        }
        let DesktopImage { file, .. } = world.shown(display)?;
        Some(if self.is_drawing(&file) { self.entry(&file) } else { Entry::of(&file) })
    }
}

#[cfg(test)]
#[path = "../tests/lock_screen_store.rs"]
mod store_tests;

#[cfg(test)]
#[path = "../tests/lock_screen_parts.rs"]
mod part_tests;

#[cfg(test)]
#[path = "../tests/lock_screen_records.rs"]
mod records;

#[cfg(test)]
#[path = "../tests/lock_screen_mac.rs"]
mod fake;

#[cfg(test)]
#[path = "../tests/lock_screen_desk.rs"]
pub(crate) mod desk;

#[cfg(test)]
#[path = "../tests/lock_screen.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/lock_screen_picks.rs"]
mod pick_tests;

#[cfg(test)]
#[path = "../tests/lock_screen_others.rs"]
mod other_tests;

#[cfg(test)]
#[path = "../tests/lock_screen_trouble.rs"]
mod trouble_tests;

#[cfg(test)]
#[path = "../tests/lock_screen_days.rs"]
mod day_tests;

#[cfg(test)]
#[path = "../tests/lock_screen_films.rs"]
mod film_tests;
