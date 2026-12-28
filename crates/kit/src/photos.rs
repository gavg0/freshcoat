//! Dropped photos nobody uses any more. They go after a while, not at once: a delete can be undone.

use crate::{
    Date, adding,
    folder::{VIDEO, WallpaperFolder},
    json,
    photo_base::PhotoBaseSource,
    picture::Picture,
    recipe::Recipe,
    state::DesktopState,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime},
};

/// Seconds a photo stays after its last picture is gone.
pub const GRACE: f64 = 7.0 * 86_400.0;

/// How old a half-written file in `photos` has to be before it counts as left by a Freshcoat that ended over it.
const LEFT: Duration = Duration::from_secs(86_400);

/// Held while photos are looked for, put in their place or deleted: sweeping, dropping and importing are on threads of their own.
pub(crate) fn photos_turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(PartialEq, Serialize, Deserialize)]
struct Stamp(#[serde(with = "json::date")] Date);

fn is_video(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|extension| extension == VIDEO)
}

pub(crate) fn hash(name: &str) -> &str {
    name.split_once('.').map_or(name, |(hash, _)| hash)
}

/// Everything in a folder, or an error when a part of it can't be read. One that isn't there is empty.
fn entries(folder: &Path) -> io::Result<Vec<PathBuf>> {
    match fs::read_dir(folder) {
        Ok(entries) => entries.map(|entry| entry.map(|entry| entry.path())).collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

impl WallpaperFolder {
    fn unused(&self) -> PathBuf {
        self.root.join("unused-photos.json")
    }

    fn write_unused(&self, waiting: &BTreeMap<String, Stamp>) {
        // Without the file everybody's week starts again. With an old one a photo could go that somebody has just brought back.
        if waiting.is_empty() || self.write(waiting, &self.unused()).is_err() {
            let _ = fs::remove_file(self.unused());
        }
    }

    /// Something is about to use these photos: their week starts again. The caller has the `photos_turn`.
    pub(crate) fn want_photos(&self, names: &BTreeSet<&str>) {
        let mut waiting: BTreeMap<String, Stamp> = self.read(&self.unused()).unwrap_or_default();
        let before = waiting.len();
        waiting.retain(|name, _| !names.iter().any(|wanted| hash(wanted) == hash(name)));
        if waiting.len() < before {
            self.write_unused(&waiting);
        }
    }

    /// The names of the photos something still needs: pictures that are there or can come back, what is tried on, unfinished work,
    /// and `also` (a photo in hand).
    /// All of `names` when a document can't be read.
    pub(crate) fn used_photos(&self, names: &BTreeSet<String>, also: &[&Recipe], now: Date) -> BTreeSet<String> {
        fn file(recipe: &Recipe) -> Option<String> {
            match &recipe.photo()?.source {
                PhotoBaseSource::File(name) => Some(name.clone()),
                PhotoBaseSource::Mac(_) => None,
            }
        }
        let mut used: BTreeSet<String> = also.iter().filter_map(|recipe| file(recipe)).collect();
        // From a newer version, perhaps: whatever it names stays.
        let named = |bytes: &[u8]| {
            let text = String::from_utf8_lossy(bytes);
            // By the hash: under another ending it shows the same video.
            names.iter().filter(|name| text.contains(hash(name))).cloned().collect::<Vec<_>>()
        };
        match fs::read(self.state()) {
            // A try-on of another shape is read as none, and nothing else in there names a photo.
            Ok(bytes) => match json::from_slice::<DesktopState>(&bytes) {
                Ok(DesktopState { try_on: Some(tried), .. }) => used.extend(file(&tried.recipe)),
                _ => used.extend(named(&bytes)),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return names.clone(),
        }
        match fs::read(self.draft()) {
            Ok(bytes) => used.extend(named(&bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return names.clone(),
        }
        let Ok(mut documents) = entries(&self.pictures()) else { return names.clone() };
        documents.retain(|file| file.extension().is_some_and(|ending| ending == "json"));
        for document in documents {
            let Ok(bytes) = fs::read(&document) else { return names.clone() };
            match json::from_slice::<Picture>(&bytes) {
                Ok(picture) if picture.deleted_at.is_some() && !picture.can_come_back(now) => {}
                Ok(picture) => used.extend(file(&picture.recipe)),
                Err(_) => used.extend(named(&bytes)),
            }
        }
        used
    }

    /// Deletes dropped photos that nothing has used for `grace` seconds, and remembers since when the others are unused.
    /// Call it at start-up and now and then, off the main thread. Returns the names of the photos that went.
    pub fn sweep_photos(&self, now: Date, grace: f64, also: &[&Recipe]) -> Vec<String> {
        let _turn = photos_turn();
        let Ok(files) = entries(&self.photos()) else { return Vec::new() };
        let (hidden, mut names): (BTreeSet<String>, BTreeSet<String>) =
            files.iter().filter_map(|file| Some(file.file_name()?.to_str()?.to_owned())).partition(|name| name.starts_with('.'));
        self.clear_photo_drafts(&hidden);
        // A video goes with its photo. One without a photo is on its own.
        let photos: BTreeSet<String> = names.iter().filter(|name| !is_video(name)).map(|name| hash(name).to_owned()).collect();
        names.retain(|name| !is_video(name) || !photos.contains(hash(name)));
        let before: BTreeMap<String, Stamp> = self.read(&self.unused()).unwrap_or_default();
        // A clock that was set back must not keep a photo forever, nor one set forward delete it.
        let since = |name: &String| before.get(name).map_or(now, |stamp| stamp.0.min(now));
        let is_over = |name: &String| adding(since(name), grace) <= now;
        let mut used = self.used_photos(&names, also, now);
        if names.difference(&used).any(is_over) {
            // Pictures are saved meanwhile, so another look before anything goes.
            used.extend(self.used_photos(&names, also, now));
        }
        let mut waiting = BTreeMap::new();
        let mut gone = Vec::new();
        for name in names.difference(&used) {
            if is_over(name) && fs::remove_file(self.photos().join(name)).is_ok() {
                gone.push(name.clone());
                // The same bytes under another ending have the same video.
                if !names.iter().any(|other| hash(other) == hash(name) && !gone.contains(other)) {
                    let _ = fs::remove_file(self.photos().join(name).with_extension(VIDEO));
                    self.forget_incoming(hash(name));
                }
            } else {
                waiting.insert(name.clone(), Stamp(since(name)));
            }
        }
        if waiting != before {
            self.write_unused(&waiting);
        }
        gone
    }

    /// What a Freshcoat that ended in the middle of an import left, up to 1 GB each. One that is being written is newer.
    fn clear_photo_drafts(&self, hidden: &BTreeSet<String>) {
        let old = SystemTime::now() - LEFT;
        for file in hidden.iter().filter(|name| name.ends_with(".tmp")).map(|name| self.photos().join(name)) {
            if fs::metadata(&file).and_then(|about| about.modified()).is_ok_and(|changed| changed < old) {
                let _ = fs::remove_file(file);
            }
        }
    }
}
