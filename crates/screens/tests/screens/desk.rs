use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    time::Duration,
};

use freshcoat_kit::{DesktopStatus, DesktopStatusDisplay, DisplayInfo, Picture, PixelSize, Recipe, Rect, Samples, Showing};
use freshcoat_model::{RecordingDriver, TryThis, WallpaperModel, fixtures::Fixture};
use freshcoat_screens::{
    TryOnSession,
    try_on::{End, Progress},
};
use gpui::{AppContext, AsyncApp, Context, Entity};

pub const HALO: &str = "starter-slow-halo";
pub const POSTERS: &str = "starter-posters";

/// A MacBook and a wide display, and Slow Halo on both.
pub struct Desk {
    pub model: Entity<WallpaperModel>,
    pub driver: Rc<RecordingDriver>,
    pub displays: Rc<RefCell<Vec<DisplayInfo>>>,
    pub cx: AsyncApp,
}

impl Drop for Desk {
    fn drop(&mut self) {
        std::fs::remove_dir_all(self.read(|model| model.folder.root.clone())).ok();
    }
}

impl Desk {
    pub fn new(cx: AsyncApp) -> Self {
        let laptop = DisplayInfo { is_main: true, ..DisplayInfo::new("a", "MacBook Pro", PixelSize::new(3456, 2234), Rect::ZERO) };
        let wide = DisplayInfo::new("b", "38-inch", PixelSize::new(3840, 1600), Rect::ZERO);
        let displays = Rc::new(RefCell::new(vec![laptop, wide]));
        let shown = displays.clone();
        let fixture =
            Fixture { displays: Rc::new(move || shown.borrow().clone()), place: None, has_mac_wallpapers: false, ..Fixture::default() };
        let model = cx.update(|cx| fixture.model(cx));
        Self { model, driver: fixture.driver, displays, cx }
    }

    pub fn go<T>(&self, f: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> T) -> T {
        self.cx.clone().update_entity(&self.model, f)
    }

    pub fn read<T>(&self, f: impl FnOnce(&WallpaperModel) -> T) -> T {
        self.go(|model, _| f(model))
    }

    pub fn session(&self, recipe: Recipe, others: &[Picture]) -> Session {
        let others = others.iter().map(|picture| (picture.name.clone(), picture.recipe.clone())).collect();
        let (this, model) = (TryThis { others, ..TryThis::new(recipe, "Fresh") }, self.model.clone());
        Session::of(self.cx.clone().new(|cx| TryOnSession::new(this, model, None, cx)), self.cx.clone())
    }

    pub fn tried(&self) -> Option<Recipe> {
        self.read(|model| model.folder.read_state().try_on.map(|try_on| try_on.recipe))
    }

    pub fn shows(&self) -> Option<Showing> {
        self.read(|model| model.running(None).map(|running| running.showing.clone()))
    }

    pub fn count(&self) -> usize {
        self.read(|model| model.pictures().len())
    }

    pub fn notice(&self) -> Option<String> {
        self.read(|model| model.notice().map(|notice| notice.text.to_string()))
    }

    /// What the engine says about the MacBook.
    pub fn status(&self, file: Option<String>, problem: Option<&str>) {
        let shown = DesktopStatusDisplay { file, problem: problem.map(str::to_owned), ..Default::default() };
        self.go(|model, cx| {
            let status = DesktopStatus::new(BTreeMap::from([("a".to_owned(), shown)]), model.now());
            model.folder.save_status(&status).expect("a status");
            model.refresh(cx);
        });
    }

    pub fn unplug(&self, id: &str) {
        self.displays.borrow_mut().retain(|display| display.id != id);
    }

    pub async fn until(&self, mut is_done: impl FnMut() -> bool) {
        for _ in 0..1200 {
            if is_done() {
                return;
            }
            self.cx.background_executor().timer(Duration::from_millis(5)).await;
        }
        panic!("it never happened");
    }
}

pub struct Session {
    pub entity: Entity<TryOnSession>,
    /// How often it said that it ended.
    pub ends: Rc<Cell<usize>>,
    cx: AsyncApp,
}

impl Session {
    pub fn of(entity: Entity<TryOnSession>, cx: AsyncApp) -> Self {
        let ends = Rc::new(Cell::new(0));
        let counted = ends.clone();
        cx.update(|cx| cx.subscribe(&entity, move |_, _: &End, _| counted.set(counted.get() + 1)).detach());
        Self { entity, ends, cx }
    }

    pub fn go<T>(&self, f: impl FnOnce(&mut TryOnSession, &mut Context<TryOnSession>) -> T) -> T {
        self.cx.clone().update_entity(&self.entity, f)
    }

    pub fn read<T>(&self, f: impl FnOnce(&TryOnSession) -> T) -> T {
        self.go(|session, _| f(session))
    }

    pub fn progress(&self) -> Progress {
        self.go(|session, cx| session.progress(session.model().read(cx)))
    }

    pub fn end(&self) -> Option<End> {
        self.read(TryOnSession::end)
    }
}

pub fn starter(id: &str) -> Picture {
    Samples::pictures().iter().find(|picture| picture.id == id).expect("a starter").clone()
}

/// A picture that isn't in the library.
pub fn fresh() -> Recipe {
    Recipe { seed: 99.0, ..starter("starter-ice-halo").recipe }
}
