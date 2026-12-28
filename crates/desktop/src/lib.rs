//! Everything Freshcoat does with macOS itself: the desktop on every display and Space, the accent, dark mode, macOS's own
//! wallpapers, city search, the login item and macOS's panels.
//!
//! Main thread only, unless a function says otherwise. Whatever changes this Mac needs a [`RealMac`], and only the bundled
//! app can claim one.

pub mod accent;
mod appearance;
mod displays;
mod engine;
mod events;
mod fetch;
mod hidden_apps;
mod later;
mod live;
mod lock_screen;
mod login_item;
mod mac_wallpapers;
mod owner;
mod panels;
mod places;
mod plist;
mod power;
mod real;
mod spaces;
#[cfg(test)]
mod testing;
mod timer;
mod world;

pub use appearance::{MacAppearance, SystemWatch};
pub use displays::connected_displays;
pub use engine::{DesktopEngine, DesktopProblem, TryOnProblem};
pub use fetch::Fetching;
pub use freshcoat_kit::DisplayInfo;
pub use hidden_apps::HiddenApps;
pub use later::{Later, now, offload};
pub use live::LiveWorld;
pub use lock_screen::{
    Ahead, FilmSetup, Limit, LockScreen, LockScreenPicture, LockScreenRefusal, LockScreenState, LockScreenWorld, LoopState,
    lock_screen_report, moving_landscape,
};
pub use login_item::{LoginItem, LoginItemStatus};
pub use mac_wallpapers::{
    DefaultWallpaper, DefaultWallpaperScan, DefaultWallpaperStore, DownloadError, DownloadState, MacDownloads, MacWallpapers,
    MadesktopInfo, SystemFolders, WallpaperCatalogAsset,
};
pub use panels::{OpenKind, OpenPanel, pick_color, reveal, save_panel};
pub use places::{PlaceHit, PlaceSearch, find_place};
pub use power::{Rest, has_battery, is_on_battery, mac_rests};
pub use real::{RealMac, is_visiting};
pub use timer::FolderWatcher;
pub use world::{DesktopEvent, DesktopImage, DesktopWorld};
