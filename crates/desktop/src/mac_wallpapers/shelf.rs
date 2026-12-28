use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use freshcoat_kit::WallpaperFolder;
use freshcoat_render::{Drawn, MacPhotos, PhotoFile};

use super::store::{DefaultWallpaperScan, DefaultWallpaperStore, SystemFolders};

/// macOS's wallpapers for the whole app: looked up once, with their small previews. Safe from any thread; everything that
/// says so reads files, so call it off the main thread.
pub struct MacWallpapers {
    storage: PathBuf,
    system: SystemFolders,
    scan: Mutex<Option<Known>>,
    previews: Mutex<Previews>,
}

#[derive(Clone)]
struct Known {
    scan: Arc<DefaultWallpaperScan>,
    files: Arc<HashMap<String, PathBuf>>,
}

#[derive(Default)]
struct Previews {
    turn: u64,
    images: HashMap<PathBuf, (Drawn, u64)>,
}

impl MacWallpapers {
    /// Pixels on the longer side of a preview.
    pub const PREVIEW: usize = 560;
    /// How many bytes of previews stay in memory.
    const MEMORY: usize = 64 * 1_048_576;

    pub fn new(folder: &WallpaperFolder) -> Self {
        Self::with(folder, SystemFolders::default())
    }

    pub fn with(folder: &WallpaperFolder, system: SystemFolders) -> Self {
        Self { storage: folder.root.clone(), system, scan: Mutex::default(), previews: Mutex::default() }
    }

    /// The first call reads a few hundred small files, and so does every one with `again`.
    pub fn scan(&self, again: bool) -> Arc<DefaultWallpaperScan> {
        self.look(again).scan
    }

    /// What was found last. None before the first look.
    pub fn known(&self) -> Option<Arc<DefaultWallpaperScan>> {
        Some(lock(&self.scan).as_ref()?.scan.clone())
    }

    fn look(&self, again: bool) -> Known {
        let mut known = lock(&self.scan);
        if let Some(known) = known.as_ref().filter(|_| !again) {
            return known.clone();
        }
        let scan = DefaultWallpaperStore::scan(&self.storage, &self.system);
        let mut files = scan.files.clone();
        files.extend(scan.items.iter().filter_map(|item| Some((item.id.clone(), item.bundled_file.clone()?))));
        known.insert(Known { scan: Arc::new(scan), files: Arc::new(files) }).clone()
    }

    /// Removes one Freshcoat downloaded and looks again. Says how many bytes that freed. Reads files.
    pub fn remove_download(&self, id: &str) -> io::Result<u64> {
        let freed = DefaultWallpaperStore::remove_download(id, &self.storage)?;
        self.look(true);
        Ok(freed)
    }

    /// The small preview of a file if it is in memory. Cheap enough to ask while drawing a page.
    pub fn known_preview(&self, file: &Path) -> Option<Drawn> {
        let mut previews = lock(&self.previews);
        previews.turn += 1;
        let turn = previews.turn;
        let (drawn, used) = previews.images.get_mut(file)?;
        *used = turn;
        Some(drawn.clone())
    }

    /// Reads it otherwise. None when it can't be read.
    pub fn preview(&self, file: &Path) -> Option<Drawn> {
        if let Some(known) = self.known_preview(file) {
            return Some(known);
        }
        let drawn = PhotoFile::load(file, 0, Self::PREVIEW).ok()?.drawn().ok()?;
        lock(&self.previews).keep(file, drawn.clone(), Self::MEMORY);
        Some(drawn)
    }

    /// Lets go of the previews. The files bring them back.
    pub fn empty_memory(&self) {
        lock(&self.previews).images.clear();
    }
}

impl Previews {
    fn keep(&mut self, file: &Path, drawn: Drawn, limit: usize) {
        self.turn += 1;
        self.images.insert(file.to_owned(), (drawn, self.turn));
        while self.images.len() > 1 && self.images.values().map(|(drawn, _)| drawn.bytes()).sum::<usize>() > limit {
            let Some(oldest) = self.images.iter().min_by_key(|(_, (_, used))| *used).map(|(file, _)| file.clone()) else { return };
            self.images.remove(&oldest);
        }
    }
}

impl MacPhotos for MacWallpapers {
    fn files(&self, again: bool) -> Arc<HashMap<String, PathBuf>> {
        self.look(again).files
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::testing::scratch;

    #[test]
    fn looks_once_until_it_is_told_to_look_again() {
        let dir = scratch("shelf");
        let system = SystemFolders { pictures: dir.join("Pictures"), assets: dir.join("Assets"), user: None };
        fs::create_dir_all(dir.join("macOS")).unwrap();
        fs::create_dir_all(&system.pictures).unwrap();
        fs::write(system.pictures.join("Mac Blue.heic"), b"1").unwrap();
        fs::write(dir.join("macOS/Peak.heic"), b"12345").unwrap();
        let mac = MacWallpapers::with(&WallpaperFolder { root: dir.clone() }, system);
        assert!(mac.known().is_none());
        let names = |again| {
            let mut names: Vec<_> = mac.files(again).keys().cloned().collect();
            names.sort();
            names
        };
        assert_eq!(names(false), ["Mac Blue", "Peak"]);
        fs::write(dir.join("macOS/Dome.heic"), b"1").unwrap();
        assert_eq!(names(false).len(), 2);
        assert_eq!(names(true).len(), 3);
        assert_eq!(mac.remove_download("Peak").unwrap(), 5);
        assert_eq!(names(false), ["Dome", "Mac Blue"]);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn previews_stay_small() {
        let drawn = |bytes: usize| Drawn::new(bytes / 4, 1, vec![0; bytes].into());
        let mut previews = Previews::default();
        for name in ["a", "b", "c"] {
            previews.keep(Path::new(name), drawn(40), 100);
        }
        let mut left: Vec<_> = previews.images.keys().map(|file| file.to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["b", "c"]);
    }
}
