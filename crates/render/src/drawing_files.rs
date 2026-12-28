use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use freshcoat_kit::WallpaperFolder;

/// The drawings kept on disk: display-sized ones next to the library and thumbnails in Caches. They can all be drawn again.
pub struct DrawingFiles {
    folder: WallpaperFolder,
    thumbnails: PathBuf,
}

impl DrawingFiles {
    /// The most either kind may take before the ones not used the longest go.
    pub const DESKTOP_LIMIT: u64 = 150 * 1_048_576;
    pub const THUMBNAIL_LIMIT: u64 = 100 * 1_048_576;

    pub fn new(folder: WallpaperFolder, thumbnails: PathBuf) -> Self {
        Self { folder, thumbnails }
    }

    /// Where thumbnails belong when the app runs.
    pub fn thumbnail_folder() -> PathBuf {
        WallpaperFolder::caches().join("wallpaper-thumbnails")
    }

    pub fn bytes(&self) -> u64 {
        list(&self.folder.desktop()).iter().chain(&list(&self.thumbnails)).map(|drawing| drawing.size).sum()
    }

    /// Removes every drawing but the ones in use and those of the last minute: the engine may be about to put one up.
    /// `keeping` holds file names, because macOS hands paths back with links resolved.
    pub fn clear(&self, keeping: &HashSet<String>) {
        let recent = SystemTime::now() - Duration::from_secs(60);
        for drawing in list(&self.folder.desktop()) {
            if drawing.date < recent && !drawing.is_in(keeping) {
                drawing.remove();
            }
        }
        list(&self.thumbnails).iter().for_each(Drawing::remove);
    }

    /// Removes the drawings that weren't used the longest, down to `limit`.
    pub fn trim(folder: &Path, keeping: &HashSet<String>, limit: u64) {
        let mut all = list(folder);
        all.sort_by_key(|drawing| std::cmp::Reverse(drawing.date));
        let mut total = 0;
        for drawing in all {
            total += drawing.size;
            if total > limit && !drawing.is_in(keeping) {
                drawing.remove();
            }
        }
    }

    /// The files not used the longest go first when there are too many.
    pub(crate) fn mark_used(file: &Path) {
        let _ = File::options().append(true).open(file).and_then(|file| file.set_modified(SystemTime::now()));
    }
}

struct Drawing {
    file: PathBuf,
    date: SystemTime,
    size: u64,
}

impl Drawing {
    fn is_in(&self, names: &HashSet<String>) -> bool {
        self.file.file_name().and_then(|name| name.to_str()).is_some_and(|name| names.contains(name))
    }

    fn remove(&self) {
        let _ = fs::remove_file(&self.file);
    }
}

fn list(folder: &Path) -> Vec<Drawing> {
    let Ok(files) = fs::read_dir(folder) else { return Vec::new() };
    files
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|kind| kind == "heic"))
        .filter_map(|file| {
            let about = fs::metadata(&file).ok()?;
            Some(Drawing { date: about.modified().ok()?, size: about.len(), file })
        })
        .collect()
}
