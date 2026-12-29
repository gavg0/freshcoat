//! Freshcoat as on a new Mac. Everything it keeps goes into the Trash, from where it can come back. Only a process that outlives
//! the app can do that.

use std::{io, path::PathBuf};

use freshcoat_desktop::RealMac;
use freshcoat_kit::WallpaperFolder;
use objc2_foundation::{NSFileManager, NSString, NSURL, NSUserDefaults};

use crate::{copies, own::own_app, stand_by::open_app, swap::second};

pub(crate) const START_OVER: &str = "--start-over";

/// Somebody stands by and does it once this process has ended, which it has to do after an `Ok`.
pub fn start_over() -> io::Result<()> {
    let mut stand_by = second(&[START_OVER.as_ref()])?;
    std::mem::forget(stand_by.stdin.take());
    Ok(())
}

/// The library, its copies and what can be made again. Not the versions on the shelf: nothing in them is anybody's.
fn everything() -> Vec<PathBuf> {
    let library = WallpaperFolder::live().root;
    vec![copies::folder(&library), WallpaperFolder::caches(), library]
}

pub(crate) fn go() {
    for folder in everything().into_iter().filter(|folder| folder.exists()) {
        if let Err(error) = trash(&folder) {
            eprintln!("{} stays: {error}", folder.display());
        }
    }
    if RealMac::claim().is_some() {
        NSUserDefaults::standardUserDefaults().removePersistentDomainForName(&NSString::from_str(RealMac::BUNDLE_ID));
    }
    let app = own_app();
    if app.extension().is_some_and(|ending| ending == "app") {
        open_app(&app);
    }
}

pub(crate) fn trash(folder: &std::path::Path) -> io::Result<()> {
    let url = NSURL::from_directory_path(folder).ok_or_else(|| io::Error::other("no path"))?;
    let done = NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None);
    done.map_err(|error| io::Error::other(error.localizedDescription().to_string()))
}
