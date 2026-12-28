//! A Mac that exists only here, with the engine of the app: what lies on its displays is what somebody would see.

use std::{
    any::Any,
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use freshcoat_desktop::{
    DesktopEngine, DesktopEvent, DesktopImage, DesktopProblem, DesktopWorld, Later, MacWallpapers, SystemFolders, now,
};
use freshcoat_kit::{Date, DisplayInfo, PixelSize, Place, Recipe, WallpaperFolder, new_id};
use freshcoat_model::{DesktopDriver, DesktopLook, Setup, WallpaperModel, fixtures};
use freshcoat_render::{AccentSetup, MacAccent, PictureCache, PictureTone, RenderError};
use gpui::{AppContext, AsyncApp};
use jiff::tz::TimeZone;

use crate::stand::Stand;

pub struct Mac {
    folder: WallpaperFolder,
    pub displays: RefCell<Vec<DisplayInfo>>,
    up: RefCell<BTreeMap<String, DesktopImage>>,
    problem: RefCell<Option<String>>,
    accent: RefCell<AccentSetup>,
}

struct World(Rc<Mac>);

struct Driver(DesktopEngine);

/// The desk on that Mac. Displays are the built-in one (main) and a wide one, each with a wallpaper of its own.
pub struct Whole {
    pub stand: Stand,
    pub mac: Rc<Mac>,
    driver: Rc<Driver>,
}

/// What somebody sees, with macOS's accent, and what is kept.
pub type Seen = (Vec<(String, String)>, Option<i64>, freshcoat_kit::DesktopState);

pub fn studio() -> DisplayInfo {
    fixtures::displays().remove(2)
}

fn own(display: &str) -> DesktopImage {
    let app = match display {
        "mbp" => "Finder",
        "38" => "Dock",
        _ => "SystemUIServer",
    };
    DesktopImage { file: format!("/System/Library/CoreServices/{app}.app").into(), scaling: Some(1), clips: Some(false) }
}

impl Whole {
    pub async fn new(cx: AsyncApp) -> Self {
        let support = PathBuf::from(std::env::var_os("FRESHCOAT_SUPPORT_DIR").expect("set in main"));
        let folder = WallpaperFolder::new(support.join(format!("mac-{}", new_id())));
        let mut displays = fixtures::displays();
        displays.truncate(2);
        let mac = Rc::new(Mac {
            folder: folder.clone(),
            displays: RefCell::new(displays),
            up: RefCell::default(),
            problem: RefCell::default(),
            accent: RefCell::new(AccentSetup::new(Some(MacAccent::Graphite.raw_value()), None)),
        });
        let driver = Rc::new(Driver(DesktopEngine::new(folder.clone(), World(mac.clone()))));
        let nowhere = SystemFolders { pictures: support.join("none"), assets: support.join("none"), user: None };
        let connected = mac.clone();
        let setup = Setup {
            mac: Arc::new(MacWallpapers::with(&folder, nowhere)),
            folder,
            thumbnails: support.join("Caches/thumbnails"),
            driver: Some(driver.clone()),
            now: Some(fixtures::now()),
            zone: Some(TimeZone::UTC),
            displays: Rc::new(move || connected.displays.borrow().clone()),
            is_dark: Rc::new(|| false),
            accent: Rc::new(|| Some(MacAccent::Blue)),
        };
        let model = cx.update(|cx| {
            let model = cx.new(|cx| WallpaperModel::new(setup, cx));
            model.update(cx, |model, cx| {
                model.start(cx);
                model.set_place(Some(Place::new("Frankfurt", 50.11, 8.68)), cx);
            });
            model
        });
        driver.0.start();
        let whole = Self { stand: Stand::on(model, Rc::default(), cx).await, mac, driver };
        whole.settle();
        whole
    }

    /// Until everything that was asked of the desktop is done and heard of.
    pub fn settle(&self) {
        self.driver.0.settle();
        self.stand.go(|model, cx| model.refresh(cx));
        self.driver.0.settle();
    }

    /// Other displays than before.
    pub fn connect(&self, displays: Vec<DisplayInfo>) {
        *self.mac.displays.borrow_mut() = displays;
        self.driver.0.look(DesktopEvent::Displays);
        self.settle();
    }

    pub fn problem(&self, problem: Option<&str>) {
        *self.mac.problem.borrow_mut() = problem.map(str::to_owned);
    }

    pub fn seen(&self) -> Seen {
        let name = |file: &Path| file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let displays = self.mac.displays.borrow();
        let shown = displays.iter().map(|display| (display.id.clone(), name(&self.mac.on(&display.id).file))).collect();
        (shown, self.mac.accent.borrow().accent, self.stand.state())
    }

    /// While nothing can be saved.
    pub fn full<T>(&self, act: impl FnOnce(&Stand) -> T) -> T {
        let allow = |mode| fs::set_permissions(&self.mac.folder.root, fs::Permissions::from_mode(mode)).expect("a folder of ours");
        allow(0o555);
        let done = act(&self.stand);
        allow(0o755);
        done
    }
}

impl Mac {
    fn on(&self, display: &str) -> DesktopImage {
        self.up.borrow().get(display).cloned().unwrap_or_else(|| own(display))
    }
}

impl DesktopDriver for Driver {
    fn changed(&self) {
        self.0.look(DesktopEvent::Changed);
    }

    fn own_wallpaper_problems(&self) -> Vec<(String, Option<DesktopProblem>)> {
        self.0.own_wallpaper_problems()
    }

    fn put_back_own_wallpapers(&self) -> Vec<(String, Result<(), DesktopProblem>)> {
        self.0.put_back_own_wallpapers()
    }

    fn look(&self) -> DesktopLook {
        DesktopLook { images: self.0.shown(), accent: Some(self.0.accent()) }
    }

    fn show_again(&self, displays: &[String], images: &BTreeMap<String, DesktopImage>) -> Vec<(String, Result<(), DesktopProblem>)> {
        self.0.show_again(displays, images)
    }

    fn match_again(&self, look: &DesktopLook) {
        self.0.match_again(look.accent.as_ref().expect("an accent"));
    }
}

impl DesktopWorld for World {
    fn now(&self) -> Date {
        fixtures::now()
    }

    fn zone(&self) -> TimeZone {
        TimeZone::UTC
    }

    fn displays(&self) -> Vec<DisplayInfo> {
        self.0.displays.borrow().clone()
    }

    fn full_screen(&self, _: &[DisplayInfo]) -> BTreeSet<String> {
        BTreeSet::new()
    }

    fn shown(&self, display: &DisplayInfo) -> Option<DesktopImage> {
        Some(self.0.on(&display.id))
    }

    fn set(&self, image: &DesktopImage, display: &DisplayInfo) -> Result<(), String> {
        if let Some(problem) = self.0.problem.borrow().clone() {
            return Err(problem);
        }
        self.0.up.borrow_mut().insert(display.id.clone(), image.clone());
        Ok(())
    }

    fn can_spread(&self) -> bool {
        false
    }

    fn spread(&self, _: &Path, _: &DisplayInfo) {}

    fn draw(&self, recipe: &Recipe, size: PixelSize) -> Later<Result<PathBuf, RenderError>> {
        let file = self.0.folder.desktop().join(format!("{}.heic", PictureCache::key(recipe, size)));
        now(fs::create_dir_all(self.0.folder.desktop())
            .and_then(|()| fs::write(&file, b"drawn"))
            .map(|()| file)
            .map_err(|error| RenderError::Failed(error.to_string())))
    }

    fn trim(&self, _: HashSet<String>) {}

    fn is_dark(&self) -> bool {
        false
    }

    /// Any accent, but the same one for the same picture and never the one from before.
    fn tone(&self, recipe: &Recipe) -> Later<Option<PictureTone>> {
        const FITS: [MacAccent; 4] = [MacAccent::Blue, MacAccent::Red, MacAccent::Green, MacAccent::Purple];
        let sum: usize = PictureCache::key(recipe, PixelSize::new(1, 1)).bytes().map(usize::from).sum();
        now(Some(PictureTone { brightness: 1.0, accent: FITS[sum % FITS.len()], hues: None }))
    }

    fn accent_follows(&self) -> bool {
        true
    }

    fn accent(&self) -> AccentSetup {
        self.0.accent.borrow().clone()
    }

    fn set_accent(&self, setup: &AccentSetup) {
        *self.0.accent.borrow_mut() = setup.clone();
    }

    fn alarm(&self, _: Option<Date>, _: Rc<dyn Fn()>) {}

    fn watch(&self, _: Rc<dyn Fn(DesktopEvent)>) -> Box<dyn Any> {
        Box::new(())
    }
}
