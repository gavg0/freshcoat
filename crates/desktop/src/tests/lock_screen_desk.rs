//! The engine, the lock screen and a made-up Mac together, for tests of all of it.

use std::{
    any::Any,
    collections::{BTreeSet, HashSet},
    sync::Mutex,
    time::Duration,
};

use freshcoat_kit::{Date, PhotoBaseSource};
use freshcoat_motion::FilmError;
use freshcoat_render::{AccentSetup, Cancel, PictureTone, RenderError};
use jiff::tz::TimeZone;

use super::{agent::Desktops, fake::*, *};
use crate::{
    engine::{DesktopEngine, fake_mac::*},
    later::{Later, run_until},
    plist::{Dict, Value},
    world::DesktopEvent,
};

/// Films nothing: a loop is ready when the test says so.
pub struct FakeFilms {
    folder: PathBuf,
    /// By name, in the order they were asked for.
    pub asked: Mutex<Vec<String>>,
    pub ends: Mutex<HashMap<String, Result<(), FilmError>>>,
    pub cancelled: Mutex<Vec<String>>,
    pub trims: Mutex<Vec<HashSet<String>>>,
}

impl FakeFilms {
    fn new(folder: &WallpaperFolder) -> Arc<Self> {
        let folder = folder.root.join("live/loops");
        std::fs::create_dir_all(&folder).expect("a folder");
        Arc::new(Self { folder, asked: Mutex::default(), ends: Mutex::default(), cancelled: Mutex::default(), trims: Mutex::default() })
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}.mov"))
    }

    pub fn asked(&self) -> Vec<String> {
        lock(&self.asked).clone()
    }

    pub fn end(&self, name: &str, end: Result<(), FilmError>) {
        lock(&self.ends).insert(name.into(), end);
    }
}

impl Films for FakeFilms {
    fn name(&self, recipe: &Recipe, size: PixelSize) -> String {
        Loops::name(recipe, size)
    }

    fn ready(&self, recipe: &Recipe, size: PixelSize) -> Option<PathBuf> {
        Some(self.file(&self.name(recipe, size))).filter(|file| file.exists())
    }

    fn make(&self, recipe: &Recipe, size: PixelSize, cancel: &Cancel, progress: &dyn Fn(f32)) -> Result<PathBuf, FilmError> {
        let name = self.name(recipe, size);
        progress(0.25);
        lock(&self.asked).push(name.clone());
        loop {
            if cancel.is_cancelled() {
                lock(&self.cancelled).push(name);
                return Err(FilmError::Cancelled);
            }
            if let Some(end) = lock(&self.ends).remove(&name) {
                end?;
                std::fs::write(self.file(&name), b"a film").expect("a film");
                return Ok(self.file(&name));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn trim(&self, keeping: &HashSet<String>, _: u64) {
        lock(&self.trims).push(keeping.clone());
    }

    fn weigh(&self, film: &Path) -> u64 {
        std::fs::metadata(film).map_or(0, |about| about.len())
    }

    /// One that is made has six.
    fn guess(&self, _: PixelSize) -> u64 {
        100
    }

    fn plays(&self, film: &Path) -> bool {
        std::fs::read(film).is_ok_and(|bytes| bytes == b"a film")
    }

    fn aspect(&self, _: &PhotoBaseSource) -> Option<f32> {
        Some(2.0)
    }
}

/// `FakeMac`'s world, with what is set there in the agent's store as well.
struct StoreWorld {
    mac: Rc<FakeMac>,
    inner: World,
    agent: Arc<FakeAgent>,
}

impl DesktopWorld for StoreWorld {
    fn now(&self) -> Date {
        self.inner.now()
    }

    fn zone(&self) -> TimeZone {
        self.inner.zone()
    }

    fn displays(&self) -> Vec<DisplayInfo> {
        self.inner.displays()
    }

    fn full_screen(&self, displays: &[DisplayInfo]) -> BTreeSet<String> {
        self.inner.full_screen(displays)
    }

    fn shown(&self, display: &DisplayInfo) -> Option<DesktopImage> {
        if self.agent.is_up(&display.id) && !self.agent.rules().names_the_last { Some(landscape()) } else { self.inner.shown(display) }
    }

    fn set(&self, image: &DesktopImage, display: &DisplayInfo) -> Result<(), String> {
        self.inner.set(image, display)?;
        self.agent.gives_picture(&display.id, &space_id(&display.id, self.mac.front_of(&display.id)), &image.file);
        Ok(())
    }

    fn can_spread(&self) -> bool {
        self.inner.can_spread()
    }

    /// Like the real one it leaves a Space alone that is said to have the picture, though that is from before the extension.
    fn spread(&self, file: &Path, display: &DisplayInfo) {
        let before = self.mac.spread_count();
        self.inner.spread(file, display);
        for (display, space, _) in self.mac.spreads.borrow().iter().skip(before) {
            self.agent.gives_picture(display, &space_id(display, *space), file);
        }
    }

    fn draw(&self, recipe: &Recipe, size: PixelSize) -> Later<Result<PathBuf, RenderError>> {
        self.inner.draw(recipe, size)
    }

    fn trim(&self, keeping: HashSet<String>) {
        self.inner.trim(keeping);
    }

    fn is_dark(&self) -> bool {
        self.inner.is_dark()
    }

    fn tone(&self, recipe: &Recipe) -> Later<Option<PictureTone>> {
        self.inner.tone(recipe)
    }

    fn accent_follows(&self) -> bool {
        self.inner.accent_follows()
    }

    fn accent(&self) -> AccentSetup {
        self.inner.accent()
    }

    fn set_accent(&self, setup: &AccentSetup) {
        self.inner.set_accent(setup);
    }

    fn alarm(&self, date: Option<Date>, ring: Rc<dyn Fn()>) {
        self.inner.alarm(date, ring);
    }

    fn watch(&self, report: Rc<dyn Fn(DesktopEvent)>) -> Box<dyn Any> {
        self.inner.watch(report)
    }
}

/// The store of this Mac before Freshcoat: your own picture on every Space.
fn own_store(mac: &FakeMac) -> (Dict, BTreeMap<String, Desktops>) {
    let own = || individual(IMAGE, BEFORE);
    let (mut spaces, mut displays, mut desktops) = (Dict::new(), Dict::new(), BTreeMap::new());
    for (id, on) in &*mac.spaces.borrow() {
        let ids: Vec<String> = on.keys().map(|space| space_id(id, *space)).collect();
        for space_id in &ids {
            spaces.insert(space_id.clone(), space(Some(own()), &[(id, own())]));
        }
        displays.insert(id.clone(), own());
        desktops.insert(id.clone(), Desktops { front: ids.first().cloned(), all: ids });
    }
    // One of a display that is long gone.
    spaces.insert("old".into(), space(None, &[("gone", own())]));
    let general = [
        ("AllSpacesAndDisplays".to_owned(), idle_only()),
        ("SystemDefault".to_owned(), own()),
        ("Displays".to_owned(), Value::Dict(displays)),
        ("Spaces".to_owned(), Value::Dict(spaces)),
    ];
    (general.into(), desktops)
}

fn date(mac: &FakeMac) -> f64 {
    mac.now.get().as_second() as f64
}

/// Around the world of all other tests. Nobody may notice.
pub fn switched_off(mac: &Rc<FakeMac>) -> LockScreenWorld<World> {
    let (root, desktops) = own_store(mac);
    let agent = FakeAgent::new(mac.folder.clone(), root, desktops, date(mac));
    let films = FakeFilms::new(&mac.folder);
    let log = Log::new(&mac.folder.root, false);
    LockScreen::with(agent, films, mac.folder.clone(), log, false).world(World(mac.clone()))
}

/// The whole of it: the engine, the lock screen and a Mac with two displays, three and two desktops.
pub struct Desk {
    pub mac: Bench,
    pub agent: Arc<FakeAgent>,
    pub films: Arc<FakeFilms>,
    lock: Rc<RefCell<Option<LockScreen>>>,
}

impl Desk {
    pub fn new(is_on: bool) -> Self {
        let mac = Bench::new();
        mac.add_desktops();
        let (root, desktops) = own_store(&mac);
        let agent = FakeAgent::new(mac.folder.clone(), root, desktops, date(&mac));
        let films = FakeFilms::new(&mac.folder);
        let desk = Self { mac, agent, films, lock: Rc::default() };
        desk.made_with(is_on);
        desk
    }

    /// What the next start of Freshcoat finds in its settings.
    pub fn made_with(&self, is_on: bool) {
        let (agent, films, lock) = (self.agent.clone(), self.films.clone(), self.lock.clone());
        *self.mac.engine_maker.borrow_mut() = Some(Rc::new(move |mac| {
            let log = Log::new(&mac.folder.root, false);
            let next = LockScreen::with(agent.clone(), films.clone(), mac.folder.clone(), log, is_on);
            let world = StoreWorld { mac: mac.clone(), inner: World(mac.clone()), agent: agent.clone() };
            *lock.borrow_mut() = Some(next.clone());
            DesktopEngine::new(mac.folder.clone(), next.world(world))
        }));
        let engine = self.mac.make_engine();
        let last = self.mac.engine.replace(Some(engine));
        drop(last);
    }

    pub fn lock(&self) -> LockScreen {
        self.lock.borrow().clone().expect("a lock screen")
    }

    pub fn start(&self) {
        self.mac.start();
        self.settle();
    }

    /// Freshcoat quits and is opened again.
    pub fn restart(&self, is_on: bool) {
        self.mac.on_engine(DesktopEngine::stop);
        self.settle();
        self.made_with(is_on);
        self.start();
    }

    /// A Freshcoat without this lock screen runs on the same library for a while.
    pub fn runs_an_older_one(&self, use_it: impl FnOnce(&Self)) {
        self.mac.on_engine(DesktopEngine::stop);
        let world = StoreWorld { mac: self.mac.clone(), inner: World(self.mac.clone()), agent: self.agent.clone() };
        let older = DesktopEngine::new(self.mac.folder.clone(), world);
        drop(self.mac.engine.replace(Some(older)));
        self.start();
        use_it(self);
        self.mac.on_engine(DesktopEngine::stop);
    }

    /// Until nothing runs but films.
    pub fn settle(&self) {
        let lock = self.lock();
        run_until(|| lock.0.turning.borrow().is_none() && lock.0.choosing.borrow().is_none());
        self.mac.on_engine(DesktopEngine::settle);
    }

    pub fn happens(&self, event: DesktopEvent) {
        self.mac.happens(event);
        self.settle();
    }

    pub fn switch(&self, on: bool) {
        self.lock().switch(on);
        self.happens(DesktopEvent::Changed);
    }

    pub fn try_again(&self) {
        self.lock().try_again();
        self.settle();
    }

    /// Sets a picture and lets the dust settle.
    pub fn set_to(&self, name: &str) {
        self.mac.set_to(picture(name));
        self.settle();
    }

    /// Time goes by, and whatever is due on the way happens.
    pub fn pass(&self, seconds: f64) {
        for _ in 0..(seconds * 2.0).ceil() as usize {
            self.agent.passes(0.5);
            self.mac.pass(0.5);
            rings(self.agent.now());
            self.settle();
        }
    }

    /// On, both displays with this picture, and the extension up.
    pub fn on_with(name: &str) -> Self {
        let desk = Self::new(true);
        desk.start();
        desk.set_to(name);
        desk.pass(8.0);
        assert_eq!(desk.lock().state(), LockScreenState::On { playing: false }, "{}", desk.log());
        assert!([MBP, WIDE].iter().all(|display| desk.agent.is_up_everywhere(display)), "{}", desk.log());
        desk
    }

    pub fn goes_to(&self, display: &str, space: i32) {
        self.mac.goes_to(display, space);
        self.agent.is_front(display, space_id(display, space));
        self.happens(DesktopEvent::Space);
    }

    pub fn scene(&self) -> Scene {
        Scene::load(&self.mac.folder).expect("a scene")
    }

    /// Whether the scene has this picture on a display.
    pub fn shows(&self, display: &str, name: &str) -> bool {
        // Asked for a display that is away, too.
        let size = if display == MBP { PixelSize::new(3456, 2234) } else { PixelSize::new(3840, 1600) };
        self.scene().displays.get(display).is_some_and(|entry| entry.name() == drawing(&recipe(name), size))
    }

    pub fn ends(&self) -> usize {
        self.agent.rules().ends
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.mac.folder.root.join("live/app.log")).unwrap_or_default()
    }

    pub fn film(&self, name: &str, display: &str) -> String {
        Loops::name(&recipe(name), self.mac.size(display))
    }

    pub fn picture_on(&self, display: &str) -> LockScreenPicture {
        self.lock().pictures().into_iter().find(|picture| picture.display == display).expect("a picture")
    }

    /// Films run on threads of their own: waits until this is so.
    pub fn wait_for(&self, what: &str, is_so: impl Fn() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(10);
        while !is_so() {
            assert!(std::time::Instant::now() < end, "never: {what}\n{}", self.log());
            std::thread::sleep(Duration::from_millis(2));
            let _task = crate::later::spawn(Box::pin(async {}));
            let turned = Cell::new(false);
            run_until(|| turned.replace(true));
            self.settle();
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        // The maker holds the lock screen, and that the world with the Mac in it.
        drop(self.mac.engine.take());
        drop(self.mac.engine_maker.take());
        drop(self.lock.take());
    }
}
