//! Making loops of videos, on a thread of their own: one takes minutes.

use std::{
    cell::Cell,
    fs, io,
    path::{Path, PathBuf},
    thread,
};

use async_channel::{Receiver, Sender};
use freshcoat_kit::{WallpaperFolder, new_id};
use freshcoat_motion::FilmError;
use freshcoat_render::{Bitmap, Cancel};

use super::{
    Job, Source,
    bring::{Draft, fetch},
};

/// What makes a photo and a loop of a video. Tests have one of their own that fails when they want.
pub trait FilmMaker: Send + Sync {
    fn first_frame(&self, video: &Path) -> Result<Bitmap, FilmError>;
    fn loop_from(&self, video: &Path, to: &Path, cancel: &Cancel, progress: &dyn Fn(f32)) -> Result<(), FilmError>;
}

/// macOS.
pub(in crate::model) struct LiveFilmMaker;

impl FilmMaker for LiveFilmMaker {
    fn first_frame(&self, video: &Path) -> Result<Bitmap, FilmError> {
        freshcoat_motion::first_frame(video)
    }

    fn loop_from(&self, video: &Path, to: &Path, cancel: &Cancel, progress: &dyn Fn(f32)) -> Result<(), FilmError> {
        freshcoat_motion::loop_from(video, to, cancel, progress)
    }
}

pub(super) enum Step {
    /// 0 to 1. Comes once for each percent.
    Share(f32),
    /// From another disk. Whoever still wants the copy gives it its place.
    Fetched(io::Result<Draft>),
    Filmed(Result<Finished, FilmError>),
}

impl Step {
    /// The thread ended without a word, or there was none.
    pub fn stuck(job: &Job) -> Self {
        let why = "Freshcoat got stuck on it.";
        match job.source {
            Source::Elsewhere(_) => Self::Fetched(Err(io::Error::other(why))),
            Source::Waiting(_) => Self::Filmed(Err(FilmError::Failed(why.into()))),
        }
    }
}

/// A loop that isn't in its place yet. Whoever wants it takes it there, otherwise it goes.
pub(super) struct Finished(PathBuf);

impl Finished {
    pub fn keep(self, place: &Path) -> io::Result<()> {
        fs::rename(&self.0, place)
    }
}

impl Drop for Finished {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Does the next thing for a video. When nobody listens any more, what it made goes again.
pub(super) fn start(job: Job, folder: WallpaperFolder, maker: std::sync::Arc<dyn FilmMaker>, cancel: Cancel) -> Receiver<Step> {
    let (tell, steps) = async_channel::unbounded();
    let work = move || {
        let last = Cell::new(-1);
        let progress = |share: f32| {
            let percent = (share.clamp(0.0, 1.0) * 100.0) as i32;
            if last.replace(percent) != percent {
                say(&tell, Step::Share(share));
            }
        };
        let step = match &job.source {
            Source::Elsewhere(video) => Step::Fetched(fetch(video, &folder, &cancel, &progress)),
            Source::Waiting(video) => {
                // Not beside the photos: there every draft would be news.
                let film = Finished(folder.incoming().join(format!("loop-{}.mov", new_id())));
                Step::Filmed(maker.loop_from(video, &film.0, &cancel, &progress).map(|()| film))
            }
        };
        say(&tell, step);
    };
    // Without a thread the channel closes, and that counts as a failure.
    let _ = thread::Builder::new().name("own video".into()).spawn(work);
    steps
}

fn say(tell: &Sender<Step>, step: Step) {
    let _ = tell.try_send(step);
}
