//! macOS's own wallpapers: which there are, their previews, getting one from Apple and removing it again.

mod catalog;
mod download;
mod shelf;
mod store;

pub use catalog::{DefaultWallpaper, MadesktopInfo, WallpaperCatalogAsset};
pub(crate) use download::move_file;
pub use download::{DownloadError, DownloadState, MacDownloads};
pub use shelf::MacWallpapers;
pub use store::{DefaultWallpaperScan, DefaultWallpaperStore, SystemFolders};
