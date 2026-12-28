use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use freshcoat_desktop::{
    Ahead, DesktopEngine, DesktopEvent, DesktopImage, DesktopProblem, FilmSetup, LiveWorld, LockScreen, LockScreenPicture, LockScreenState,
    RealMac, Rest, TryOnProblem, accent,
};
use freshcoat_kit::WallpaperFolder;
use freshcoat_motion::Loops;
use freshcoat_render::{AccentMatch, AccentSetup, MacAccent, PictureCache, ToneMeter};

use crate::Settings;

/// What the lock screen does, and what is up on it.
#[derive(Clone, Debug, PartialEq)]
pub struct LockScreenNow {
    pub state: LockScreenState,
    /// One per connected display. Of a wallpaper that isn't one of Freshcoat's drawings the recipe is None.
    pub pictures: Vec<LockScreenPicture>,
    /// How far the videos of whole collections are.
    pub ahead: Ahead,
    /// Why videos that should be made aren't for the moment.
    pub rest: Option<Rest>,
}

impl Default for LockScreenNow {
    fn default() -> Self {
        Self { state: LockScreenState::Off, pictures: Vec::new(), ahead: Ahead::default(), rest: None }
    }
}

/// What the desktop and the accent were at a moment, for Undo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesktopLook {
    /// By display, without a picture that was only tried on.
    pub images: BTreeMap<String, DesktopImage>,
    /// macOS's accent, and what it was matched to.
    pub accent: Option<(AccentSetup, Option<AccentMatch>)>,
}

/// Makes the desktop follow the state.
pub trait DesktopDriver {
    /// From now on the desktop follows. Until then nothing is touched.
    fn start(&self) {}
    /// The library or the state changed on disk. Look again now.
    fn changed(&self);
    /// Why a picture can't be tried on a display now. Ask before windows are hidden for it.
    fn try_on_problem(&self, _display: &str) -> Option<TryOnProblem> {
        None
    }
    /// Ends a try-on without waiting for anything, for the moment before Freshcoat quits.
    fn put_back_now(&self) {}
    /// The connected displays your own wallpaper from before Freshcoat could go back to, and what stands in its way.
    fn own_wallpaper_problems(&self) -> Vec<(String, Option<DesktopProblem>)> {
        Vec::new()
    }
    /// Puts it back there, and your own accent. Clear what is set first.
    fn put_back_own_wallpapers(&self) -> Vec<(String, Result<(), DesktopProblem>)> {
        Vec::new()
    }
    fn look(&self) -> DesktopLook {
        DesktopLook::default()
    }
    /// Puts these pictures back on `displays`, or your own wallpaper where none is known. Clear what is set there first.
    fn show_again(&self, _displays: &[String], _images: &BTreeMap<String, DesktopImage>) -> Vec<(String, Result<(), DesktopProblem>)> {
        Vec::new()
    }
    /// Puts the accent back, unless you picked another one since.
    fn match_again(&self, _look: &DesktopLook) {}
    /// The file names of the drawings and of their loops that must stay on disk.
    fn needed_drawings(&self) -> HashSet<String> {
        HashSet::new()
    }
    /// Whether macOS's accent follows the picture on the main display. Switching it off brings your own back.
    fn follow_accent(&self, _follows: bool) {}
    /// Sets macOS's accent once.
    fn set_accent(&self, _accent: MacAccent) {}
    /// macOS's accent and highlight as they are, and as they are to be again.
    fn accent_setup(&self) -> AccentSetup {
        AccentSetup::default()
    }
    fn set_accent_setup(&self, _setup: &AccentSetup) {}
    /// Whether pictures move on the lock screen. Switched off, the same pictures stand still there.
    fn move_on_lock_screen(&self, _moves: bool) {}
    fn lock_screen(&self) -> LockScreenNow {
        LockScreenNow::default()
    }
    /// Chooses Freshcoat for the lock screen once more, after it wasn't started or was refused.
    fn try_lock_screen_again(&self) {}
    /// Which films are made, when, and what they may take.
    fn set_films(&self, _setup: FilmSetup) {}
    /// Films that failed are tried once more. Nothing else changes.
    fn film_lock_screen_again(&self) {}
    /// Freshcoat comes back to a display where another wallpaper was picked, or to all of them.
    fn use_lock_screen_again(&self, _display: Option<&str>) {}
    /// Called on the main thread whenever `lock_screen` has another answer.
    fn on_lock_screen_change(&self, _changed: Box<dyn Fn()>) {}
}

/// The real desktop, through the engine in this process.
pub struct LiveDriver {
    engine: DesktopEngine,
    lock_screen: LockScreen,
    folder: WallpaperFolder,
    accent_follows: Rc<Cell<bool>>,
}

impl LiveDriver {
    pub fn new(cache: Arc<PictureCache>, meter: ToneMeter, settings: &Settings) -> Self {
        let folder = cache.shelf.folder.clone();
        let accent_follows = Rc::new(Cell::new(settings.accent_follows));
        let follows = accent_follows.clone();
        let loops = Arc::new(Loops::new(&folder, cache.renderer.clone(), cache.shelf.clone()));
        let lock_screen = LockScreen::new(RealMac::claim(), loops, cache.clone(), settings.moves_on_lock_screen, settings.films());
        let world = lock_screen.world(LiveWorld::new(RealMac::claim(), cache, meter, move || follows.get()));
        Self { engine: DesktopEngine::new(folder.clone(), world), lock_screen, folder, accent_follows }
    }
}

impl DesktopDriver for LiveDriver {
    fn start(&self) {
        self.engine.start();
    }

    fn changed(&self) {
        self.engine.look(DesktopEvent::Changed);
    }

    fn try_on_problem(&self, display: &str) -> Option<TryOnProblem> {
        self.engine.try_on_problem(display)
    }

    fn put_back_now(&self) {
        self.engine.put_back_now();
    }

    fn own_wallpaper_problems(&self) -> Vec<(String, Option<DesktopProblem>)> {
        self.engine.own_wallpaper_problems()
    }

    fn put_back_own_wallpapers(&self) -> Vec<(String, Result<(), DesktopProblem>)> {
        self.engine.put_back_own_wallpapers()
    }

    fn look(&self) -> DesktopLook {
        DesktopLook { images: self.engine.shown(), accent: Some(self.engine.accent()) }
    }

    fn show_again(&self, displays: &[String], images: &BTreeMap<String, DesktopImage>) -> Vec<(String, Result<(), DesktopProblem>)> {
        self.engine.show_again(displays, images)
    }

    fn match_again(&self, look: &DesktopLook) {
        if let Some(accent) = &look.accent {
            self.engine.match_again(accent);
        }
    }

    fn needed_drawings(&self) -> HashSet<String> {
        let mut needed = self.engine.needed_drawings();
        needed.extend(self.lock_screen.needed());
        needed
    }

    fn follow_accent(&self, follows: bool) {
        self.accent_follows.set(follows);
        self.changed();
    }

    fn set_accent(&self, accent: MacAccent) {
        if let Some(mac) = RealMac::claim() {
            accent::apply(mac, accent, &self.folder);
        }
    }

    fn accent_setup(&self) -> AccentSetup {
        accent::current_setup()
    }

    fn set_accent_setup(&self, setup: &AccentSetup) {
        if let Some(mac) = RealMac::claim() {
            accent::apply_setup(mac, setup);
        }
    }

    fn move_on_lock_screen(&self, moves: bool) {
        self.lock_screen.switch(moves);
        self.changed();
    }

    fn lock_screen(&self) -> LockScreenNow {
        let own = &self.lock_screen;
        LockScreenNow { state: own.state(), pictures: own.pictures(), ahead: own.ahead(), rest: own.rest() }
    }

    fn try_lock_screen_again(&self) {
        self.lock_screen.try_again();
    }

    fn set_films(&self, setup: FilmSetup) {
        self.lock_screen.set_films(setup);
    }

    fn film_lock_screen_again(&self) {
        self.lock_screen.film_again();
    }

    fn use_lock_screen_again(&self, display: Option<&str>) {
        self.lock_screen.use_again(display);
    }

    fn on_lock_screen_change(&self, changed: Box<dyn Fn()>) {
        self.lock_screen.on_change(changed);
    }
}

/// Only writes down what it was asked. For fixtures and tests.
#[derive(Default)]
pub struct RecordingDriver {
    pub changes: Cell<usize>,
    pub starts: Cell<usize>,
    pub put_backs: Cell<usize>,
    pub accents: RefCell<Vec<MacAccent>>,
    /// The accent of the made-up Mac. None is Multicolour.
    pub accent: Rc<Cell<Option<MacAccent>>>,
    pub accent_follows: Cell<Option<bool>>,
    pub try_on_problem: Cell<Option<TryOnProblem>>,
    /// Your own wallpapers from before, by display, and what stands in their way.
    pub own_wallpapers: RefCell<Vec<(String, Option<DesktopProblem>)>>,
    pub needed_drawings: RefCell<HashSet<String>>,
    pub moves_on_lock_screen: Cell<Option<bool>>,
    pub films: Cell<Option<FilmSetup>>,
    pub lock_screen_tries: Cell<usize>,
    pub lock_screen_films: Cell<usize>,
    /// The displays Freshcoat was asked back to. None is all of them.
    pub lock_screen_uses: RefCell<Vec<Option<String>>>,
    /// What `lock_screen` answers. `say_lock_screen` changes it as the real one would.
    pub lock_screen: RefCell<LockScreenNow>,
    pub lock_screen_changed: RefCell<Option<Box<dyn Fn()>>>,
}

impl RecordingDriver {
    pub fn say_lock_screen(&self, now: LockScreenNow) {
        self.lock_screen.replace(now);
        if let Some(changed) = &*self.lock_screen_changed.borrow() {
            changed();
        }
    }
}

impl DesktopDriver for RecordingDriver {
    fn start(&self) {
        self.starts.set(self.starts.get() + 1);
    }

    fn changed(&self) {
        self.changes.set(self.changes.get() + 1);
    }

    fn try_on_problem(&self, _display: &str) -> Option<TryOnProblem> {
        self.try_on_problem.get()
    }

    fn put_back_now(&self) {
        self.put_backs.set(self.put_backs.get() + 1);
    }

    fn own_wallpaper_problems(&self) -> Vec<(String, Option<DesktopProblem>)> {
        self.own_wallpapers.borrow().clone()
    }

    fn put_back_own_wallpapers(&self) -> Vec<(String, Result<(), DesktopProblem>)> {
        let own = self.own_wallpapers.take();
        *self.own_wallpapers.borrow_mut() = own.iter().filter(|(_, problem)| problem.is_some()).cloned().collect();
        own.into_iter().map(|(display, problem)| (display, problem.map_or(Ok(()), Err))).collect()
    }

    fn show_again(&self, displays: &[String], _images: &BTreeMap<String, DesktopImage>) -> Vec<(String, Result<(), DesktopProblem>)> {
        let mut others = self.own_wallpapers.take();
        let asked = others.extract_if(.., |(display, _)| displays.contains(display)).collect();
        self.own_wallpapers.replace(asked);
        let done = self.put_back_own_wallpapers();
        self.own_wallpapers.borrow_mut().extend(others);
        done
    }

    fn needed_drawings(&self) -> HashSet<String> {
        self.needed_drawings.borrow().clone()
    }

    fn follow_accent(&self, follows: bool) {
        self.accent_follows.set(Some(follows));
    }

    fn set_accent(&self, accent: MacAccent) {
        self.accents.borrow_mut().push(accent);
        self.accent.set(Some(accent));
    }

    fn accent_setup(&self) -> AccentSetup {
        AccentSetup { accent: self.accent.get().map(MacAccent::raw_value), highlight: None }
    }

    fn set_accent_setup(&self, setup: &AccentSetup) {
        self.accent.set(setup.accent.and_then(MacAccent::from_raw_value));
    }

    fn move_on_lock_screen(&self, moves: bool) {
        self.moves_on_lock_screen.set(Some(moves));
    }

    fn lock_screen(&self) -> LockScreenNow {
        self.lock_screen.borrow().clone()
    }

    fn try_lock_screen_again(&self) {
        self.lock_screen_tries.set(self.lock_screen_tries.get() + 1);
    }

    fn set_films(&self, setup: FilmSetup) {
        self.films.set(Some(setup));
    }

    fn film_lock_screen_again(&self) {
        self.lock_screen_films.set(self.lock_screen_films.get() + 1);
    }

    fn use_lock_screen_again(&self, display: Option<&str>) {
        self.lock_screen_uses.borrow_mut().push(display.map(str::to_owned));
    }

    fn on_lock_screen_change(&self, changed: Box<dyn Fn()>) {
        self.lock_screen_changed.replace(Some(changed));
    }
}
