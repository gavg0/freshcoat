use crate::{
    collection::WallpaperCollection,
    json,
    photo_base::PhotoBaseSource,
    photos::photos_turn,
    picture::Picture,
    state::{DesktopState, DesktopStatus},
};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env, fmt, fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// The library on disk. One small JSON file for each picture and collection.
///
/// ```text
/// pictures/<id>.json      Picture
/// collections/<id>.json   WallpaperCollection
/// photos/<sha256>.<ext>   dropped photos; <sha256>.mov beside one is the loop of the video it came from
/// state.json              DesktopState, the window writes
/// status.json             DesktopStatus, the engine writes
/// draft.json              what the Studio was at, when it isn't in the library
/// recent.json             what was up before, the newest first
/// macOS/                  macOS wallpapers downloaded from Apple
/// desktop/                pictures drawn for the displays, how bright they are and which accent fits (tones.json)
/// live/incoming/          videos whose loop isn't made yet, each with a note
/// live/loops/             loops of drawn pictures for the lock screen
/// Shapes/<name>.metal     shapes and effects from files, for people and agents to add to
/// Shapes/.kept/           the version of each that worked last, and last/, how the pictures looked that use them
/// Shapes/.waiting/        those that came with somebody else's pictures and nobody has said yes to
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WallpaperFolder {
    pub root: PathBuf,
}

/// `FRESHCOAT_SUPPORT_DIR` keeps everything a test build writes in one place.
fn moved() -> Option<PathBuf> {
    env::var_os("FRESHCOAT_SUPPORT_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from)
}

impl WallpaperFolder {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `~/Library/Application Support/Freshcoat`, or `FRESHCOAT_SUPPORT_DIR`.
    pub fn live() -> Self {
        Self::new(moved().unwrap_or_else(|| home().join("Library/Application Support/Freshcoat")))
    }

    /// Where things go that can be made again: `~/Library/Caches/dev.gavg.freshcoat`, or `Caches` in `FRESHCOAT_SUPPORT_DIR`.
    pub fn caches() -> PathBuf {
        moved().map_or_else(|| home().join("Library/Caches/dev.gavg.freshcoat"), |dir| dir.join("Caches"))
    }

    pub fn pictures(&self) -> PathBuf {
        self.root.join("pictures")
    }

    pub fn collections(&self) -> PathBuf {
        self.root.join("collections")
    }

    pub fn photos(&self) -> PathBuf {
        self.root.join("photos")
    }

    pub fn desktop(&self) -> PathBuf {
        self.root.join("desktop")
    }

    /// Where Freshcoat puts the macOS wallpapers it downloads.
    pub fn mac_os(&self) -> PathBuf {
        self.root.join("macOS")
    }

    pub fn shapes(&self) -> PathBuf {
        self.root.join("Shapes")
    }

    pub fn kept_shapes(&self) -> PathBuf {
        self.shapes().join(".kept")
    }

    pub fn waiting_shapes(&self) -> PathBuf {
        self.shapes().join(".waiting")
    }

    /// How a picture with a shape from a file looked when it was drawn last. `name` is from freshcoat-render's `last_name`.
    pub fn last_drawn(&self, name: &str) -> PathBuf {
        self.kept_shapes().join("last").join(format!("{name}.heic"))
    }

    pub fn tones(&self) -> PathBuf {
        self.desktop().join("tones.json")
    }

    pub fn state(&self) -> PathBuf {
        self.root.join("state.json")
    }

    pub fn status(&self) -> PathBuf {
        self.root.join("status.json")
    }

    pub fn draft(&self) -> PathBuf {
        self.root.join("draft.json")
    }

    pub fn recent(&self) -> PathBuf {
        self.root.join("recent.json")
    }

    pub fn picture_file(&self, id: &str) -> PathBuf {
        self.pictures().join(format!("{id}.json"))
    }

    pub fn collection_file(&self, id: &str) -> PathBuf {
        self.collections().join(format!("{id}.json"))
    }

    /// `None` when it isn't there or can't be understood.
    pub fn read<T: DeserializeOwned>(&self, file: &Path) -> Option<T> {
        json::from_slice(&fs::read(file).ok()?).ok()
    }

    pub fn write<T: Serialize + ?Sized>(&self, value: &T, file: &Path) -> io::Result<()> {
        write_atomic(file, &json::to_vec(value)?)
    }

    /// Everything readable in a folder, by file name.
    pub fn read_all<T: DeserializeOwned>(&self, folder: &Path) -> Vec<T> {
        documents(folder).iter().filter_map(|file| self.read(file)).collect()
    }

    /// Every picture, deleted ones included.
    pub fn all_pictures(&self) -> Vec<Picture> {
        self.read_all(&self.pictures())
    }

    pub fn all_collections(&self) -> Vec<WallpaperCollection> {
        self.read_all(&self.collections())
    }

    pub fn read_state(&self) -> DesktopState {
        self.read(&self.state()).unwrap_or_default()
    }

    /// There is a state, and it says nothing we understand. Not the same as nothing set.
    pub fn state_is_unreadable(&self) -> bool {
        self.state().exists() && self.read::<DesktopState>(&self.state()).is_none()
    }

    /// Puts an unreadable state beside its place, so writing a new one loses nothing.
    pub fn set_state_aside(&self) -> io::Result<()> {
        fs::rename(self.state(), self.root.join("state-unreadable.json"))
    }

    pub fn read_status(&self) -> Option<DesktopStatus> {
        self.read(&self.status())
    }

    pub fn save_picture(&self, picture: &Picture) -> io::Result<()> {
        self.write(picture, &self.picture_file(checked(&picture.id)?))
    }

    pub fn save_collection(&self, collection: &WallpaperCollection) -> io::Result<()> {
        self.write(collection, &self.collection_file(checked(&collection.id)?))
    }

    pub fn save_state(&self, state: &DesktopState) -> io::Result<()> {
        self.write(state, &self.state())
    }

    pub fn save_status(&self, status: &DesktopStatus) -> io::Result<()> {
        self.write(status, &self.status())
    }

    /// Keeps a photo's bytes under their hash, so the same photo is kept once. `extension` is without the dot.
    /// Whoever calls it has decoded the photo: bytes that aren't one don't belong here.
    pub fn store_photo(&self, bytes: &[u8], extension: &str) -> io::Result<PhotoBaseSource> {
        let name = format!("{}.{extension}", sha256(bytes));
        let target = self.photos().join(&name);
        let _turn = photos_turn();
        self.want_photos(&BTreeSet::from([name.as_str()]));
        if !target.exists() {
            write_atomic(&target, bytes)?;
        }
        Ok(PhotoBaseSource::File(name))
    }

    /// Where a dropped photo is, when it is there.
    pub fn photo_file(&self, name: &str) -> Option<PathBuf> {
        Some(self.photos().join(checked(name).ok()?)).filter(|file| file.is_file())
    }

    /// Where the loop of a photo that came from a video belongs: beside it, under the same hash.
    pub fn video_place(&self, photo: &PhotoBaseSource) -> Option<PathBuf> {
        let PhotoBaseSource::File(name) = photo else { return None };
        Some(self.photos().join(checked(name).ok()?).with_extension(VIDEO))
    }

    /// The loop of a photo that came from a video, when it is there.
    pub fn video_of(&self, photo: &PhotoBaseSource) -> Option<PathBuf> {
        self.video_place(photo).filter(|file| file.is_file())
    }
}

/// The extension of the loops beside their photos. No photo has it.
pub(crate) const VIDEO: &str = "mov";

fn home() -> PathBuf {
    env::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Ids and photo names come from documents, and a document can come from anywhere: they name a file here and nothing else.
pub(crate) fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 200 && !name.starts_with('.') && !name.contains(['/', '\\', ':']) && !name.contains(char::is_control)
}

fn checked(name: &str) -> io::Result<&str> {
    if is_plain_name(name) { Ok(name) } else { Err(io::Error::new(io::ErrorKind::InvalidInput, format!("Not a file name: {name:?}"))) }
}

pub(crate) fn documents(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut files: Vec<_> =
        entries.flatten().map(|entry| entry.path()).filter(|file| file.extension().is_some_and(|e| e == "json")).collect();
    files.sort();
    files
}

/// The whole file or none of it: written beside its place, then moved there. Makes the folder when it is missing.
pub fn write_atomic(file: &Path, bytes: &[u8]) -> io::Result<()> {
    placed(file, |beside| fs::write(beside, bytes))
}

fn placed(file: &Path, make: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let folder = file.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder"))?;
    fs::create_dir_all(folder)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let beside = folder.join(format!(".{name}.{}-{}.tmp", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    make(&beside).and_then(|()| fs::rename(&beside, file)).inspect_err(|_| {
        let _ = fs::remove_file(&beside);
    })
}

/// The same with a copy of another file, which takes no room of its own where the disk can do that.
pub(crate) fn copied(from: &Path, to: &Path) -> io::Result<()> {
    placed(to, |beside| fs::copy(from, beside).map(drop))
}

/// Lower-case hex, as photos are named.
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    NotAPhoto(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::NotAPhoto(name) = self;
        write!(f, "{name} isn't a photo Freshcoat can read.")
    }
}

impl std::error::Error for ImportError {}
