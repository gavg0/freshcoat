//! A library to build and photograph pages with: the samples, three displays, a clock that stands still and a desktop that
//! only writes down what it was asked.

use std::{
    cell::Cell,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Once},
    time::Duration,
};

use freshcoat_desktop::{MacWallpapers, SystemFolders};
use freshcoat_kit::{Date, DisplayInfo, PixelSize, Place, Rect, Samples, Showing, WallpaperFolder, new_id};
use freshcoat_render::{Cancel, MacAccent, Quality};
use gpui::{App, AppContext, Entity};
use jiff::tz::TimeZone;

use crate::{RecordingDriver, WallpaperModel, model::Setup};

/// 23 December 2026, 16:27 in Frankfurt: Sunset until 17:35.
pub fn now() -> Date {
    Date::constant(1_798_039_620, 0)
}

/// `FRESHCOAT_LAB_DAY=lisbon`: the same time there, for pictures that are published.
fn is_in_lisbon() -> bool {
    std::env::var("FRESHCOAT_LAB_DAY").is_ok_and(|day| day == "lisbon")
}

/// The MacBook's own (main), a wide one and a large one.
pub fn displays() -> Vec<DisplayInfo> {
    let main = DisplayInfo {
        is_built_in: true,
        has_notch: true,
        is_main: true,
        ..DisplayInfo::new("mbp", "Built-in display", PixelSize::new(3456, 2234), Rect::new(0.0, 0.0, 1728.0, 1117.0))
    };
    vec![
        main,
        DisplayInfo::new("38", "Wide display", PixelSize::new(3840, 1600), Rect::new(1728.0, -240.0, 3840.0, 1600.0)),
        DisplayInfo::new("studio", "Studio Display", PixelSize::new(5120, 2880), Rect::new(-2560.0, 0.0, 2560.0, 1440.0)),
    ]
}

/// What a fixture starts with. Change it, then call `model`.
pub struct Fixture {
    pub displays: Rc<dyn Fn() -> Vec<DisplayInfo>>,
    pub showing: Option<Showing>,
    /// Set it and call `refresh` to switch macOS's appearance.
    pub is_dark: Rc<Cell<bool>>,
    pub accent: Rc<Cell<Option<MacAccent>>>,
    /// None: the real clock, and what happens on this Mac is watched.
    pub now: Option<Date>,
    pub place: Option<Place>,
    /// macOS's own wallpapers of this Mac (only read), or none.
    pub has_mac_wallpapers: bool,
    /// The library of 0.3, which stays as it is. False: what a new library begins with today.
    pub has_samples: bool,
    /// None: a new one, see `support`.
    pub folder: Option<WallpaperFolder>,
    pub driver: Rc<RecordingDriver>,
}

impl Default for Fixture {
    fn default() -> Self {
        let driver = RecordingDriver::default();
        driver.accent.set(Some(MacAccent::Blue));
        // `FRESHCOAT_LAB_STARTERS=1 scripts/lab.sh …` shows the pages with today's starters.
        let has_samples = std::env::var_os("FRESHCOAT_LAB_STARTERS").is_none();
        let showing = if has_samples { "starter-slow-halo" } else { "starter-blue-hour" };
        *driver.own_wallpapers.borrow_mut() = displays().into_iter().map(|display| (display.id, None)).collect();
        Self {
            displays: Rc::new(displays),
            showing: Some(Showing::Collection(showing.into())),
            is_dark: Rc::default(),
            accent: driver.accent.clone(),
            now: Some(if is_in_lisbon() { now() + jiff::Span::new().hours(1) } else { now() }),
            place: Some(if is_in_lisbon() { Place::new("Lisbon", 38.72, -9.14) } else { Place::new("Frankfurt", 50.11, 8.68) }),
            has_mac_wallpapers: true,
            has_samples,
            folder: None,
            driver: Rc::new(driver),
        }
    }
}

/// The usual one: Slow Halo is on every display.
pub fn model(cx: &mut App) -> Entity<WallpaperModel> {
    Fixture::default().model(cx)
}

impl Fixture {
    pub fn model(&self, cx: &mut App) -> Entity<WallpaperModel> {
        let model = self.fresh(cx);
        model.update(cx, |model, cx| {
            if self.has_samples {
                Samples::add(&model.folder).expect("the samples");
            }
            model.start(cx);
            model.know_tips_in_lab(cx);
            if let Some(showing) = &self.showing {
                model.set(showing.clone(), None, cx);
            }
            if self.place.is_some() {
                model.set_place(self.place.clone(), cx);
            }
            model.forget_steps();
        });
        model
    }

    /// Not started yet, so nothing is on disk.
    pub fn fresh(&self, cx: &mut App) -> Entity<WallpaperModel> {
        let folder = self.folder.clone().unwrap_or_else(new_folder);
        let nowhere = || SystemFolders { pictures: folder.root.join("none"), assets: folder.root.join("none"), user: None };
        let system = if self.has_mac_wallpapers { SystemFolders::default() } else { nowhere() };
        let (is_dark, accent) = (self.is_dark.clone(), self.accent.clone());
        let setup = Setup {
            mac: Arc::new(MacWallpapers::with(&folder, system)),
            thumbnails: support().join("Caches/thumbnails"),
            driver: Some(self.driver.clone()),
            now: self.now,
            zone: TimeZone::get(if is_in_lisbon() { "Europe/Lisbon" } else { "Europe/Berlin" }).ok(),
            displays: self.displays.clone(),
            is_dark: Rc::new(move || is_dark.get()),
            accent: Rc::new(move || accent.get()),
            folder,
        };
        cx.new(|cx| WallpaperModel::new(setup, cx))
    }
}

/// Labs, and tests with a `main` of their own, name a folder in `target/lab`. Any other `FRESHCOAT_SUPPORT_DIR` is somebody's library.
fn support() -> PathBuf {
    let is_ours =
        |dir: &PathBuf| dir.components().zip(dir.components().skip(1)).any(|(a, b)| a.as_os_str() == "target" && b.as_os_str() == "lab");
    let named = std::env::var_os("FRESHCOAT_SUPPORT_DIR").map(PathBuf::from).filter(is_ours);
    named.unwrap_or_else(|| std::env::temp_dir().join("freshcoat-fixtures"))
}

const PREFIX: &str = "fixture-";

/// Empty, and the ones of the runs before are gone. Another test may be running, so it only counts what is hours old.
fn new_folder() -> WallpaperFolder {
    static SWEPT: Once = Once::new();
    let is_driven = freshcoat_ui::lab::is_driven();
    let sweep = || {
        let is_old = |folder: &fs::DirEntry| {
            let age = folder.metadata().and_then(|about| about.modified()).ok().and_then(|then| then.elapsed().ok());
            is_driven || age.is_some_and(|age| age > Duration::from_secs(6 * 3600))
        };
        let folders = fs::read_dir(support()).into_iter().flatten().flatten();
        for folder in folders.filter(|folder| folder.file_name().to_string_lossy().starts_with(PREFIX) && is_old(folder)) {
            fs::remove_dir_all(folder.path()).ok();
        }
    };
    if is_driven {
        sweep();
    } else {
        SWEPT.call_once(sweep);
    }
    // Short, or a socket in it has no room.
    let name: String = new_id().chars().filter(char::is_ascii_alphanumeric).take(10).collect();
    WallpaperFolder::new(support().join(format!("{PREFIX}{name}")))
}

/// A photo as it comes from a camera: one of the starters, drawn into a file. Blocks for a moment.
pub fn photo_file(model: &WallpaperModel, starter: &str, to: &Path) -> io::Result<()> {
    let missing = || io::Error::other(format!("there is no starter {starter}"));
    let picture = Samples::pictures().iter().find(|picture| picture.id == starter).ok_or_else(missing)?;
    let cache = model.cache();
    let drawn = cache.renderer.image(&picture.recipe, PixelSize::new(2400, 1600), Quality::Full, &*cache.shelf, &Cancel::new());
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    drawn.and_then(|drawn| drawn.write(to, 0.9)).map_err(|error| io::Error::other(error.to_string()))
}
