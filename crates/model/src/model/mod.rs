//! Everything the pages show and do. Pages never write files or touch the desktop themselves: they call a method here, which
//! saves, updates what is in memory in the same turn and tells the driver.

mod adjust;
mod collections;
mod coming;
mod dark;
mod deleted;
mod desktop;
mod exchange;
mod history;
mod images;
mod left;
pub mod library;
mod life;
pub(crate) mod lock_screen;
mod made;
mod notices;
mod order;
mod photos;
mod pictures;
mod reading;
mod recent;
mod shapes;
mod staying;
mod unfinished;
mod videos;
mod welcome;

use std::{
    any::Any,
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use freshcoat_desktop::{DesktopImage, MacDownloads, MacWallpapers};
use freshcoat_kit::{
    CollectionID, Date, DesktopState, DesktopStatus, DisplayInfo, PhotoBase, Picture, PictureID, PictureSlot, Place, Recipe,
    WallpaperCollection, WallpaperFolder,
};
use freshcoat_render::{DrawingFiles, MacAccent, PhotoShelf, PictureCache, PicturePool, ToneMeter, WallpaperRenderer};
use gpui::{Context, SharedString, Task};
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

use crate::{DesktopDriver, LiveDriver, LockScreenNow, Settings};
pub use adjust::Setting;
pub use coming::Arrived;
use dark::Tone;
pub use deleted::Gone;
pub use desktop::Before;
pub use images::{DraggedImage, ImageOut};
pub use left::LeftOver;
pub use made::Added;
pub use notices::Notice;
pub use recent::Recent;
pub use shapes::Lack;
pub use unfinished::Unfinished;
pub use videos::FilmMaker;
use videos::{LiveFilmMaker, Videos};

/// What the Studio opens with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub recipe: Recipe,
    pub name: String,
    /// The library picture it changes. None makes a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PictureID>,
    /// A new picture goes in here too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<CollectionID>,
}

impl Draft {
    pub fn new(recipe: Recipe, name: impl Into<String>) -> Self {
        Self { recipe, name: name.into(), picture: None, collection: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhotoInHand {
    pub photo: PhotoBase,
    /// "Lone Tree"
    pub name: String,
    pub collection: Option<CollectionID>,
}

impl PhotoInHand {
    pub fn new(photo: PhotoBase, name: impl Into<String>) -> Self {
        Self { photo, name: name.into(), collection: None }
    }
}

type Ask<T> = Rc<dyn Fn() -> T>;

/// Where a model lives and what it asks. Fixtures and tests replace everything that is this Mac's.
pub struct Setup {
    pub folder: WallpaperFolder,
    pub thumbnails: PathBuf,
    pub mac: Arc<MacWallpapers>,
    /// None: the real desktop.
    pub driver: Option<Rc<dyn DesktopDriver>>,
    /// A set time instead of the real one. Then nothing on this Mac is watched either.
    pub now: Option<Date>,
    pub zone: Option<TimeZone>,
    pub displays: Ask<Vec<DisplayInfo>>,
    pub is_dark: Ask<bool>,
    pub accent: Ask<Option<MacAccent>>,
}

impl Setup {
    /// This Mac and its library.
    pub fn live() -> Self {
        let folder = WallpaperFolder::live();
        Self {
            mac: Arc::new(MacWallpapers::new(&folder)),
            folder,
            thumbnails: DrawingFiles::thumbnail_folder(),
            driver: None,
            now: None,
            zone: None,
            displays: Rc::new(freshcoat_desktop::connected_displays),
            is_dark: Rc::new(freshcoat_desktop::MacAppearance::is_dark),
            accent: Rc::new(freshcoat_desktop::accent::current),
        }
    }
}

/// One for the app; every page reads the same one.
pub struct WallpaperModel {
    pictures: HashMap<PictureID, Picture>,
    /// Collections that aren't deleted, oldest first.
    collections: Vec<WallpaperCollection>,
    deleted: deleted::Deleted,
    state: DesktopState,
    status: Option<DesktopStatus>,
    displays: Vec<DisplayInfo>,
    now: Date,
    is_dark: bool,
    accent: Option<MacAccent>,
    has_own_wallpaper: bool,
    /// Displays that weren't connected when what was there before went back on the others, with what that was. None is your own
    /// wallpaper. Until Freshcoat quits.
    owed: BTreeMap<String, Option<DesktopImage>>,
    /// Every display that was unplugged, one after the other.
    unplugged: Vec<String>,
    settings: Settings,
    photo_arrivals: usize,
    is_loaded: bool,
    is_on_trial: bool,

    /// What the Studio opens with. Set it before opening `Route::Studio`.
    pub draft: Option<Draft>,
    kept: unfinished::Kept,
    /// What `Route::Photo` finishes. Set it before opening it.
    pub photo_in_hand: Option<PhotoInHand>,
    notice: Option<Notice>,
    history: history::History,
    taught: Vec<made::Taught>,
    shapes: shapes::Shapes,
    adjusted: Option<adjust::Adjusted>,
    recent: Vec<Recent>,
    work: Option<coming::Work>,
    bringing: Arc<()>,
    /// The notice that offers what was on before.
    way_back: Option<u64>,

    pub folder: WallpaperFolder,
    pub pool: Arc<PicturePool>,
    pub meter: ToneMeter,
    /// macOS's own wallpapers.
    pub mac: Arc<MacWallpapers>,
    /// Their downloads, which go on when you leave the page.
    pub downloads: MacDownloads,
    driver: Rc<dyn DesktopDriver>,
    lock_screen: LockScreenNow,
    said_moving: lock_screen::SaidMoving,
    connected: Ask<Vec<DisplayInfo>>,
    mac_is_dark: Ask<bool>,
    mac_accent: Ask<Option<MacAccent>>,
    fixed_now: Option<Date>,
    fixed_zone: Option<TimeZone>,
    zone: TimeZone,
    /// The time zone's city, for when no place was set.
    city: Place,

    watchers: Vec<Box<dyn Any>>,
    tasks: Vec<Task<()>>,
    notice_timer: Option<Task<()>>,
    notices: u64,
    /// Said when no other notice is up, and whether it is a problem.
    later: Vec<notices::News>,
    /// The id of the notice that says how far the videos are.
    progress: Option<u64>,
    videos: Videos,
    /// Makes photos and loops of your videos.
    pub film_maker: Arc<dyn FilmMaker>,
    /// What was measured, with the recipe it was measured for.
    tones: HashMap<PictureSlot, Tone>,
    measuring: Option<Task<()>>,
    /// Collections that are measured before all others.
    wanted: Vec<CollectionID>,
    /// Running collections as the desktop had them before a change that still waits for a measurement.
    pace: HashMap<CollectionID, WallpaperCollection>,
    is_waiting: bool,
    open_pages: usize,
    newer_version: Option<SharedString>,
    resting: Option<Task<()>>,
    /// How long the drawn pictures stay in memory after the last page closed.
    pub rest: Duration,
}

impl WallpaperModel {
    /// The app's. It does nothing before `start`.
    pub fn live(cx: &mut Context<Self>) -> Self {
        Self::new(Setup::live(), cx)
    }

    pub fn new(setup: Setup, cx: &mut Context<Self>) -> Self {
        let Setup { folder, thumbnails, mac, driver, now, zone: fixed_zone, displays, is_dark, accent } = setup;
        let shelf = Arc::new(PhotoShelf::new(folder.clone(), mac.clone()));
        let cache = Arc::new(PictureCache::new(shelf.clone(), WallpaperRenderer::shared(), thumbnails));
        let meter = ToneMeter::new(folder.clone(), shelf, cache.renderer.clone());
        let settings = Settings::read(&folder);
        let driver = driver.unwrap_or_else(|| Rc::new(LiveDriver::new(cache.clone(), meter.clone(), &settings)));
        let (stirred, lock_screen) = async_channel::bounded(1);
        driver.on_lock_screen_change(Box::new(move || _ = stirred.try_send(())));
        cx.spawn(async move |this, cx| {
            while lock_screen.recv().await.is_ok() {
                if this.update(cx, |model, cx| model.read_lock_screen(cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        let (changed, downloads) = async_channel::unbounded();
        cx.spawn(async move |this, cx| {
            while downloads.recv().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        })
        .detach();
        let zone = fixed_zone.clone().unwrap_or_else(TimeZone::system);
        Self {
            pictures: HashMap::new(),
            collections: Vec::new(),
            deleted: Default::default(),
            state: DesktopState::default(),
            status: None,
            displays: Vec::new(),
            now: now.unwrap_or_else(freshcoat_kit::now),
            is_dark: false,
            accent: None,
            has_own_wallpaper: false,
            owed: BTreeMap::new(),
            unplugged: Vec::new(),
            settings,
            photo_arrivals: 0,
            is_loaded: false,
            is_on_trial: false,
            draft: None,
            kept: Default::default(),
            photo_in_hand: None,
            notice: None,
            history: Default::default(),
            taught: Vec::new(),
            shapes: Default::default(),
            adjusted: None,
            recent: Vec::new(),
            work: None,
            bringing: Arc::default(),
            way_back: None,
            folder,
            pool: Arc::new(PicturePool::new(cache)),
            meter,
            mac,
            downloads: MacDownloads::new(move || _ = changed.try_send(())),
            lock_screen: driver.lock_screen(),
            said_moving: Default::default(),
            driver,
            connected: displays,
            mac_is_dark: is_dark,
            mac_accent: accent,
            fixed_now: now,
            fixed_zone,
            city: Place::time_zone_city(&zone),
            zone,
            watchers: Vec::new(),
            tasks: Vec::new(),
            notice_timer: None,
            notices: 0,
            later: Vec::new(),
            progress: None,
            videos: Videos::default(),
            film_maker: Arc::new(LiveFilmMaker),
            tones: HashMap::new(),
            measuring: None,
            wanted: Vec::new(),
            pace: HashMap::new(),
            is_waiting: false,
            open_pages: 0,
            newer_version: None,
            resting: None,
            rest: Duration::from_secs(30),
        }
    }

    pub fn cache(&self) -> &Arc<PictureCache> {
        self.pool.cache()
    }

    /// Pictures that aren't deleted, by id.
    pub fn pictures(&self) -> &HashMap<PictureID, Picture> {
        &self.pictures
    }

    /// Collections that aren't deleted, oldest first.
    pub fn collections(&self) -> &[WallpaperCollection] {
        &self.collections
    }

    pub fn state(&self) -> &DesktopState {
        &self.state
    }

    pub fn status(&self) -> Option<&DesktopStatus> {
        self.status.as_ref()
    }

    pub fn displays(&self) -> &[DisplayInfo] {
        &self.displays
    }

    /// Moves on every half minute, so times and the timeline stay right.
    pub fn now(&self) -> Date {
        self.now
    }

    pub fn zone(&self) -> &TimeZone {
        &self.zone
    }

    /// Whether macOS is in dark mode.
    pub fn is_dark(&self) -> bool {
        self.is_dark
    }

    pub fn accent(&self) -> Option<MacAccent> {
        self.accent
    }

    /// Whether `put_own_back` has something to put back: a picture of Freshcoat's is still up, and what was there before is known.
    pub fn has_own_wallpaper(&self) -> bool {
        self.has_own_wallpaper
    }

    /// Whether Freshcoat's window can be seen. It lives on while it is hidden.
    pub fn has_open_page(&self) -> bool {
        self.open_pages > 0
    }

    pub fn has_menu_bar_item(&self) -> bool {
        !self.settings.hides_menu_bar_item
    }

    /// Whether buttons, sliders and dice can be heard.
    pub fn has_sounds(&self) -> bool {
        !self.settings.is_silent
    }

    pub fn looks_for_updates(&self) -> bool {
        !self.settings.never_looks_for_updates
    }

    pub fn lets_agents_in(&self) -> bool {
        self.settings.lets_agents_in
    }

    /// A newer Freshcoat that somebody could get now.
    pub fn newer_version(&self) -> Option<&SharedString> {
        self.newer_version.as_ref()
    }

    /// The tool that was open last on Home.
    pub fn home_tool(&self) -> Option<&str> {
        self.settings.home_tool.as_deref()
    }

    /// Whether macOS's accent follows the picture on the main display. Off until you switch it on in Settings.
    pub fn accent_follows(&self) -> bool {
        self.settings.accent_follows
    }

    /// Counts up when a photo file arrives or goes, so pictures that waited for one draw again.
    pub fn photo_arrivals(&self) -> usize {
        self.photo_arrivals
    }

    /// False until the library was read once.
    pub fn is_loaded(&self) -> bool {
        self.is_loaded
    }

    /// The line at the bottom of the window. `show` replaces it.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }
}
