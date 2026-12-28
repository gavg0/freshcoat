//! Own videos on their way into the library: the original waits in `live/incoming` until its loop is made.

use crate::folder::{VIDEO, WallpaperFolder, documents};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashSet},
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// How videos end that Freshcoat takes.
pub const VIDEO_ENDINGS: [&str; 3] = ["mov", "mp4", "m4v"];

/// A video that still has to become the loop of its photo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    /// The photo's hash.
    pub hash: String,
    pub file: PathBuf,
    pub note: IncomingNote,
}

/// Kept beside the video, so that Freshcoat knows after a restart what it was doing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IncomingNote {
    /// What to call it.
    pub name: String,
    /// How often it was begun and didn't get through.
    pub tries: u32,
}

pub(crate) fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// `<hash>.<ending>` of a photo or a video, taken apart.
pub(crate) fn hash_of(file: &Path) -> Option<&str> {
    file.file_name()?.to_str()?.split_once('.').map(|(hash, _)| hash).filter(|hash| is_hash(hash))
}

impl WallpaperFolder {
    pub fn incoming(&self) -> PathBuf {
        self.root.join("live/incoming")
    }

    /// Where the loops of drawn pictures are. All of them can be made again.
    pub fn loops(&self) -> PathBuf {
        self.root.join("live/loops")
    }

    fn note_file(&self, hash: &str) -> PathBuf {
        self.incoming().join(format!("{hash}.json"))
    }

    /// Puts a video, or a clone of one that is in `incoming` already, in its place there. The note comes first: a video without
    /// one would be made without its name, a note without a video is nothing.
    pub fn await_loop(&self, hash: &str, draft: &Path, name: &str) -> io::Result<Incoming> {
        let ending = draft.extension().unwrap_or_default().to_string_lossy();
        let file = self.incoming().join(format!("{hash}.{ending}"));
        let note = IncomingNote { name: name.to_owned(), tries: 0 };
        self.note_incoming(hash, &note)?;
        fs::rename(draft, &file)?;
        Ok(Incoming { hash: hash.to_owned(), file, note })
    }

    pub fn note_incoming(&self, hash: &str, note: &IncomingNote) -> io::Result<()> {
        self.write(note, &self.note_file(hash))
    }

    /// Every video whose loop isn't made yet, the one that came first first.
    pub fn all_incoming(&self) -> Vec<Incoming> {
        let entries = fs::read_dir(self.incoming()).into_iter().flatten().flatten();
        let mut found: Vec<_> = entries
            .filter_map(|entry| {
                let file = entry.path();
                let hash = hash_of(&file).filter(|_| is_video_file(&file) && file.is_file())?.to_owned();
                let note = self.read(&self.note_file(&hash)).unwrap_or_default();
                let since = fs::metadata(self.note_file(&hash)).and_then(|found| found.created()).ok();
                Some((since, Incoming { hash, file, note }))
            })
            .collect();
        found.sort_by(|a, b| (a.0, &a.1.hash).cmp(&(b.0, &b.1.hash)));
        found.dedup_by(|a, b| a.1.hash == b.1.hash);
        found.into_iter().map(|(_, video)| video).collect()
    }

    /// The video isn't needed any more: its loop is made, or nobody wants one.
    pub fn forget_incoming(&self, hash: &str) {
        for ending in VIDEO_ENDINGS {
            let _ = fs::remove_file(self.incoming().join(format!("{hash}.{ending}")));
        }
        let _ = fs::remove_file(self.note_file(hash));
    }

    /// Removes what an ended Freshcoat left half done in `incoming`. Only for start-up, before anything comes in.
    pub fn clear_incoming_drafts(&self) {
        let videos: BTreeSet<String> = self.all_incoming().into_iter().map(|video| video.hash).collect();
        for note in documents(&self.incoming()) {
            if hash_of(&note).is_none_or(|hash| !videos.contains(hash)) {
                let _ = fs::remove_file(note);
            }
        }
        for entry in fs::read_dir(self.incoming()).into_iter().flatten().flatten() {
            let file = entry.path();
            let is_known = hash_of(&file).is_some() && (is_video_file(&file) || file.extension().is_some_and(|ending| ending == "json"));
            if is_known {
                continue;
            }
            let _ = if entry.file_type().is_ok_and(|kind| kind.is_dir()) { fs::remove_dir_all(file) } else { fs::remove_file(file) };
        }
    }

    /// Removes the loops of drawn pictures but the ones in use, by file name, and those of the last minute: the lock screen may
    /// be about to play one.
    pub fn clear_loops(&self, keeping: &HashSet<String>) {
        let recent = SystemTime::now() - Duration::from_secs(60);
        for entry in fs::read_dir(self.loops()).into_iter().flatten().flatten() {
            let is_kept = entry.file_name().to_str().is_none_or(|name| keeping.contains(name) || name.starts_with('.'));
            let is_old = entry.metadata().and_then(|about| about.modified()).is_ok_and(|changed| changed < recent);
            if !is_kept && is_old && is_video_file(&entry.path()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Deletes the loop and the waiting video of these photos (their file names), and says how many had one. The photos stay.
    pub fn forget_videos(&self, photos: impl IntoIterator<Item = impl AsRef<str>>) -> usize {
        let hashes: BTreeSet<String> = photos.into_iter().filter_map(|name| hash_of(Path::new(name.as_ref())).map(str::to_owned)).collect();
        let had = |hash: &String| {
            let is_waiting = self.all_incoming().iter().any(|video| video.hash == *hash);
            self.forget_incoming(hash);
            fs::remove_file(self.photos().join(hash).with_extension(VIDEO)).is_ok() || is_waiting
        };
        hashes.iter().filter(|hash| had(hash)).count()
    }
}

pub(crate) fn is_video_file(file: &Path) -> bool {
    file.extension().and_then(|ending| ending.to_str()).is_some_and(|ending| VIDEO_ENDINGS.contains(&ending))
}

/// What the files right in this folder take: the loops of drawn pictures, or the videos that wait.
pub fn bytes_in(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.filter_map(|entry| entry.metadata().ok()).filter(|found| found.is_file()).map(|found| found.len()).sum()
}
