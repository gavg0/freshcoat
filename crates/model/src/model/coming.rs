//! Files on their way in: what is in a folder, how far copying is, and what stayed out and why.

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use freshcoat_kit::{Own, PictureID, bundle::EXTENSION};
use gpui::{Context, EventEmitter, Task};

use super::{
    PhotoInHand, WallpaperModel,
    notices::Perform,
    videos::{Refused, bring},
};

/// What files brought that somebody besides the library should know of.
#[derive(Clone, Debug, PartialEq)]
pub enum Arrived {
    /// Made by Freshcoat, with pictures and collections in them. They come in once somebody has said yes.
    Files(Vec<PathBuf>),
    /// Several pictures came into the library, in this order, and into no collection.
    Pictures(Vec<PictureID>),
    /// Shapes and effects that came with pictures. Somebody has to say whether they may be used.
    Shapes(Vec<Own>),
}

impl EventEmitter<Arrived> for WallpaperModel {}

/// No more from one folder. Whoever drops their whole disk stops it before.
const MOST: usize = 5000;
/// A few photos are there before one has read that they are being copied.
pub(super) const QUIET: Duration = Duration::from_millis(400);
/// Folders in folders in folders.
const DEEPEST: usize = 12;
/// Folders that macOS shows as one file. What is in them is nobody's picture.
const PACKAGES: [&str; 14] = [
    "app",
    "aplibrary",
    "bundle",
    "cocatalog",
    "fcpbundle",
    "framework",
    "imovielibrary",
    "key",
    "lrdata",
    "lrlibrary",
    "pages",
    "photolibrary",
    "photoslibrary",
    "tvlibrary",
];

fn has_ending(file: &Path, endings: &[&str]) -> bool {
    file.extension().and_then(OsStr::to_str).is_some_and(|own| endings.iter().any(|ending| own.eq_ignore_ascii_case(ending)))
}

/// Everything in a folder and the ones in it, by name. Nothing hidden, and no way out of it through a link.
fn unfold(folder: &Path, deep: usize, found: &mut Vec<PathBuf>) {
    let mut inside: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().collect();
    inside.sort_by_cached_key(|entry| entry.file_name().to_string_lossy().to_lowercase());
    for entry in inside {
        if found.len() >= MOST || entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_file() => found.push(path),
            Ok(kind) if kind.is_dir() && deep < DEEPEST && !has_ending(&path, &PACKAGES) => unfold(&path, deep + 1, found),
            _ => {}
        }
    }
}

/// What didn't come in.
#[derive(Default)]
pub(super) struct StayedOut {
    refused: Vec<Refused>,
    /// Until somebody has taken what did come in, see `is_bringing`.
    _held: Arc<()>,
}

impl StayedOut {
    /// After what did come in. One file says why itself, for several `reasons` does.
    pub fn line(&self) -> Option<String> {
        match &self.refused[..] {
            [] => None,
            [one] => Some(one.problem.clone()),
            many => Some(format!("{} files stayed out", many.len())),
        }
    }

    /// Each reason once. None when `line` has said it all.
    pub fn reasons(&self) -> Option<String> {
        if self.refused.len() < 2 {
            return None;
        }
        let (strange, others): (Vec<_>, Vec<_>) = self.refused.iter().partition(|one| one.is_strange);
        let named = match &strange[..] {
            [] => None,
            [one] => Some(one.problem.clone()),
            [one, other] => Some(format!("{} and {} aren't photos or videos Freshcoat can read.", one.name, other.name)),
            [one, other, rest @ ..] => {
                Some(format!("{}, {} and {} more aren't photos or videos Freshcoat can read.", one.name, other.name, rest.len()))
            }
        };
        let more = others.len().saturating_sub(3);
        let all = others.iter().take(3).map(|one| one.problem.clone()).chain(named);
        let mut text = all.collect::<Vec<_>>().join(" ");
        if more > 0 {
            text.push_str(&format!(" {more} more couldn't come in either."));
        }
        Some(text)
    }

    /// The button that says why.
    pub fn why(&self) -> Option<(gpui::SharedString, Perform)> {
        let reasons = self.reasons()?;
        Some(("Why?".into(), Rc::new(move |model, cx| model.show_problem(reasons.clone(), cx))))
    }
}

/// Many files in or out: how far it is, in one notice from the first to the last.
pub(super) struct Work {
    notice: u64,
    stop: Arc<AtomicBool>,
}

impl WallpaperModel {
    /// Files of Freshcoat's own go to whoever asks about them. The others stay here.
    pub(super) fn sort_out(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) -> Vec<PathBuf> {
        let (own, others): (Vec<_>, Vec<_>) = files.into_iter().partition(|file| has_ending(file, &[EXTENSION]));
        if !own.is_empty() {
            cx.emit(Arrived::Files(own));
        }
        others
    }

    /// The readable ones, and what stayed out. Folders become what can be read in them. Dropping the task stops it.
    pub(super) fn copy_in(&self, files: Vec<PathBuf>, cx: &mut Context<Self>) -> Task<(Vec<PhotoInHand>, StayedOut)> {
        let (folder, maker, one_by_one) = (self.folder.clone(), self.film_maker.clone(), self.videos.one_by_one.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let (is_stopped, (tell, heard)) = (stop.clone(), async_channel::unbounded());
        let copied = cx.background_executor().spawn(async move {
            let (mut made, mut videos, mut refused) = (Vec::new(), Vec::new(), Vec::new());
            // With the folder they were in.
            let mut all: Vec<(PathBuf, Option<usize>)> = Vec::new();
            let mut folders: Vec<(String, usize)> = Vec::new();
            for file in files {
                if file.is_dir() && !has_ending(&file, &PACKAGES) {
                    let mut found = Vec::new();
                    unfold(&file, 0, &mut found);
                    all.extend(found.into_iter().map(|file| (file, Some(folders.len()))));
                    folders.push((file.file_name().unwrap_or_default().to_string_lossy().into_owned(), 0));
                } else {
                    all.push((file, None));
                }
            }
            let count = all.len();
            for (done, (file, from)) in all.into_iter().enumerate() {
                if is_stopped.load(Ordering::Relaxed) {
                    break;
                }
                let _ = tell.try_send((done, count));
                match bring(&file, &folder, &*maker, &one_by_one) {
                    Ok((photo, video)) => {
                        made.push(photo);
                        videos.extend(video);
                        from.into_iter().for_each(|from| folders[from].1 += 1);
                    }
                    // Nobody expects their lists and notes to come along.
                    Err(why) if why.is_strange && from.is_some() => {}
                    Err(why) => {
                        refused.push(why);
                        from.into_iter().for_each(|from| folders[from].1 += 1);
                    }
                }
            }
            if !is_stopped.load(Ordering::Relaxed) {
                let empty = folders.into_iter().filter(|(_, came)| *came == 0);
                refused.extend(empty.map(|(name, _)| Refused {
                    problem: format!("There is no photo or video in {name}."),
                    name,
                    is_strange: false,
                }));
            }
            (made, videos, refused)
        });
        let (since, held) = (Instant::now(), self.bringing.clone());
        cx.spawn(async move |this, cx| {
            while let Ok(mut at) = heard.recv().await {
                while let Ok(next) = heard.try_recv() {
                    at = next;
                }
                let (done, all) = at;
                if since.elapsed() < QUIET || all < 2 {
                    continue;
                }
                this.update(cx, |model, cx| model.say_work(format!("Copying {} of {all}…", done + 1), &stop, cx)).ok();
                cx.background_executor().timer(Duration::from_millis(60)).await;
            }
            let (made, videos, refused) = copied.await;
            this.update(cx, |model, cx| {
                model.end_work(&stop, cx);
                model.prepare(videos, cx);
            })
            .ok();
            (made, StayedOut { refused, _held: held })
        })
    }

    /// Photos are on their way in that no picture shows yet.
    pub(super) fn is_bringing(&self) -> bool {
        Arc::strong_count(&self.bringing) > 1 || self.is_importing()
    }

    pub(super) fn say_work(&mut self, text: String, stop: &Arc<AtomicBool>, cx: &mut Context<Self>) {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let is_own = self.work.as_ref().is_some_and(|work| Arc::ptr_eq(&work.stop, stop));
        if let Some(notice) = self.notice.as_mut().filter(|notice| is_own && self.work.as_ref().is_some_and(|own| own.notice == notice.id))
        {
            notice.text = text.into();
        } else if !is_own || self.notice.is_none() {
            let stopped = stop.clone();
            let perform: Perform = Rc::new(move |_, _| stopped.store(true, Ordering::Relaxed));
            self.present(text.into(), false, [("Stop".into(), perform)], 3600, cx);
            self.work = self.notice.as_ref().map(|notice| Work { notice: notice.id, stop: stop.clone() });
        }
        cx.notify();
    }

    pub(super) fn end_work(&mut self, stop: &Arc<AtomicBool>, cx: &mut Context<Self>) {
        if let Some(own) = self.work.take_if(|work| Arc::ptr_eq(&work.stop, stop)) {
            self.drop_notice(own.notice, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(name: &str, is_strange: bool) -> Refused {
        let problem = if is_strange { format!("{name} isn't a photo.") } else { format!("{name} is too short.") };
        Refused { name: name.into(), problem, is_strange }
    }

    #[test]
    fn several_say_how_many_and_one_says_why() {
        let out = |refused: Vec<Refused>| StayedOut { refused, ..StayedOut::default() };
        assert_eq!((out(vec![]).line(), out(vec![]).reasons()), (None, None));
        assert_eq!(out(vec![refused("a.mov", false)]).line().as_deref(), Some("a.mov is too short."));
        let many = out(vec![refused("a.txt", true), refused("a.mov", false), refused("b.txt", true), refused("c.txt", true)]);
        assert_eq!(many.line().as_deref(), Some("4 files stayed out"));
        let reasons = "a.mov is too short. a.txt, b.txt and 1 more aren't photos or videos Freshcoat can read.";
        assert_eq!(many.reasons().as_deref(), Some(reasons));
    }
}
