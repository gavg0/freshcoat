use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use freshcoat_kit::{Date, DisplayInfo, FocusRule, PixelSize, Place, Rect, Samples, Showing, WallpaperCollection, WallpaperFolder};
use freshcoat_model::{FilmMaker, RecordingDriver, WallpaperModel, fixtures::Fixture};
use freshcoat_render::MacAccent;
use gpui::{AppContext, AsyncApp, Context, Entity};

pub const GLASS: &str = "starter-glass-works";
pub const HALO: &str = "starter-slow-halo";
pub const POSTERS: &str = "starter-posters";
pub const PAPER: &str = "starter-paper-weather";
pub const EMBER: &str = "starter-ember-pour";
pub const GOLDEN: &str = "starter-golden-pour";
pub const LINED: &str = "starter-lined-drops";
pub const DROPS: &str = "starter-night-drops";
pub const BLUE: &str = "starter-blue-sheets";

/// 23 December 2026, 16:27 in Berlin.
pub fn now() -> Date {
    freshcoat_model::fixtures::now()
}

pub fn frankfurt() -> Place {
    Place::new("Frankfurt", 50.11, 8.68)
}

pub fn shows(id: &str) -> Showing {
    Showing::Collection(id.into())
}

pub fn laptop() -> DisplayInfo {
    DisplayInfo { is_main: true, ..DisplayInfo::new("a", "MacBook Pro", PixelSize::new(3456, 2234), Rect::ZERO) }
}

pub fn wide() -> DisplayInfo {
    DisplayInfo::new("b", "38-inch", PixelSize::new(3840, 1600), Rect::ZERO)
}

/// A model and what it believes this Mac is.
pub struct Desk {
    pub model: Entity<WallpaperModel>,
    pub driver: Rc<RecordingDriver>,
    pub displays: Rc<RefCell<Vec<DisplayInfo>>>,
    pub is_dark: Rc<Cell<bool>>,
    pub accent: Rc<Cell<Option<MacAccent>>>,
    pub folder: WallpaperFolder,
    pub cx: AsyncApp,
    is_guest: bool,
}

impl Drop for Desk {
    fn drop(&mut self) {
        if !self.is_guest {
            std::fs::remove_dir_all(&self.folder.root).ok();
        }
    }
}

impl Desk {
    pub fn new(displays: Vec<DisplayInfo>, is_dark: bool, cx: AsyncApp) -> Self {
        Self::at(now(), displays, is_dark, None, cx)
    }

    /// On `folder`, another model's library, or on a new one.
    pub fn at(at: Date, displays: Vec<DisplayInfo>, is_dark: bool, folder: Option<WallpaperFolder>, cx: AsyncApp) -> Self {
        Self::making(None, at, displays, is_dark, folder, cx)
    }

    /// With something else than macOS that makes loops of videos.
    pub fn making(
        maker: Option<Arc<dyn FilmMaker>>,
        at: Date,
        displays: Vec<DisplayInfo>,
        is_dark: bool,
        folder: Option<WallpaperFolder>,
        cx: AsyncApp,
    ) -> Self {
        let desk = Self::still(maker, at, displays, is_dark, folder, cx);
        desk.go(|model, cx| {
            Samples::add(&model.folder).unwrap();
            model.start(cx);
        });
        desk
    }

    /// On another model's library, not started yet.
    pub fn fresh(displays: Vec<DisplayInfo>, folder: WallpaperFolder, cx: AsyncApp) -> Self {
        Self::still(None, now(), displays, false, Some(folder), cx)
    }

    fn still(
        maker: Option<Arc<dyn FilmMaker>>,
        at: Date,
        displays: Vec<DisplayInfo>,
        is_dark: bool,
        folder: Option<WallpaperFolder>,
        cx: AsyncApp,
    ) -> Self {
        let (displays, is_guest) = (Rc::new(RefCell::new(displays)), folder.is_some());
        let shown = displays.clone();
        let fixture = Fixture {
            displays: Rc::new(move || shown.borrow().clone()),
            showing: None,
            is_dark: Rc::new(Cell::new(is_dark)),
            now: Some(at),
            place: None,
            has_mac_wallpapers: false,
            folder,
            ..Fixture::default()
        };
        let model = cx.update(|cx| {
            let model = fixture.fresh(cx);
            model.update(cx, |model, _| {
                if let Some(maker) = maker {
                    model.film_maker = maker;
                }
            });
            model
        });
        let folder = cx.read_entity(&model, |model, _| model.folder.clone());
        let Fixture { driver, is_dark, accent, .. } = fixture;
        Self { model, driver, displays, is_dark, accent, folder, cx, is_guest }
    }

    pub fn go<T>(&self, f: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> T) -> T {
        self.cx.clone().update_entity(&self.model, f)
    }

    pub fn read<T>(&self, f: impl FnOnce(&WallpaperModel) -> T) -> T {
        self.go(|model, _| f(model))
    }

    pub fn set(&self, showing: Showing, on: Option<&str>) {
        self.go(|model, cx| model.set(showing, on, cx));
    }

    pub fn collection(&self, id: &str) -> WallpaperCollection {
        self.read(|model| model.collection(id).cloned()).unwrap_or_else(|| panic!("no collection {id}"))
    }

    pub fn save(&self, collection: &WallpaperCollection) {
        self.go(|model, cx| model.save_collection(collection, cx));
    }

    pub fn delete(&self, picture: &str) {
        self.go(|model, cx| {
            let picture = model.picture(picture).expect("a picture").clone();
            model.delete_picture(&picture, cx);
        });
    }

    /// The picture that is up on the main display.
    pub fn up(&self) -> String {
        self.read(|model| model.showing(None)).expect("something is up").slot.picture
    }

    /// Presses the notice's button.
    pub fn undo(&self) {
        self.go(|model, cx| model.perform_notice(cx));
    }

    pub fn has_way_back(&self) -> bool {
        self.read(|model| model.notice().is_some_and(|notice| notice.action.is_some()))
    }

    pub fn notice(&self) -> Option<String> {
        self.read(|model| model.notice().map(|notice| notice.text.to_string()))
    }

    pub fn darken(&self, dark: bool) {
        self.is_dark.set(dark);
        self.go(|model, cx| model.refresh(cx));
    }

    pub async fn wait(&self, milliseconds: u64) {
        self.cx.background_executor().timer(Duration::from_millis(milliseconds)).await;
    }

    pub async fn until(&self, mut is_done: impl FnMut(&WallpaperModel) -> bool) {
        for _ in 0..6000 {
            if self.read(&mut is_done) {
                return;
            }
            self.wait(5).await;
        }
        panic!("it never happened");
    }

    pub async fn until_measured(&self) {
        self.until(|model| model.is_library_measured() && model.collections().iter().all(|one| model.dark_count(one).is_some())).await;
    }

    /// A photo outside the library.
    pub fn photo(&self, name: &str) -> PathBuf {
        let file = self.folder.root.join("camera").join(name);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        let shade = |x: u32, y: u32| image::Rgb([(x * 3) as u8, (y * 5) as u8, name.len() as u8]);
        image::RgbImage::from_fn(64, 40, shade).save(&file).expect("a photo");
        file
    }
}

pub fn sleep(picture: &str) -> FocusRule {
    FocusRule { focus: "sleep".into(), name: "Sleep".into(), picture: picture.into() }
}
