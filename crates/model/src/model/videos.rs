//! Your own videos. The first frame is a photo like any other and there at once; the loop beside it, which is what moves, is made
//! in the background, one video after the other. Until then the original waits in `live/incoming`, so nothing is lost when the
//! file goes or Freshcoat quits.

mod bring;
mod film;
mod undo;

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

use freshcoat_kit::{IncomingNote, PhotoBaseSource, Recipe, movie};
use freshcoat_motion::{FilmError, Movement};
use freshcoat_render::Cancel;
use gpui::{Context, Task};

pub(super) use bring::{Refused, bring};
pub use film::FilmMaker;
pub(super) use film::LiveFilmMaker;
use film::{Finished, Step};

use super::{WallpaperModel, notices::News};

/// After that many failures a video stays a photo.
const TRIES: u32 = 3;
/// How long to wait for room on the disk.
const REST: Duration = Duration::from_secs(300);
/// A film shorter than this needs no progress, and what was added is said first.
const QUIET: Duration = Duration::from_millis(700);
/// From there on it would only flash up before the news that it is done.
const NEARLY: f32 = 0.9;

/// A video whose loop isn't there yet.
#[derive(Clone)]
pub(super) struct Job {
    /// The hash its photo is named by.
    hash: String,
    name: String,
    tries: u32,
    /// How far the best try got. The next one is said from there on: a number that falls looks broken.
    reached: f32,
    source: Source,
}

#[derive(Clone)]
enum Source {
    /// On another disk still.
    Elsewhere(PathBuf),
    /// In `live/incoming`.
    Waiting(PathBuf),
}

struct Loop {
    file: PathBuf,
    seconds: f32,
    /// To know it again without reading it.
    size: u64,
    changed: Option<SystemTime>,
}

struct Running {
    hash: String,
    cancel: Cancel,
    share: f32,
    since: Instant,
    _steps: Task<()>,
}

#[derive(Default)]
pub(super) struct Videos {
    /// The loops in the library, by the hash of their photo.
    loops: HashMap<String, Loop>,
    queue: Vec<Job>,
    running: Option<Running>,
    /// Their loop came with an import. When its Undo takes that away they are back in the queue.
    aside: Vec<Job>,
    imports: usize,
    undo: Option<Task<()>>,
    /// Brought in, and no picture of the library shows them yet: a page has them in hand. It puts them down when they are kept,
    /// when others take their place and when it closes.
    in_hand: HashSet<String>,
    /// Those that were finished since there was nothing to do, by hash and name.
    done: Vec<(String, String)>,
    /// The disk is full. It goes on when this is through, or when nothing waits for room any more.
    rest: Option<Task<()>>,
    has_said_full: bool,
    has_quit: bool,
    pub(super) one_by_one: Arc<Mutex<()>>,
}

pub(super) fn hash_of(photo: &PhotoBaseSource) -> Option<&str> {
    match photo {
        PhotoBaseSource::File(name) => name.split('.').next(),
        PhotoBaseSource::Mac(_) => None,
    }
}

fn hash_in(recipe: &Recipe) -> Option<&str> {
    hash_of(&recipe.photo()?.source)
}

impl WallpaperModel {
    /// What a picture does on the lock screen, and in its place when it is played. Cheap enough for every tile of a page:
    /// nothing is read from disk.
    pub fn movement(&self, recipe: &Recipe) -> Movement {
        if freshcoat_motion::moves(recipe) {
            return Movement::Drawn;
        }
        // With anything on top it is a drawing of its first frame.
        let film = hash_in(recipe).filter(|_| recipe.is_plain_photo()).and_then(|hash| self.videos.loops.get(hash));
        film.map_or(Movement::Still, |film| Movement::Video(film.file.clone()))
    }

    /// How long the video behind a picture is, in seconds. None for everything that didn't come from a video, and until its
    /// loop is made.
    pub fn video_seconds(&self, recipe: &Recipe) -> Option<f32> {
        self.videos.loops.get(hash_in(recipe)?).map(|film| film.seconds)
    }

    /// Whether the photo of a picture came from a video whose loop is still being made.
    pub fn is_preparing(&self, recipe: &Recipe) -> bool {
        hash_in(recipe).is_some_and(|hash| self.videos.queue.iter().any(|job| job.hash == hash))
    }

    /// Whether it is, but there is no room for its loop. It is tried again now and then.
    pub fn is_out_of_room(&self, recipe: &Recipe) -> bool {
        let waits = |job: &Job| matches!(job.source, Source::Waiting(_)) && hash_in(recipe) == Some(&job.hash);
        self.videos.rest.is_some() && self.videos.queue.iter().any(waits)
    }

    /// Looks which photos have a loop. Reads only those that are new.
    pub(super) fn read_videos(&mut self) {
        let mut before = std::mem::take(&mut self.videos.loops);
        for entry in fs::read_dir(self.folder.photos()).into_iter().flatten().flatten() {
            let file = entry.path();
            let hash = file.file_stem().and_then(|stem| stem.to_str()).filter(|hash| !hash.starts_with('.'));
            let Some(hash) = hash.filter(|_| file.extension().is_some_and(|ending| ending == "mov")).map(str::to_owned) else { continue };
            let Ok(about) = entry.metadata() else { continue };
            let (size, changed) = (about.len(), about.modified().ok());
            let known = before.remove(&hash).filter(|known| known.size == size && known.changed == changed);
            let read = || Some(Loop { seconds: movie::loop_seconds(&file)?, file: file.clone(), size, changed });
            if let Some(film) = known.or_else(read) {
                self.videos.loops.insert(hash, film);
            }
        }
    }

    /// At start-up: what an ended Freshcoat didn't finish goes on.
    pub(super) fn resume_videos(&mut self, cx: &mut Context<Self>) {
        self.folder.clear_incoming_drafts();
        for video in self.folder.all_incoming() {
            // It never got to the end, not even to an error. The next time wouldn't be better.
            if video.note.tries >= TRIES {
                self.folder.forget_incoming(&video.hash);
                if self.needs_video(&video.hash) && !self.videos.loops.contains_key(&video.hash) {
                    let text = stays_a_photo(&video.note.name, "Freshcoat couldn't make it move.");
                    self.say_when_free(News { text, is_problem: true, about: vec![video.hash] }, cx);
                }
                continue;
            }
            let IncomingNote { name, tries } = video.note;
            self.videos.queue.push(Job { hash: video.hash, name, tries, reached: 0.0, source: Source::Waiting(video.file) });
        }
        self.go_on_with_videos(cx);
    }

    /// These came in just now and are in a page's hand.
    pub(super) fn prepare(&mut self, jobs: Vec<Job>, cx: &mut Context<Self>) {
        for job in jobs {
            let is_known = self.videos.queue.iter().chain(&self.videos.aside).any(|known| known.hash == job.hash);
            // One that waited already can have been finished or stopped since.
            if !is_known && matches!(&job.source, Source::Waiting(file) if !file.exists()) {
                continue;
            }
            self.videos.in_hand.insert(job.hash.clone());
            if !is_known {
                self.videos.queue.push(job);
            }
        }
        self.go_on_with_videos(cx);
    }

    /// What was in hand is in the library now, or it isn't wanted.
    pub(super) fn put_down<'a>(&mut self, photos: impl IntoIterator<Item = &'a PhotoBaseSource>, cx: &mut Context<Self>) {
        for hash in photos.into_iter().filter_map(hash_of) {
            self.videos.in_hand.remove(hash);
        }
        self.go_on_with_videos(cx);
    }

    /// Whether something still shows the photo of this name.
    fn needs_video(&self, hash: &str) -> bool {
        let is_it = |recipe: &Recipe| hash_in(recipe) == Some(hash);
        self.pictures.values().any(|picture| is_it(&picture.recipe))
            || self.draft.iter().chain(self.unfinished().map(|work| &work.draft)).any(|draft| is_it(&draft.recipe))
            || self.state.try_on.as_ref().is_some_and(|tried| is_it(&tried.recipe))
            || self.videos.in_hand.contains(hash)
    }

    /// Whether this photo came from a video, also from one that isn't ready.
    pub(super) fn is_from_video(&self, recipe: &Recipe) -> bool {
        let is_known = |hash| self.videos.loops.contains_key(hash) || self.videos.queue.iter().any(|job| job.hash == hash);
        hash_in(recipe).is_some_and(is_known)
    }

    /// How many of these pictures have a video that isn't ready.
    pub(super) fn waiting_videos(&self, pictures: &[Recipe]) -> usize {
        self.videos.queue.iter().filter(|job| pictures.iter().any(|recipe| hash_in(recipe) == Some(&job.hash))).count()
    }

    /// `go_on_with_videos` once all of it is done: several pictures can be deleted in a row.
    pub(super) fn see_to_videos(&mut self, cx: &mut Context<Self>) {
        if !self.videos.queue.is_empty() {
            let own = cx.weak_entity();
            cx.defer(move |cx| _ = own.update(cx, Self::go_on_with_videos));
        }
    }

    /// Makes the queue fit what is in the library, and starts the next one. Call it after everything that changes either.
    pub(super) fn go_on_with_videos(&mut self, cx: &mut Context<Self>) {
        if self.videos.has_quit {
            return self.say_progress(cx);
        }
        self.sort_videos();
        let is_copy = |job: &&Job| matches!(job.source, Source::Elsewhere(_));
        let wanted: Vec<&Job> = self.videos.queue.iter().filter(|job| self.needs_video(&job.hash)).collect();
        // Copies first: the disk they come from may be pulled out. They also go on while there is no room for a loop.
        let copy = wanted.iter().copied().find(is_copy).cloned();
        let film = wanted.iter().copied().find(|job| !is_copy(job)).cloned();
        if film.is_none() {
            (self.videos.rest, self.videos.has_said_full) = (None, false);
        }
        if self.videos.running.is_none()
            && let Some(job) = copy.or(film.filter(|_| self.videos.rest.is_none()))
        {
            self.start_video(job, cx);
        }
        self.say_progress(cx);
        if self.videos.running.is_none() && !self.videos.done.is_empty() {
            // Whoever called this may have something to say first.
            let own = cx.weak_entity();
            cx.defer(move |cx| _ = own.update(cx, Self::videos_are_through));
        }
    }

    /// In the queue is what has a photo and no loop. What runs is in the queue, and something shows it.
    fn sort_videos(&mut self) {
        if self.videos.queue.is_empty() && self.videos.aside.is_empty() {
            return;
        }
        let shown: HashSet<String> = self.pictures.values().filter_map(|picture| hash_in(&picture.recipe)).map(str::to_owned).collect();
        self.videos.in_hand.retain(|hash| !shown.contains(hash));
        let folder = self.folder.clone();
        let photo = |hash: &str| PhotoBaseSource::File(format!("{hash}.heic"));
        let has_photo = |hash: &str| folder.video_place(&photo(hash)).is_some_and(|place| place.with_extension("heic").is_file());
        let has_loop = |hash: &str| folder.video_of(&photo(hash)).is_some();
        // A deleted picture can come back, so its video waits and goes with the photo.
        let is_wanted = |hash: &str| self.needs_video(hash) && has_photo(hash) && !has_loop(hash);
        if self.videos.running.as_ref().is_some_and(|running| !is_wanted(&running.hash)) {
            self.interrupt_video();
        }
        let has_undo = self.videos.imports > 0 || self.videos.undo.is_some();
        let (queue, aside) = (std::mem::take(&mut self.videos.queue), std::mem::take(&mut self.videos.aside));
        for job in queue.into_iter().chain(aside) {
            match (has_photo(&job.hash), has_loop(&job.hash)) {
                (true, false) => self.videos.queue.push(job),
                (true, true) if has_undo => self.videos.aside.push(Job { tries: 0, reached: 0.0, ..job }),
                _ => self.forget_job(&job.hash),
            }
        }
    }

    fn start_video(&mut self, mut job: Job, cx: &mut Context<Self>) {
        if matches!(job.source, Source::Waiting(_)) {
            // Counted before: should Freshcoat end over this video each time, it stops trying.
            job.tries += 1;
            self.note_tries(&job.hash, job.tries);
        }
        let cancel = Cancel::new();
        let steps = film::start(job.clone(), self.folder.clone(), self.film_maker.clone(), cancel.clone());
        let (hash, share) = (job.hash.clone(), job.reached);
        let listen = cx.spawn(async move |this, cx| {
            loop {
                let step = steps.recv().await;
                let is_last = !matches!(step, Ok(Step::Share(_)));
                let step = step.unwrap_or_else(|_| Step::stuck(&job));
                if this.update(cx, |model, cx| model.video_went_on(&job, step, cx)).is_err() || is_last {
                    return;
                }
            }
        });
        self.videos.running = Some(Running { hash, cancel, share, since: Instant::now(), _steps: listen });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(QUIET).await;
            this.update(cx, |model, cx| model.say_progress(cx)).ok();
        })
        .detach();
    }

    fn note_tries(&mut self, hash: &str, tries: u32) {
        let Some(job) = self.videos.queue.iter_mut().find(|job| job.hash == hash) else { return };
        job.tries = tries;
        // When this can't be saved, it is only counted until Freshcoat quits.
        let _ = self.folder.note_incoming(hash, &IncomingNote { name: job.name.clone(), tries });
    }

    /// Stops the one that is being made, through no fault of its own.
    fn interrupt_video(&mut self) {
        let Some(running) = self.videos.running.take() else { return };
        running.cancel.cancel();
        let filmed = self.videos.queue.iter().find(|job| job.hash == running.hash && matches!(job.source, Source::Waiting(_)));
        if let Some(tries) = filmed.map(|job| job.tries.saturating_sub(1)) {
            self.note_tries(&running.hash, tries);
        }
    }

    fn video_went_on(&mut self, job: &Job, step: Step, cx: &mut Context<Self>) {
        match step {
            // A draft that goes doesn't say so.
            Step::Share(_) if !self.needs_video(&job.hash) => return self.go_on_with_videos(cx),
            Step::Share(share) => {
                if let Some(running) = &mut self.videos.running {
                    running.share = running.share.max(share);
                }
                return self.say_progress(cx);
            }
            Step::Fetched(fetched) => {
                self.videos.running = None;
                match fetched.and_then(|copy| copy.keep(&self.folder, &job.hash, &job.name)) {
                    Ok(video) => self.videos.queue.iter_mut().filter(|own| own.hash == job.hash).for_each(|own| {
                        own.source = Source::Waiting(video.file.clone());
                    }),
                    Err(error) => {
                        let why = match error.kind() {
                            io::ErrorKind::StorageFull => "There isn't enough room on this Mac to copy it.".to_owned(),
                            io::ErrorKind::NotFound => "The file is gone.".to_owned(),
                            _ => format!("It couldn't be copied: {error}"),
                        };
                        self.give_up_video(job, &why, cx);
                    }
                }
            }
            Step::Filmed(filmed) => {
                let reached = self.videos.running.take().map_or(0.0, |running| running.share);
                self.videos.queue.iter_mut().filter(|own| own.hash == job.hash).for_each(|own| own.reached = reached);
                let photo = PhotoBaseSource::File(format!("{}.heic", job.hash));
                let kept = filmed.and_then(|film: Finished| match self.folder.video_place(&photo) {
                    // An import can have brought it meanwhile.
                    Some(place) if !place.exists() => film.keep(&place).map_err(|error| FilmError::Failed(error.to_string())),
                    _ => Ok(()),
                });
                self.video_ended(job, kept, cx);
            }
        }
        self.go_on_with_videos(cx);
        cx.notify();
    }

    fn video_ended(&mut self, job: &Job, end: Result<(), FilmError>, cx: &mut Context<Self>) {
        match end {
            Ok(()) => {
                self.videos.has_said_full = false;
                self.videos.done.push((job.hash.clone(), job.name.clone()));
                self.read_videos();
                self.driver.changed();
            }
            Err(FilmError::Cancelled) => self.note_tries(&job.hash, job.tries - 1),
            Err(FilmError::DiskFull) => {
                self.note_tries(&job.hash, job.tries - 1);
                self.videos.rest = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(REST).await;
                    this.update(cx, |model, cx| {
                        model.videos.rest = None;
                        model.go_on_with_videos(cx);
                    })
                    .ok();
                }));
                if !std::mem::replace(&mut self.videos.has_said_full, true) {
                    let text = format!("{} can't move yet: this Mac needs 3 GB of free space for it", job.name);
                    self.say_when_free(News { text, is_problem: true, about: vec![job.hash.clone()] }, cx);
                }
            }
            Err(FilmError::TooShort) => self.give_up_video(job, &FilmError::TooShort.to_string(), cx),
            Err(error) if job.tries >= TRIES => self.give_up_video(job, &error.to_string(), cx),
            Err(_) => {
                // Behind the others.
                self.videos.queue.sort_by_key(|own| own.hash == job.hash);
            }
        }
    }

    fn forget_job(&mut self, hash: &str) {
        self.videos.queue.retain(|own| own.hash != hash);
        self.videos.in_hand.remove(hash);
        self.folder.forget_incoming(hash);
    }

    fn give_up_video(&mut self, job: &Job, why: &str, cx: &mut Context<Self>) {
        self.forget_job(&job.hash);
        self.say_when_free(News { text: stays_a_photo(&job.name, why), is_problem: true, about: vec![job.hash.clone()] }, cx);
    }

    /// Says what was finished, once nothing is left to do.
    fn videos_are_through(&mut self, cx: &mut Context<Self>) {
        if self.videos.running.is_some() {
            return;
        }
        let done = std::mem::take(&mut self.videos.done);
        let text = match &done[..] {
            [] => return,
            [(_, one)] => format!("{one} moves now"),
            many => format!("{} videos move now", many.len()),
        };
        self.say_when_free(News { text, is_problem: false, about: done.into_iter().map(|(hash, _)| hash).collect() }, cx);
    }

    /// The button beside the progress: they stay photos.
    fn stop_videos(&mut self, cx: &mut Context<Self>) {
        self.interrupt_video();
        let wanted: Vec<Job> = self.videos.queue.iter().filter(|job| self.needs_video(&job.hash)).cloned().collect();
        for job in &wanted {
            self.forget_job(&job.hash);
        }
        self.videos.done.clear();
        self.go_on_with_videos(cx);
        let text = match &wanted[..] {
            [] => return,
            [one] => format!("{} stays a photo", one.name),
            many => format!("{} videos stay photos", many.len()),
        };
        self.show(text, cx);
    }

    /// Freshcoat quits. The next one begins this video again.
    pub(super) fn quit_videos(&mut self) {
        self.interrupt_video();
        self.videos.has_quit = true;
    }

    /// "Preparing Beach walk, 40 %". None when nothing is being prepared. `is_up`: it is being said already.
    pub(super) fn video_progress(&self, is_up: bool) -> Option<String> {
        let running =
            self.videos.running.as_ref().filter(|running| is_up || (running.since.elapsed() >= QUIET && running.share < NEARLY))?;
        let job = self.videos.queue.iter().find(|job| job.hash == running.hash)?;
        let left = self.videos.queue.iter().filter(|job| self.needs_video(&job.hash)).count();
        let (all, done) = (left + self.videos.done.len(), self.videos.done.len() as f32);
        let percent = |share: f32| (share * 100.0).floor();
        Some(match job.source {
            Source::Elsewhere(_) => format!("Copying {}, {} %", job.name, percent(running.share)),
            Source::Waiting(_) if all > 1 => format!("Preparing {all} videos, {} %", percent((done + running.share) / all as f32)),
            Source::Waiting(_) => format!("Preparing {}, {} %", job.name, percent(running.share)),
        })
    }

    pub(super) fn stop_button() -> super::notices::Perform {
        std::rc::Rc::new(Self::stop_videos)
    }
}

#[cfg(test)]
mod tests;

fn stays_a_photo(name: &str, why: &str) -> String {
    format!("{name} stays a photo. {}", why.trim_end_matches('.'))
}
