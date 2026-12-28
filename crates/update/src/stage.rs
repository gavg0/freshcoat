use std::{
    ffi::CString,
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Component, Path, PathBuf},
};

use objc2_foundation::{NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask, NSURL};

/// In the way of every folder a stage has, so nothing else is ever thrown away for one.
const NAME: &str = "freshcoat-update";

/// Lies in each of them. What is thrown away is named in a file that anybody can write.
const MARK: &str = "made by Freshcoat";

/// A folder for a new version until it changes places with the old one, on the same disk as that. macOS chooses it, out of
/// everybody's sight, and empties it itself should Freshcoat never get to it.
pub(crate) struct Stage {
    folder: PathBuf,
    stays: bool,
}

impl Stage {
    pub fn beside(app: &Path) -> io::Result<Self> {
        let failed = |text: String| io::Error::other(text);
        let url = NSURL::from_file_path(app).ok_or_else(|| failed("no path".into()))?;
        let folder = NSFileManager::defaultManager()
            .URLForDirectory_inDomain_appropriateForURL_create_error(
                NSSearchPathDirectory::ItemReplacementDirectory,
                NSSearchPathDomainMask::UserDomainMask,
                Some(&url),
                true,
            )
            .map_err(|error| failed(error.localizedDescription().to_string()))?;
        let folder = folder.to_file_path().ok_or_else(|| failed("no path".into()))?.join(NAME);
        fs::create_dir_all(folder.join("new"))?;
        fs::write(folder.join(MARK), "")?;
        let stage = Self { folder, stays: false };
        if fs::metadata(&stage.folder)?.dev() != fs::metadata(app)?.dev() {
            return Err(io::Error::from_raw_os_error(libc::EXDEV));
        }
        Ok(stage)
    }

    #[cfg(test)]
    pub fn at(folder: &Path) -> Self {
        let folder = folder.join(NAME);
        fs::create_dir_all(folder.join("new")).unwrap();
        fs::write(folder.join(MARK), "").unwrap();
        Self { folder, stays: false }
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// Where the new version is unpacked.
    pub fn unpacked(&self) -> PathBuf {
        self.folder.join("new")
    }

    /// Bytes that are free here.
    pub fn room(&self) -> Option<u64> {
        let path = CString::new(self.folder.as_os_str().as_bytes()).ok()?;
        // SAFETY: a path that ends, and room for the answer.
        unsafe {
            let mut about: libc::statvfs = std::mem::zeroed();
            (libc::statvfs(path.as_ptr(), &mut about) == 0).then(|| u64::from(about.f_bavail) * about.f_frsize)
        }
    }

    /// The old version lies here from now on, until the new one is up.
    pub fn stay(mut self) {
        self.stays = true;
    }

    /// Throws away the stage an app lies in. Nothing happens when that isn't one.
    pub fn clear(app: &Path) {
        let folder = app.parent().filter(|new| new.ends_with(Path::new(NAME).join("new"))).and_then(Path::parent);
        let is_ours = |folder: &&Path| {
            let is_plain = folder.components().all(|part| !matches!(part, Component::ParentDir));
            folder.is_absolute() && is_plain && !folder.is_symlink() && folder.join(MARK).is_file()
        };
        if let Some(folder) = folder.filter(is_ours) {
            fs::remove_dir_all(folder).ok();
            // The one macOS made around it, when it is empty.
            folder.parent().map(fs::remove_dir);
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.stays {
            Self::clear(&self.unpacked().join("any"));
        }
    }
}
