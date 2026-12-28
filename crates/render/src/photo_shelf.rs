use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use freshcoat_kit::{PhotoBaseSource, Recipe, WallpaperFolder, own::last_name};

/// Where a photo's file is. Nil when it isn't on this Mac (not downloaded yet, or gone).
pub trait PhotoSource: Send + Sync {
    fn file(&self, source: &PhotoBaseSource) -> Option<PathBuf>;

    /// How a picture looked before the file of its shape went away.
    fn last(&self, _recipe: &Recipe) -> Option<PathBuf> {
        None
    }
}

/// macOS's own wallpapers: `freshcoat-desktop` knows where macOS or the app downloaded them.
pub trait MacPhotos: Send + Sync {
    /// The image file of every wallpaper that is on this Mac, by its id. Looks only once unless `again`.
    fn files(&self, again: bool) -> Arc<HashMap<String, PathBuf>>;
}

/// No macOS wallpapers: for tests and fixtures.
impl MacPhotos for () {
    fn files(&self, _: bool) -> Arc<HashMap<String, PathBuf>> {
        Arc::default()
    }
}

/// Finds photo files: dropped ones in the library folder, macOS's where macOS or the app downloaded them.
pub struct PhotoShelf {
    pub folder: WallpaperFolder,
    mac: Arc<dyn MacPhotos>,
    looked: Mutex<Option<Instant>>,
    patience: Duration,
}

impl PhotoShelf {
    pub fn new(folder: WallpaperFolder, mac: Arc<dyn MacPhotos>) -> Self {
        Self { folder, mac, looked: Mutex::default(), patience: Duration::from_secs(20) }
    }

    /// Looks for a missing macOS wallpaper again after this long.
    pub fn with_patience(self, patience: Duration) -> Self {
        Self { patience, ..self }
    }
}

impl PhotoSource for PhotoShelf {
    fn last(&self, recipe: &Recipe) -> Option<PathBuf> {
        Some(self.folder.last_drawn(&last_name(recipe))).filter(|file| file.is_file())
    }

    fn file(&self, source: &PhotoBaseSource) -> Option<PathBuf> {
        match source {
            PhotoBaseSource::File(name) => self.folder.photo_file(name),
            PhotoBaseSource::Mac(id) => {
                let find = |again| self.mac.files(again).get(id).filter(|file| file.exists()).cloned();
                {
                    let mut looked = self.looked.lock().unwrap_or_else(PoisonError::into_inner);
                    looked.get_or_insert_with(Instant::now);
                }
                if let Some(there) = find(false) {
                    return Some(there);
                }
                // Downloaded, moved or cleared away since the last look.
                {
                    let mut looked = self.looked.lock().unwrap_or_else(PoisonError::into_inner);
                    if looked.is_some_and(|at| at.elapsed() <= self.patience) {
                        return None;
                    }
                    *looked = Some(Instant::now());
                }
                find(true)
            }
        }
    }
}
