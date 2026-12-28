use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashSet},
    future::poll_fn,
    path::{Path, PathBuf},
    rc::Rc,
    task::Poll,
};

use freshcoat_kit::{
    Date, DesktopState, DisplayInfo, DisplayMemory, Picture, PixelSize, Recipe, Rect, Running, Samples, Showing, SunLight, TryOn,
    WallpaperCollection, WallpaperFolder, adding,
};
use freshcoat_render::{AccentSetup, MacAccent, PictureCache, PictureTone, RenderError};
use jiff::tz::TimeZone;

use super::DesktopEngine;
use crate::{
    later::Later,
    lock_screen::desk::switched_off,
    spaces::file_name,
    testing::scratch,
    world::{DesktopEvent, DesktopImage, DesktopWorld},
};

type DrawFails = Rc<dyn Fn(&Recipe) -> bool>;
type WhileDrawing = Box<dyn FnOnce(&FakeMac)>;
type Alarm = (Date, Rc<dyn Fn()>);
type Report = Rc<dyn Fn(DesktopEvent)>;
type MakeEngine = Rc<dyn Fn(&Rc<FakeMac>) -> DesktopEngine>;

/// A Mac that exists only here: a clock that moves when told, displays with Spaces, and no real desktop.
pub(crate) struct FakeMac {
    pub folder: WallpaperFolder,
    pub now: Cell<Date>,
    pub displays: RefCell<Vec<DisplayInfo>>,
    pub full_screen: RefCell<BTreeSet<String>>,
    /// By display, then by Space.
    pub spaces: RefCell<BTreeMap<String, BTreeMap<i32, DesktopImage>>>,
    pub front: RefCell<BTreeMap<String, i32>>,
    /// False: macOS doesn't say what is on.
    pub says: Cell<bool>,
    pub is_dark: Cell<bool>,
    /// How bright pictures are. One that isn't named is bright.
    pub tones: RefCell<Vec<(Recipe, f64)>>,
    pub measured: RefCell<Vec<Recipe>>,
    pub fits: RefCell<Vec<(Recipe, MacAccent)>>,
    pub accent_follows: Cell<bool>,
    pub accent: RefCell<AccentSetup>,
    pub accents: RefCell<Vec<Option<i64>>>,

    pub sets: RefCell<Vec<(String, String)>>,
    /// What desktops that weren't in front got.
    pub spreads: RefCell<Vec<(String, i32, String)>>,
    /// False on a Mac whose macOS only reaches the Space in front.
    pub can_spread: Cell<bool>,
    pub draws: RefCell<Vec<(Recipe, PixelSize)>>,
    pub trims: RefCell<Vec<HashSet<String>>>,
    pub refuses: Cell<bool>,
    pub draw_fails: RefCell<DrawFails>,
    pub while_drawing: RefCell<Option<WhileDrawing>>,
    pub alarm: RefCell<Option<Alarm>>,
    pub report: RefCell<Option<Report>>,
    pub engine: RefCell<Option<DesktopEngine>>,
    pub engine_maker: RefCell<Option<MakeEngine>>,
}

pub(crate) const MBP: &str = "mbp";
pub(crate) const WIDE: &str = "38";

pub(crate) fn mine() -> DesktopImage {
    DesktopImage { file: "/System/Library/CoreServices/Finder.app".into(), scaling: Some(1), clips: Some(false) }
}

pub(crate) fn landscape() -> DesktopImage {
    DesktopImage { file: "/System/Library/CoreServices/DefaultDesktop.heic".into(), scaling: None, clips: None }
}

pub(crate) fn starter(name: &str) -> Picture {
    let id = format!("starter-{name}");
    Samples::pictures().iter().find(|picture| picture.id == id).cloned().expect("a starter")
}

pub(crate) fn starter_collection(name: &str) -> WallpaperCollection {
    let id = format!("starter-{name}");
    Samples::collections().iter().find(|collection| collection.id == id).cloned().expect("a starter")
}

pub(crate) fn recipe(name: &str) -> Recipe {
    starter(name).recipe
}

pub(crate) fn picture(name: &str) -> Showing {
    Showing::Picture(format!("starter-{name}"))
}

pub(crate) fn collection(name: &str) -> Showing {
    Showing::Collection(format!("starter-{name}"))
}

pub(crate) fn drawing(recipe: &Recipe, size: PixelSize) -> String {
    format!("{}.heic", PictureCache::key(recipe, size))
}

fn yield_once() -> impl Future<Output = ()> {
    let mut is_second = false;
    poll_fn(move |context| {
        if std::mem::replace(&mut is_second, true) {
            return Poll::Ready(());
        }
        context.waker().wake_by_ref();
        Poll::Pending
    })
}

impl FakeMac {
    pub fn new() -> Rc<Self> {
        let folder = WallpaperFolder::new(scratch("engine"));
        Samples::add(&folder).expect("starters");
        let display = |id: &str, name: &str, size| DisplayInfo::new(id, name, size, Rect::ZERO);
        let mac = Rc::new(Self {
            folder,
            now: Cell::new(Date::from_second(1_798_039_620).expect("a date")),
            displays: RefCell::new(vec![
                DisplayInfo { is_main: true, ..display(MBP, "MacBook Pro", PixelSize::new(3456, 2234)) },
                display(WIDE, "38-inch", PixelSize::new(3840, 1600)),
            ]),
            full_screen: RefCell::default(),
            spaces: RefCell::default(),
            front: RefCell::default(),
            says: Cell::new(true),
            is_dark: Cell::default(),
            tones: RefCell::default(),
            measured: RefCell::default(),
            fits: RefCell::default(),
            accent_follows: Cell::default(),
            accent: RefCell::new(AccentSetup::new(Some(MacAccent::Yellow.raw_value()), Some("1.000000 0.937255 0.690196 Yellow"))),
            accents: RefCell::default(),
            sets: RefCell::default(),
            spreads: RefCell::default(),
            can_spread: Cell::new(true),
            draws: RefCell::default(),
            trims: RefCell::default(),
            refuses: Cell::default(),
            draw_fails: RefCell::new(Rc::new(|_| false)),
            while_drawing: RefCell::default(),
            alarm: RefCell::default(),
            report: RefCell::default(),
            engine: RefCell::default(),
            engine_maker: RefCell::default(),
        });
        *mac.engine.borrow_mut() = Some(mac.make_engine());
        mac
    }

    pub fn make_engine(self: &Rc<Self>) -> DesktopEngine {
        let maker = self.engine_maker.borrow().clone();
        // As in the app: the lock screen is always in between, and switched off nobody may notice.
        maker.map_or_else(|| DesktopEngine::new(self.folder.clone(), switched_off(self)), |make| make(self))
    }

    pub fn on_engine<T>(&self, ask: impl FnOnce(&DesktopEngine) -> T) -> T {
        ask(self.engine.borrow().as_ref().expect("an engine"))
    }

    /// Everything Freshcoat remembers is on disk: this is what a crash or a restart leaves.
    pub fn restart(self: &Rc<Self>) {
        self.on_engine(DesktopEngine::stop);
        let next = self.make_engine();
        *self.engine.borrow_mut() = Some(next);
        self.start();
    }

    pub fn front_of(&self, display: &str) -> i32 {
        self.front.borrow().get(display).copied().unwrap_or(0)
    }

    pub fn goes_to(&self, display: &str, space: i32) {
        self.front.borrow_mut().insert(display.into(), space);
    }

    pub fn puts(&self, display: &str, space: i32, image: DesktopImage) {
        self.spaces.borrow_mut().entry(display.into()).or_default().insert(space, image);
    }

    pub fn space(&self, display: &str, space: i32) -> DesktopImage {
        self.spaces.borrow().get(display).and_then(|spaces| spaces.get(&space)).cloned().unwrap_or_else(mine)
    }

    pub fn on(&self, display: &str) -> DesktopImage {
        self.space(display, self.front_of(display))
    }

    pub fn shows(&self, display: &str, name: &str) -> bool {
        self.is_it(&self.on(display), display, &recipe(name))
    }

    pub fn shows_lit(&self, display: &str, name: &str, light: SunLight) -> bool {
        self.is_it(&self.on(display), display, &recipe(name).lit(Some(light)))
    }

    pub fn all_show(&self, display: &str, name: &str) -> bool {
        self.spaces.borrow().get(display).is_some_and(|spaces| spaces.values().all(|image| self.is_it(image, display, &recipe(name))))
    }

    pub fn both_show(&self, name: &str) -> bool {
        [MBP, WIDE].iter().all(|display| self.shows(display, name))
    }

    pub fn all_of_both_show(&self, name: &str) -> bool {
        [MBP, WIDE].iter().all(|display| self.all_show(display, name))
    }

    pub fn size(&self, display: &str) -> PixelSize {
        self.displays.borrow().iter().find(|known| known.id == display).expect("a display").size
    }

    fn is_it(&self, image: &DesktopImage, display: &str, recipe: &Recipe) -> bool {
        file_name(&image.file) == drawing(recipe, self.size(display))
    }

    /// Three desktops on the built-in display and two on the other, all with your own picture.
    pub fn add_desktops(&self) {
        for (display, count) in [(MBP, 3), (WIDE, 2)] {
            (0..count).for_each(|space| self.puts(display, space, mine()));
        }
    }

    pub fn start(&self) {
        self.on_engine(|engine| {
            engine.start();
            engine.settle();
        });
    }

    pub fn happens(&self, event: DesktopEvent) {
        let report = self.report.borrow().clone();
        if let Some(report) = report {
            report(event);
        }
        self.on_engine(DesktopEngine::settle);
    }

    pub fn save(&self, change: impl FnOnce(&mut DesktopState)) {
        let mut state = self.folder.read_state();
        change(&mut state);
        self.folder.save_state(&state).expect("saved");
        self.happens(DesktopEvent::Changed);
    }

    pub fn running(&self, showing: Showing) -> Option<Running> {
        Some(Running::new(showing, self.now.get()))
    }

    pub fn set_to(&self, showing: Showing) {
        self.save(|state| state.shared = self.running(showing));
    }

    /// A picture of its own for the wide display.
    pub fn memory(&self, display: &str, showing: Showing) -> (String, DisplayMemory) {
        (display.into(), DisplayMemory { name: display.into(), size: self.size(display), running: self.running(showing) })
    }

    pub fn try_on(&self, name: &str) {
        self.try_on_for(name, 180.0);
    }

    pub fn try_on_for(&self, name: &str, seconds: f64) {
        let until = adding(self.now.get(), seconds);
        self.save(|state| state.try_on = Some(TryOn { recipe: recipe(name), display: None, until }));
    }

    pub fn keep(&self, name: &str) {
        self.save(|state| {
            state.try_on = None;
            state.shared = self.running(picture(name));
        });
    }

    pub fn end_try_on(&self) {
        self.save(|state| state.try_on = None);
    }

    pub fn moves_clock(&self, seconds: f64) {
        self.now.set(adding(self.now.get(), seconds));
    }

    /// Moves the clock and rings every alarm on the way, like the real one would.
    pub fn pass(&self, seconds: f64) {
        let end = adding(self.now.get(), seconds);
        let next = || self.alarm.borrow_mut().take_if(|(date, _)| *date <= end);
        while let Some((date, ring)) = next() {
            self.now.set(self.now.get().max(date));
            ring();
            self.on_engine(DesktopEngine::settle);
        }
        self.now.set(end);
    }

    pub fn rings_in(&self) -> Option<f64> {
        self.alarm.borrow().as_ref().map(|(date, _)| freshcoat_kit::seconds_between(self.now.get(), *date))
    }

    pub fn has_alarm(&self) -> bool {
        self.alarm.borrow().is_some()
    }

    pub fn fails_drawing(&self, fails: impl Fn(&Recipe) -> bool + 'static) {
        *self.draw_fails.borrow_mut() = Rc::new(fails);
    }

    pub fn set_count(&self) -> usize {
        self.sets.borrow().len()
    }

    pub fn set_displays(&self) -> Vec<String> {
        self.sets.borrow().iter().map(|(display, _)| display.clone()).collect()
    }

    pub fn spread_count(&self) -> usize {
        self.spreads.borrow().len()
    }

    pub fn draw_count(&self) -> usize {
        self.draws.borrow().len()
    }

    pub fn problem(&self, display: &str) -> Option<String> {
        self.folder.read_status()?.displays.get(display)?.problem.clone()
    }

    pub fn slot(&self, display: &str) -> Option<String> {
        Some(self.folder.read_status()?.displays.get(display)?.slot.as_ref()?.picture.clone())
    }
}

/// `Rc<FakeMac>` with the engine's trait. Going away takes the folder along.
pub(crate) struct World(pub Rc<FakeMac>);

impl Drop for FakeMac {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder.root).ok();
    }
}

/// The engine holds the Mac and the Mac holds the engine: this ends the circle when the test does.
pub(crate) struct Bench(pub Rc<FakeMac>);

impl Bench {
    pub fn new() -> Self {
        Self(FakeMac::new())
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let engine = self.0.engine.take();
        drop(engine);
    }
}

impl std::ops::Deref for Bench {
    type Target = Rc<FakeMac>;

    fn deref(&self) -> &Rc<FakeMac> {
        &self.0
    }
}

fn found<T: Copy>(list: &RefCell<Vec<(Recipe, T)>>, recipe: &Recipe) -> Option<T> {
    list.borrow().iter().rfind(|(known, _)| known == recipe).map(|(_, value)| *value)
}

impl DesktopWorld for World {
    fn now(&self) -> Date {
        self.0.now.get()
    }

    fn zone(&self) -> TimeZone {
        TimeZone::get("Europe/Berlin").expect("a zone")
    }

    fn displays(&self) -> Vec<DisplayInfo> {
        self.0.displays.borrow().clone()
    }

    fn full_screen(&self, _: &[DisplayInfo]) -> BTreeSet<String> {
        self.0.full_screen.borrow().clone()
    }

    fn shown(&self, display: &DisplayInfo) -> Option<DesktopImage> {
        self.0.says.get().then(|| self.0.on(&display.id))
    }

    fn set(&self, image: &DesktopImage, display: &DisplayInfo) -> Result<(), String> {
        if self.0.refuses.get() {
            return Err("The file couldn't be opened.".into());
        }
        self.0.sets.borrow_mut().push((display.id.clone(), file_name(&image.file)));
        self.0.puts(&display.id, self.0.front_of(&display.id), image.clone());
        Ok(())
    }

    fn can_spread(&self) -> bool {
        self.0.can_spread.get()
    }

    fn spread(&self, file: &Path, display: &DisplayInfo) {
        assert!(self.0.can_spread.get());
        let (front, is_behind) = (self.0.front_of(&display.id), self.0.full_screen.borrow().contains(&display.id));
        for (space, shown) in self.0.spaces.borrow_mut().entry(display.id.clone()).or_default() {
            if shown.file == file || (*space == front && !is_behind) {
                continue;
            }
            self.0.spreads.borrow_mut().push((display.id.clone(), *space, file_name(file)));
            *shown = DesktopImage::filling(file);
        }
    }

    fn draw(&self, recipe: &Recipe, size: PixelSize) -> Later<Result<PathBuf, RenderError>> {
        let mac = self.0.clone();
        mac.draws.borrow_mut().push((recipe.clone(), size));
        let meanwhile = mac.while_drawing.take();
        if let Some(meanwhile) = meanwhile {
            meanwhile(&mac);
        }
        let recipe = recipe.clone();
        Box::pin(async move {
            yield_once().await;
            let fails = mac.draw_fails.borrow().clone();
            if fails(&recipe) {
                return Err(RenderError::PhotoMissing);
            }
            let folder = mac.folder.desktop();
            std::fs::create_dir_all(&folder).expect("a folder");
            let file = folder.join(drawing(&recipe, size));
            if !file.exists() {
                std::fs::write(&file, b"drawn").expect("a drawing");
            }
            Ok(file)
        })
    }

    fn trim(&self, keeping: HashSet<String>) {
        self.0.trims.borrow_mut().push(keeping);
    }

    fn is_dark(&self) -> bool {
        self.0.is_dark.get()
    }

    fn tone(&self, recipe: &Recipe) -> Later<Option<PictureTone>> {
        self.0.measured.borrow_mut().push(recipe.clone());
        let (brightness, accent) = (found(&self.0.tones, recipe), found(&self.0.fits, recipe));
        let is_known = brightness.is_some() || accent.is_some();
        let tone = PictureTone { brightness: brightness.unwrap_or(1.0), accent: accent.unwrap_or(MacAccent::Graphite), hues: None };
        Box::pin(async move {
            yield_once().await;
            is_known.then_some(tone)
        })
    }

    fn accent_follows(&self) -> bool {
        self.0.accent_follows.get()
    }

    fn accent(&self) -> AccentSetup {
        self.0.accent.borrow().clone()
    }

    fn set_accent(&self, setup: &AccentSetup) {
        *self.0.accent.borrow_mut() = setup.clone();
        self.0.accents.borrow_mut().push(setup.accent);
    }

    fn alarm(&self, date: Option<Date>, ring: Rc<dyn Fn()>) {
        *self.0.alarm.borrow_mut() = date.map(|date| (date, ring));
    }

    fn watch(&self, report: Rc<dyn Fn(DesktopEvent)>) -> Box<dyn std::any::Any> {
        *self.0.report.borrow_mut() = Some(report);
        Box::new(())
    }
}
