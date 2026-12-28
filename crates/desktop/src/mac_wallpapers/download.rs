use std::{
    cell::RefCell,
    collections::HashMap,
    fmt, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use async_channel::Sender;

use super::{
    catalog::WallpaperCatalogAsset,
    store::{DefaultWallpaperStore, image_in},
};
use crate::{
    fetch::{Step, fetch},
    later::{Running, offload, spawn},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadError {
    BadResponse(i64),
    ChecksumMismatch,
    NoImage,
    UnpackFailed,
    NoConnection,
    Failed(String),
}

impl fmt::Display for DownloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadResponse(code) => write!(f, "Apple’s server answered {code}."),
            Self::ChecksumMismatch => f.write_str("The file didn’t match macOS’s catalog."),
            Self::NoImage => f.write_str("The download held no image."),
            Self::UnpackFailed => f.write_str("The download couldn’t be unpacked."),
            Self::NoConnection => f.write_str("No connection"),
            Self::Failed(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for DownloadError {}

impl From<io::Error> for DownloadError {
    fn from(error: io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

/// A folder for one download, gone when this is dropped. Inside the library, so the picture only has to be moved.
struct Workshop(PathBuf);

impl Workshop {
    const PREFIX: &'static str = ".loading-";

    fn open(downloads: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self::sweep(downloads);
        let folder = downloads.join(format!("{}{}-{}", Self::PREFIX, std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&folder)?;
        Ok(Self(folder))
    }

    /// What a crash or quitting left behind.
    fn sweep(downloads: &Path) {
        let is_left = |entry: &fs::DirEntry| {
            let name = entry.file_name();
            let Some(rest) = name.to_str().and_then(|name| name.strip_prefix(Self::PREFIX)) else { return false };
            let runs = rest.split('-').next().and_then(|id| id.parse().ok()).is_some_and(is_running);
            // Another process can have got the number since.
            let age = entry.metadata().and_then(|data| data.modified()).ok().and_then(|time| time.elapsed().ok());
            !runs || age.is_some_and(|age| age > Duration::from_secs(86_400))
        };
        for entry in fs::read_dir(downloads).into_iter().flatten().flatten().filter(is_left) {
            fs::remove_dir_all(entry.path()).ok();
        }
    }

    fn zip(&self) -> PathBuf {
        self.0.join("wallpaper.zip")
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn is_running(process: libc::pid_t) -> bool {
    // SAFETY: signal 0 only asks.
    process > 0 && (unsafe { libc::kill(process, 0) } == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

fn sha1(file: &Path) -> io::Result<[u8; 20]> {
    let (mut file, mut sum, mut part) = (fs::File::open(file)?, sha1_smol::Sha1::new(), vec![0; 1 << 20]);
    loop {
        match file.read(&mut part)? {
            0 => return Ok(sum.digest().bytes()),
            count => sum.update(&part[..count]),
        }
    }
}

/// Downloads a built-in wallpaper macOS hasn't fetched yet, from the Apple address in macOS's own catalog, checks it against
/// the catalog's SHA-1 and keeps it in `<library>/macOS/`. Only when you ask for one.
struct DefaultWallpaperDownloader;

impl DefaultWallpaperDownloader {
    /// Checks the zip against the catalog, unpacks it with `ditto` and moves its image into `destination`.
    fn install(zip: &Path, unpacked: &Path, asset: &WallpaperCatalogAsset, destination: &Path) -> Result<PathBuf, DownloadError> {
        if sha1(zip)? != asset.sha1[..] {
            return Err(DownloadError::ChecksumMismatch);
        }
        let done = Command::new("/usr/bin/ditto").args(["-x", "-k"]).args([zip, unpacked]).output()?;
        if !done.status.success() {
            return Err(DownloadError::UnpackFailed);
        }
        let image = image_in(&unpacked.join("AssetData")).ok_or(DownloadError::NoImage)?;
        let ending = image.extension().map(|ending| ending.to_string_lossy().into_owned()).unwrap_or_default();
        fs::create_dir_all(destination)?;
        let target = destination.join(format!("{}.{ending}", asset.id));
        move_file(&image, &target)?;
        Ok(target)
    }
}

/// Replaces what is there. Between two disks it copies.
pub(crate) fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to).or_else(|_| fs::copy(from, to).and_then(|_| fs::remove_file(from)))
}

#[derive(Clone, Debug, PartialEq)]
pub enum DownloadState {
    /// 0 to 1
    Loading(f64),
    /// What to tell you.
    Failed(String),
}

/// The address, the file it goes to, and how many bytes it may have at most.
type Fetch = fn(&str, PathBuf, u64, Sender<Step>);

struct Inner {
    states: RefCell<HashMap<String, DownloadState>>,
    running: RefCell<HashMap<String, Running>>,
    changed: Box<dyn Fn()>,
    fetch: Fetch,
}

/// Downloads of macOS wallpapers. One for the app, so a download goes on when you leave the page.
#[derive(Clone)]
pub struct MacDownloads(Rc<Inner>);

impl MacDownloads {
    /// What a download may take when the catalog doesn't say how large it is.
    const MOST: u64 = 1 << 30;

    /// `changed` is called on the main thread after every change of a state, never from inside `start`.
    pub fn new(changed: impl Fn() + 'static) -> Self {
        Self::with(fetch, changed)
    }

    fn with(fetch: Fetch, changed: impl Fn() + 'static) -> Self {
        Self(Rc::new(Inner { states: RefCell::default(), running: RefCell::default(), changed: Box::new(changed), fetch }))
    }

    /// Removes what a Freshcoat that is gone was still loading into this library. Reads files.
    pub fn sweep(storage: &Path) {
        Workshop::sweep(&storage.join(DefaultWallpaperStore::DOWNLOAD_FOLDER));
    }

    /// None: it wasn't asked for, or it is through.
    pub fn state(&self, id: &str) -> Option<DownloadState> {
        self.0.states.borrow().get(id).cloned()
    }

    /// Forgets that one failed.
    pub fn dismiss(&self, id: &str) {
        if matches!(self.state(id), Some(DownloadState::Failed(_))) {
            self.0.states.borrow_mut().remove(id);
        }
    }

    /// Asking again while it loads does nothing. `done` gets the image file, before the state goes.
    pub fn start(&self, asset: &WallpaperCatalogAsset, storage: &Path, done: impl FnOnce(PathBuf) + 'static) {
        if matches!(self.state(&asset.id), Some(DownloadState::Loading(_))) {
            return;
        }
        self.0.states.borrow_mut().insert(asset.id.clone(), DownloadState::Loading(0.0));
        let (inner, asset, storage) = (Rc::downgrade(&self.0), asset.clone(), storage.to_owned());
        let (id, fetch) = (asset.id.clone(), self.0.fetch);
        let running = spawn(Box::pin(async move {
            let id = asset.id.clone();
            let say = |state: Option<DownloadState>| {
                let Some(inner) = inner.upgrade() else { return };
                match state {
                    Some(state) => inner.states.borrow_mut().insert(id.clone(), state),
                    None => inner.states.borrow_mut().remove(&id),
                };
                (inner.changed)();
            };
            match Self::load(asset, storage, fetch, |part| say(Some(DownloadState::Loading(part)))).await {
                Ok(file) => {
                    done(file);
                    say(None);
                }
                Err(error) => say(Some(DownloadState::Failed(error.to_string()))),
            }
        }));
        self.0.running.borrow_mut().insert(id, running);
    }

    async fn load(asset: WallpaperCatalogAsset, storage: PathBuf, fetch: Fetch, loaded: impl Fn(f64)) -> Result<PathBuf, DownloadError> {
        let destination = storage.join(DefaultWallpaperStore::DOWNLOAD_FOLDER);
        let workshop = Workshop::open(&destination)?;
        let (tell, steps) = async_channel::unbounded();
        // The checksum is what decides. This only keeps a wrong answer from filling the disk.
        let most = if asset.download_size == 0 { Self::MOST } else { asset.download_size.saturating_mul(2) };
        fetch(&asset.url, workshop.zip(), most, tell);
        loop {
            match steps.recv().await {
                Ok(Step::Loaded(part)) => loaded(part),
                Ok(Step::Done(result)) => break result?,
                Err(_) => return Err(DownloadError::NoConnection),
            }
        }
        let work = move || DefaultWallpaperDownloader::install(&workshop.zip(), &workshop.0.join("unpacked"), &asset, &destination);
        offload(work).await.unwrap_or(Err(DownloadError::UnpackFailed))
    }
}

#[cfg(test)]
#[path = "../tests/download.rs"]
mod tests;
