//! The photos and videos in a bundle, or on their way into one.

use super::BundleError;
use crate::{
    folder::{VIDEO, WallpaperFolder},
    incoming::is_hash,
    movie, new_id,
    photos::{hash, photos_turn},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const MAX_PHOTO: u64 = 512 << 20;
/// A drawn one has a few hundred kilobytes.
const MAX_STILL: u64 = 8 << 20;
/// A loop runs for a minute at most. This is four times what one of those takes.
const MAX_VIDEO: u64 = 1 << 30;

/// The bytes of a photo or of a loop: a file of its own, or a part of a bundle.
#[derive(Clone, Debug)]
pub(super) struct Part {
    /// The photo's file name. A loop has the one of its photo.
    pub photo: String,
    /// Of these bytes, not known yet for a loop that isn't in a bundle.
    pub sha: Option<String>,
    pub size: u64,
    pub is_video: bool,
    file: PathBuf,
    offset: u64,
}

impl Part {
    pub fn photo(name: String, size: u64, file: &Path, offset: u64) -> Self {
        let sha = name.split('.').next().map(str::to_owned);
        Self { photo: name, sha, size, is_video: false, file: file.to_owned(), offset }
    }

    pub fn video(photo: String, sha: Option<String>, size: u64, file: &Path, offset: u64) -> Self {
        Self { photo, sha, size, is_video: true, file: file.to_owned(), offset }
    }

    /// How a picture looked, which is a photo like any other in a bundle.
    pub fn still(file: &Path) -> Option<Self> {
        let size = file.metadata().ok()?.len();
        let part = Self { photo: String::new(), sha: None, size, is_video: false, file: file.to_owned(), offset: 0 };
        let sha = part.can_be_still().then(|| part.read(&mut std::io::sink()).ok())??;
        Some(Self { photo: format!("{sha}.heic"), sha: Some(sha), ..part })
    }

    pub fn can_be_still(&self) -> bool {
        self.size <= MAX_STILL && !self.photo.ends_with(".png")
    }

    /// The loop beside a photo in the library, if there is one that is whole.
    pub fn loop_of(photo: &Self, folder: &WallpaperFolder) -> Option<Self> {
        let file = photo.place(folder).with_extension(VIDEO);
        movie::loop_seconds(&file)?;
        let size = file.metadata().ok()?.len();
        Some(Self::video(photo.photo.clone(), None, size, &file, 0)).filter(Self::fits)
    }

    pub fn fits(&self) -> bool {
        self.size <= if self.is_video { MAX_VIDEO } else { MAX_PHOTO }
    }

    /// Where the next one begins. None when no honest file has one like this.
    pub fn end(&self) -> Option<u64> {
        self.offset.checked_add(self.size).filter(|_| self.size > 0 && self.fits())
    }

    /// The part the photo and its loop have in common.
    pub fn hash(&self) -> &str {
        self.photo.split('.').next().unwrap_or_default()
    }

    pub fn place(&self, folder: &WallpaperFolder) -> PathBuf {
        let photo = folder.photos().join(&self.photo);
        if self.is_video { photo.with_extension(VIDEO) } else { photo }
    }

    fn read(&self, out: &mut impl Write) -> Result<String, BundleError> {
        let mut input = File::open(&self.file)?;
        input.seek(SeekFrom::Start(self.offset))?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 256 << 10];
        let mut left = self.size;
        while left > 0 {
            let wanted = buffer.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            let chunk = &mut buffer[..wanted];
            input.read_exact(chunk)?;
            let is_right = if self.is_video { movie::starts_like_a_video(chunk) } else { starts_like_a_photo(chunk) };
            if left == self.size && !is_right {
                return Err(BundleError::Damaged);
            }
            hash.update(&*chunk);
            out.write_all(chunk)?;
            left -= wanted as u64;
        }
        Ok(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// Copies the bytes, checks that they are the right ones and answers with their hash.
    pub fn copy(&self, out: &mut impl Write) -> Result<String, BundleError> {
        let found = self.read(out)?;
        if self.sha.as_ref().is_none_or(|sha| *sha == found) { Ok(found) } else { Err(BundleError::Damaged) }
    }
}

/// `<sha256>.<extension>` of a kind the library keeps.
pub(super) fn is_photo_name(name: &str) -> bool {
    let Some((hash, extension)) = name.split_once('.') else { return false };
    is_hash(hash) && matches!(extension, "jpeg" | "jpg" | "heic" | "png")
}

fn starts_like_a_photo(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.get(4..8) == Some(b"ftyp")
}

/// Photos and loops beside their place. They go again unless all of them were good.
#[derive(Default)]
pub(super) struct Staged {
    beside: Vec<(PathBuf, Part)>,
    moved: Vec<Part>,
    /// By their names in the bundle. Whoever keeps one takes a copy.
    stills: Vec<(PathBuf, String)>,
}

impl Staged {
    /// What is there already stays.
    pub fn add(&mut self, part: &Part, folder: &WallpaperFolder) -> Result<(), BundleError> {
        // Not while another import could still take it back.
        let turn = photos_turn();
        if part.place(folder).exists() {
            return Ok(());
        }
        drop(turn);
        fs::create_dir_all(folder.photos())?;
        let beside = folder.photos().join(format!(".{}.tmp", new_id()));
        self.beside.push((beside.clone(), part.clone()));
        let mut out = BufWriter::new(File::create(&beside)?);
        part.copy(&mut out)?;
        out.flush()?;
        if part.is_video && movie::loop_seconds(&beside).is_none() {
            return Err(BundleError::Damaged);
        }
        Ok(())
    }

    pub fn add_still(&mut self, part: &Part, folder: &WallpaperFolder) -> Result<(), BundleError> {
        fs::create_dir_all(folder.photos())?;
        let beside = folder.photos().join(format!(".{}.tmp", new_id()));
        self.stills.push((beside.clone(), part.photo.clone()));
        let mut out = BufWriter::new(File::create(&beside)?);
        part.copy(&mut out)?;
        Ok(out.flush()?)
    }

    pub fn still(&self, name: &str) -> Option<&Path> {
        self.stills.iter().find(|(_, still)| still == name).map(|(beside, _)| beside.as_path())
    }

    /// Moves them to their places. From here until `take_back` or the last document is written the caller has the `photos_turn`.
    pub fn keep(&mut self, folder: &WallpaperFolder) -> Result<(), BundleError> {
        while let Some((beside, part)) = self.beside.last() {
            let place = part.place(folder);
            // Somebody else can have brought it meanwhile.
            if place.exists() {
                fs::remove_file(beside)?;
            } else {
                fs::rename(beside, place)?;
                self.moved.push(part.clone());
            }
            self.beside.pop();
        }
        Ok(())
    }

    /// The photos whose video came.
    pub fn videos(&self) -> Vec<String> {
        self.moved.iter().filter(|part| part.is_video).map(|part| part.photo.clone()).collect()
    }

    /// Deletes what was moved and no picture shows.
    pub fn take_back(&mut self, folder: &WallpaperFolder) {
        let names: BTreeSet<String> = self.moved.iter().map(|part| part.photo.clone()).collect();
        let used = folder.used_photos(&names, &[], crate::now());
        self.moved.retain(|part| used.iter().any(|name| hash(name) == part.hash()) || fs::remove_file(part.place(folder)).is_err());
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        for beside in self.beside.iter().map(|(beside, _)| beside).chain(self.stills.iter().map(|(beside, _)| beside)) {
            let _ = fs::remove_file(beside);
        }
    }
}
