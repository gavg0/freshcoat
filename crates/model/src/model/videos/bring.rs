//! A photo or a video from Finder on its way into the library. Everything here blocks.

use std::{
    ffi::CString,
    fmt::Display,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use freshcoat_kit::{ImportError, Incoming, PhotoBase, PhotoBaseSource, VIDEO_ENDINGS, WallpaperFolder, folder::sha256, movie, new_id};
use freshcoat_motion::FilmError;
use freshcoat_render::{Cancel, PhotoFile};

use super::{FilmMaker, Job, Source, hash_of};
use crate::PhotoInHand;

/// What has to stay free on the disk when a video is copied from another one.
const ROOM: u64 = 1_000_000_000;

/// A file that didn't come in, and why.
pub(in crate::model) struct Refused {
    pub name: String,
    pub problem: String,
    /// It is neither a photo nor a video. Everything else has more to say.
    pub is_strange: bool,
}

/// `one_by_one` keeps two drops of the same video from making its photo at the same time.
pub(in crate::model) fn bring(
    file: &Path,
    folder: &WallpaperFolder,
    maker: &dyn FilmMaker,
    one_by_one: &Mutex<()>,
) -> Result<(PhotoInHand, Option<Job>), Refused> {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let title = file.file_stem().unwrap_or_default().to_string_lossy().replace(['_', '-'], " ");
    let strange = ImportError::NotAPhoto(name.clone()).to_string();
    let in_hand = |source| PhotoInHand::new(PhotoBase::new(source), title.clone());
    // What macOS reads as a photo is one, whatever it is called.
    if PhotoFile::info(file).is_none() && is_video(file) {
        let _turn = one_by_one.lock().unwrap_or_else(PoisonError::into_inner);
        let (source, job) = bring_video(file, &name, &title, folder, maker)?;
        return Ok((in_hand(source), job));
    }
    PhotoFile::import(file, folder).map(|source| (in_hand(source), None)).map_err(|error| {
        let problem = error.to_string();
        let is_strange = problem == strange;
        let problem = if is_strange { format!("{name} isn't a photo or video Freshcoat can read.") } else { problem };
        Refused { name: name.clone(), problem, is_strange }
    })
}

fn bring_video(
    file: &Path,
    name: &str,
    title: &str,
    folder: &WallpaperFolder,
    maker: &dyn FilmMaker,
) -> Result<(PhotoBaseSource, Option<Job>), Refused> {
    let refused = |problem: String| Refused { name: name.to_owned(), problem, is_strange: false };
    let uncopied = |error: &dyn Display| refused(format!("{name} couldn't be copied: {error}"));
    // The clone comes first: from here on the original may go.
    let draft = clone(file, folder).map_err(|error| uncopied(&error))?;
    let video = draft.as_ref().map_or(file, |draft| &draft.0);
    let frame = maker.first_frame(video).map_err(|error| match error {
        FilmError::Unreadable => Refused { is_strange: true, ..refused(format!("{name} isn't a video macOS can play.")) },
        FilmError::TooShort => refused(format!("{name} is shorter than half a second, so there is nothing to loop.")),
        other => refused(format!("{name} couldn't be read: {other}")),
    })?;
    let mut bytes = frame.encoded(0.92).map_err(|error| uncopied(&error))?;
    bytes.extend(mark(video).map_err(|error| uncopied(&error))?);
    let source = folder.store_photo(&bytes, "heic").map_err(|error| uncopied(&error))?;
    let hash = hash_of(&source).unwrap_or_default().to_owned();
    if folder.video_of(&source).is_some() {
        return Ok((source, None));
    }
    let job = |name: &str, tries, from| Job { hash: hash.clone(), name: name.to_owned(), tries, reached: 0.0, source: from };
    // Mostly it is in the queue as well. A drop nobody waited for has left it here without.
    if let Some(Incoming { file, note, .. }) = folder.all_incoming().into_iter().find(|video| video.hash == hash) {
        return Ok((source, Some(job(&note.name, note.tries, Source::Waiting(file)))));
    }
    let job = match draft {
        Some(draft) => {
            let waiting = draft.keep(folder, &hash, title).map_err(|error| uncopied(&error))?;
            job(title, 0, Source::Waiting(waiting.file))
        }
        None => job(title, 0, Source::Elsewhere(file.to_owned())),
    };
    Ok((source, Some(job)))
}

fn is_video(file: &Path) -> bool {
    file.is_file() && start(file).is_ok_and(|start| ending(file).is_some() || movie::starts_like_a_video(&start))
}

fn start(file: &Path) -> io::Result<Vec<u8>> {
    let mut start = Vec::new();
    File::open(file)?.take(12).read_to_end(&mut start)?;
    Ok(start)
}

fn ending(file: &Path) -> Option<String> {
    let ending = file.extension()?.to_str()?.to_ascii_lowercase();
    VIDEO_ENDINGS.contains(&ending.as_str()).then_some(ending)
}

/// A video among the waiting ones, without its name there yet. macOS goes by the ending, so it gets the right one.
fn draft_for(video: &Path, folder: &WallpaperFolder) -> io::Result<Draft> {
    fs::create_dir_all(folder.incoming())?;
    let start = start(video)?;
    let guess = || if start.ends_with(b"ftypqt  ") { "mov" } else { "mp4" }.to_owned();
    Ok(Draft(folder.incoming().join(format!(".{}.{}", new_id(), ending(video).unwrap_or_else(guess)))))
}

/// Gone when it is dropped, unless it was moved to its place.
#[derive(Debug)]
pub(super) struct Draft(PathBuf);

impl Draft {
    /// From now on it waits for its loop.
    pub fn keep(self, folder: &WallpaperFolder, hash: &str, name: &str) -> io::Result<Incoming> {
        folder.await_loop(hash, &self.0, name)
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// On one disk a copy takes no time and no room. None when the video is on another one: its copy is made later.
fn clone(video: &Path, folder: &WallpaperFolder) -> io::Result<Option<Draft>> {
    let draft = draft_for(video, folder)?;
    if fs::metadata(video)?.dev() != fs::metadata(folder.incoming())?.dev() {
        return Ok(None);
    }
    let copied = fs::copy(video, &draft.0);
    unlock(&draft.0)?;
    copied?;
    Ok(Some(draft))
}

/// The clone of a file that is locked in Finder is locked, too, and nobody could move or delete it.
fn unlock(file: &Path) -> io::Result<()> {
    let path = c_path(file)?;
    // SAFETY: a path that ends.
    let is_open = unsafe { libc::chflags(path.as_ptr(), 0) } == 0 || !file.exists();
    if is_open { Ok(()) } else { Err(io::Error::last_os_error()) }
}

fn c_path(file: &Path) -> io::Result<CString> {
    CString::new(file.as_os_str().as_bytes()).map_err(|_| io::ErrorKind::InvalidFilename.into())
}

/// A photo and its video have one name, and two videos can begin with the same picture, black for example. So the photo says
/// which video it is from, in a box every reader of HEIC skips. The same video gives the same photo again.
fn mark(video: &Path) -> io::Result<Vec<u8>> {
    const PARTS: u64 = 16;
    const PART: u64 = 64 << 10;
    let mut file = File::open(video)?;
    let length = file.metadata()?.len();
    let mut bytes = length.to_le_bytes().to_vec();
    for part in 0..PARTS {
        file.seek(SeekFrom::Start(length.saturating_sub(PART) / (PARTS - 1) * part))?;
        (&file).take(PART).read_to_end(&mut bytes)?;
    }
    let mark = sha256(&bytes);
    Ok([&(mark.len() as u32 + 8).to_be_bytes()[..], b"free", mark.as_bytes()].concat())
}

/// Copies a video from another disk.
pub(super) fn fetch(video: &Path, folder: &WallpaperFolder, cancel: &Cancel, progress: &dyn Fn(f32)) -> io::Result<Draft> {
    let draft = draft_for(video, folder)?;
    let mut input = File::open(video)?;
    let length = input.metadata()?.len();
    if free(&folder.incoming()).is_some_and(|free| free < length.saturating_add(ROOM)) {
        return Err(io::ErrorKind::StorageFull.into());
    }
    let mut output = File::create(&draft.0)?;
    let (mut buffer, mut done) = (vec![0; 4 << 20], 0_u64);
    loop {
        if cancel.is_cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        output.write_all(&buffer[..count])?;
        done += count as u64;
        progress((done as f64 / length.max(1) as f64).min(1.0) as f32);
    }
    Ok(draft)
}

/// Bytes nobody uses on this folder's disk.
fn free(folder: &Path) -> Option<u64> {
    let path = c_path(folder).ok()?;
    // SAFETY: a path that ends, and room for the answer.
    unsafe {
        let mut about: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut about) == 0).then(|| u64::from(about.f_bavail) * about.f_frsize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A video on another disk, which these tests don't have: what is copied, and that nothing of it stays when it is stopped.
    #[test]
    fn a_copy_arrives_whole_or_not_at_all() {
        let root = std::env::temp_dir().join(format!("freshcoat-fetch-{}", new_id()));
        let folder = WallpaperFolder::new(&root);
        fs::create_dir_all(&root).unwrap();
        let (video, hash) = (root.join("Rain.MP4"), "a".repeat(64));
        fs::write(&video, vec![7; 9 << 20]).unwrap();
        let shares = std::cell::RefCell::new(Vec::new());
        let copy = |cancel: &Cancel| fetch(&video, &folder, cancel, &|share| shares.borrow_mut().push(share));
        drop(copy(&Cancel::new()).unwrap());
        assert_eq!(fs::read_dir(folder.incoming()).unwrap().count(), 0, "nobody wanted it");
        let there = copy(&Cancel::new()).unwrap().keep(&folder, &hash, "Rain").unwrap().file;
        assert_eq!((there.metadata().unwrap().len(), there.extension().unwrap().to_str()), (9 << 20, Some("mp4")));
        assert_eq!((folder.all_incoming()[0].note.name.as_str(), shares.borrow().last()), ("Rain", Some(&1.0)));
        folder.forget_incoming(&hash);
        let stopped = Cancel::new();
        stopped.cancel();
        assert!(copy(&stopped).is_err());
        fs::remove_file(&video).unwrap();
        assert_eq!(copy(&Cancel::new()).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(fs::read_dir(folder.incoming()).unwrap().count(), 0);
        assert!(free(&root).is_some_and(|free| free > 0));
        fs::remove_dir_all(root).unwrap();
    }
}
