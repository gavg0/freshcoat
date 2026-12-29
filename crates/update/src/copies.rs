//! Copies of the whole library, made before a local build gets to it. On the disk of a Mac they share their room with the
//! library until something in it changes.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::stand_by::{open_app, quit};

const MOST: usize = 5;

/// Beside the library, so throwing the library away leaves them.
pub(crate) fn folder(library: &Path) -> PathBuf {
    beside(library, "Copies")
}

/// `Freshcoat Copies` beside `Freshcoat`.
pub(crate) fn beside(library: &Path, what: &str) -> PathBuf {
    let name = library.file_name().unwrap_or_default().to_string_lossy();
    library.with_file_name(format!("{name} {what}"))
}

/// Makes one more, and lets go of the oldest ones.
pub(crate) fn keep(library: &Path, why: &str) -> io::Result<PathBuf> {
    let (folder, why) = (folder(library), why.replace(['/', ':'], "-"));
    fs::create_dir_all(&folder)?;
    // Under a name that isn't listed until all of it is there.
    let draft = folder.join(".draft");
    if draft.exists() {
        fs::remove_dir_all(&draft)?;
    }
    copy(library, &draft)?;
    let now = jiff::tz::TimeZone::system().to_datetime(jiff::Timestamp::now());
    let to = folder.join(format!("{} {why}", now.strftime("%Y-%m-%d %H.%M.%S")));
    fs::rename(draft, &to)?;
    for name in all(library).into_iter().skip(MOST) {
        fs::remove_dir_all(folder.join(name)).ok();
    }
    Ok(to)
}

/// Their names, the newest first.
pub fn all(library: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder(library)).into_iter().flatten().flatten();
    let mut names: Vec<_> =
        entries.filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| !name.starts_with('.')).collect();
    names.sort_unstable_by(|a, b| b.cmp(a));
    names
}

/// Ends the app, puts a copy in the library's place and opens the app again. The library that goes becomes a copy itself.
pub fn restore(library: &Path, name: &str, app: &Path) -> io::Result<()> {
    if !all(library).iter().any(|own| own == name) {
        return Err(io::Error::other(format!("there is no copy \"{name}\"")));
    }
    quit(app);
    let from = folder(library).join(name);
    let draft = beside(library, "Draft");
    if draft.exists() {
        fs::remove_dir_all(&draft)?;
    }
    copy(&from, &draft)?;
    if library.exists() {
        keep(library, "before going back")?;
        crate::swap::exchange(library, &draft)?;
        fs::remove_dir_all(&draft)?;
    } else {
        fs::rename(&draft, library)?;
    }
    open_app(app);
    Ok(())
}

/// Folders, files and links. A socket or a lock means nothing in a copy.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (kind, to) = (entry.file_type()?, to.join(entry.file_name()));
        if entry.file_name() == "running" {
            continue;
        }
        let done = if kind.is_dir() {
            copy(&entry.path(), &to)
        } else if kind.is_symlink() {
            fs::read_link(entry.path()).and_then(|target| std::os::unix::fs::symlink(target, to))
        } else if kind.is_file() {
            // Clones it where the disk can.
            fs::copy(entry.path(), to).map(drop)
        } else {
            Ok(())
        };
        match done {
            // Freshcoat still runs: a draft of it may be gone by now.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            done => done?,
        }
    }
    Ok(())
}
