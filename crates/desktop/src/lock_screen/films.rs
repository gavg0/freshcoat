//! Loops for the scene: which are asked for, making them one at a time, and putting them in when they are ready.

use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use freshcoat_kit::{PhotoBase, PhotoBaseSource, PixelSize, Recipe};
use freshcoat_motion::{FilmError, Loops, Movement};
use freshcoat_render::{Cancel, PhotoFile, PhotoSource, PictureCache};

use super::{
    Inner, LoopState,
    scene::Entry,
    studio::{Job, Run},
};
use crate::{
    Rest,
    later::{offload, spawn},
    spaces::file_name,
};

/// What `Loops` does. Tests film nothing.
pub(super) trait Films: Send + Sync {
    fn name(&self, recipe: &Recipe, size: PixelSize) -> String;
    fn ready(&self, recipe: &Recipe, size: PixelSize) -> Option<PathBuf>;
    /// Blocks.
    fn make(&self, recipe: &Recipe, size: PixelSize, cancel: &Cancel, progress: &dyn Fn(f32)) -> Result<PathBuf, FilmError>;
    /// Blocks.
    fn trim(&self, keeping: &HashSet<String>, room: u64);
    /// In bytes.
    fn weigh(&self, film: &Path) -> u64;
    /// What a film of this size takes at most, mostly.
    fn guess(&self, size: PixelSize) -> u64;
    /// Whether macOS can read a film. Blocks.
    fn plays(&self, film: &Path) -> bool;
    /// Width by height of a photo, which its video has too.
    fn aspect(&self, photo: &PhotoBaseSource) -> Option<f32>;
}

pub(super) struct LiveFilms {
    pub loops: Arc<Loops>,
    pub cache: Arc<PictureCache>,
}

impl Films for LiveFilms {
    fn name(&self, recipe: &Recipe, size: PixelSize) -> String {
        Loops::name(recipe, size)
    }

    fn ready(&self, recipe: &Recipe, size: PixelSize) -> Option<PathBuf> {
        self.loops.ready(recipe, size)
    }

    fn make(&self, recipe: &Recipe, size: PixelSize, cancel: &Cancel, progress: &dyn Fn(f32)) -> Result<PathBuf, FilmError> {
        self.loops.make(recipe, size, cancel, progress)
    }

    fn trim(&self, keeping: &HashSet<String>, room: u64) {
        self.loops.trim(keeping, room);
    }

    fn weigh(&self, film: &Path) -> u64 {
        std::fs::metadata(film).map_or(0, |about| about.len())
    }

    fn guess(&self, size: PixelSize) -> u64 {
        Loops::guess(size)
    }

    fn plays(&self, film: &Path) -> bool {
        freshcoat_motion::first_frame(film).is_ok()
    }

    fn aspect(&self, photo: &PhotoBaseSource) -> Option<f32> {
        let about = PhotoFile::info(&self.cache.shelf.file(photo)?)?;
        (about.width > 0 && about.height > 0).then(|| about.width as f32 / about.height as f32)
    }
}

enum News {
    Progress(f32),
    Ended(Result<PathBuf, FilmError>),
}

impl Inner {
    /// The scene's entry for a drawing.
    pub(super) fn entry(&self, still: &Path) -> Entry {
        let (name, mut entry) = (file_name(still), Entry::of(still));
        let old = self.scene.borrow().entries().find(|entry| entry.name() == name).cloned();
        let known = self.known.borrow().get(&name).cloned();
        let known = known.or_else(|| old.as_ref().and_then(|old| Some((old.recipe.clone()?, old.size?))));
        if let Some((recipe, size)) = known {
            match Movement::of(&recipe, &self.folder) {
                Movement::Still => (),
                Movement::Drawn => entry.film = self.films.ready(&recipe, size),
                Movement::Video(film) => {
                    entry.film = Some(film);
                    entry.crop = recipe.photo().and_then(|photo| self.crop(photo, size));
                }
            }
            (entry.recipe, entry.size) = (Some(recipe), Some(size));
        } else if let Some(old) = old {
            (entry.film, entry.crop) = (old.film.filter(|film| film.exists()), old.crop);
        }
        entry
    }

    /// None where the whole video fills the display.
    fn crop(&self, photo: &PhotoBase, size: PixelSize) -> Option<[f64; 4]> {
        let part = photo.crop(self.films.aspect(&photo.source)?, size.width as f32 / size.height as f32);
        let is_all = part.width > 0.9995 && part.height > 0.9995;
        (!is_all).then_some([part.x, part.y, part.width, part.height])
    }

    /// Loops can go missing: trimmed, or deleted by hand. And those of other pictures can have become ready.
    pub(super) fn refresh_films(&self) {
        let stills: Vec<PathBuf> = self.scene.borrow().entries().map(|entry| entry.still.clone()).collect();
        let fresh: Vec<Entry> = stills.iter().map(|still| self.entry(still)).collect();
        let changed = self.change_scene(|scene| {
            for entry in scene.displays.values_mut().chain(&mut scene.other) {
                if let Some(fresh) = fresh.iter().find(|fresh| fresh.still == entry.still) {
                    *entry = Entry { seen: entry.seen, ..fresh.clone() };
                }
            }
        });
        if let Err(error) = changed {
            self.log.say(format!("{}: {error}", Self::NO_SCENE));
        }
    }

    fn job(&self, name: &str) -> Option<Job> {
        let (recipe, size) = self.known.borrow().get(name).cloned()?;
        let is_open = Movement::of(&recipe, &self.folder) == Movement::Drawn && self.films.ready(&recipe, size).is_none();
        is_open.then(|| Job { name: self.films.name(&recipe, size), recipe, size })
    }

    /// The drawings whose loops come before all others: what is up, then what comes next.
    fn first(&self) -> Vec<String> {
        let up = self.wanted_displays().into_iter().filter(|display| !self.is_declined(&display.id));
        let up = up.filter_map(|display| Some(file_name(&self.wanted.borrow().get(&display.id)?.still)));
        up.chain(self.ahead.borrow().iter().cloned()).collect()
    }

    /// Asks for the loops of what is up and what comes next. In how many seconds to look again.
    pub(super) fn film(&self) -> Option<f64> {
        let now = self.agent.now();
        let mut jobs = Vec::new();
        if self.is_active() && self.refusal.borrow().is_none() {
            let first = self.first();
            jobs = first.iter().filter_map(|name| self.job(name)).collect();
            let stock = self.stock(&first);
            self.stocked.set(stock.ahead);
            jobs.extend(stock.jobs);
        } else {
            self.stocked.take();
        }
        let waits_for_power = || self.setup.get().only_plugged_in && self.agent.is_on_battery();
        let rest = || self.agent.rest().or_else(|| waits_for_power().then_some(Rest::Battery));
        let (rest, was_resting) = (if jobs.is_empty() { None } else { rest() }, self.studio.borrow().rest);
        self.studio.borrow_mut().wants(jobs, now);
        let (job, wait) = self.studio.borrow_mut().next(now, rest);
        if let Some(rest) = rest.filter(|rest| Some(*rest) != was_resting) {
            self.log.say(format!("no loops for now: {rest:?}"));
        }
        if let Some(job) = job {
            self.start(job, now);
        }
        wait
    }

    fn start(&self, job: Job, now: f64) {
        self.log.say(format!("loop {} asked for, {} x {}", job.name, job.size.width, job.size.height));
        let (send, receive) = async_channel::unbounded();
        let (films, cancel, name) = (self.films.clone(), Cancel::new(), job.name.clone());
        let work = {
            let cancel = cancel.clone();
            move || {
                let said = std::cell::Cell::new(None::<Instant>);
                let progress = |share: f32| {
                    if said.get().is_none_or(|at| at.elapsed() >= Duration::from_millis(100)) {
                        said.set(Some(Instant::now()));
                        send.try_send(News::Progress(share)).ok();
                    }
                };
                let made = films.make(&job.recipe, job.size, &cancel, &progress);
                send.try_send(News::Ended(made)).ok();
            }
        };
        let (me, worker) = (self.me.clone(), offload(work));
        let task = spawn(Box::pin(async move {
            let mut end = Err(FilmError::Failed("Freshcoat stopped while it made the film.".into()));
            while let Ok(news) = receive.recv().await {
                match (news, me.upgrade()) {
                    (News::Progress(share), Some(me)) => me.progresses(share),
                    (News::Ended(made), _) => end = made,
                    (_, None) => return,
                }
            }
            drop(worker);
            if let Some(me) = me.upgrade() {
                me.filmed(end);
            }
        }));
        self.studio.borrow_mut().running = Some(Run { name, cancel, progress: 0.0, began: now, _task: task });
    }

    fn progresses(&self, share: f32) {
        if let Some(running) = &mut self.studio.borrow_mut().running {
            running.progress = share.clamp(0.0, 1.0);
        }
        self.tell();
    }

    fn filmed(&self, made: Result<PathBuf, FilmError>) {
        let Some(run) = self.studio.borrow_mut().running.take() else { return };
        let (name, now) = (&run.name, self.agent.now());
        match made {
            Ok(file) => {
                let megabytes = std::fs::metadata(&file).map_or(0.0, |about| about.len() as f64 / 1e6);
                self.log.say(format!("loop {name} made in {:.0} s, {megabytes:.1} MB", now - run.began));
                self.studio.borrow_mut().succeeded(name);
                self.refresh_films();
                self.trim_films();
            }
            Err(FilmError::Cancelled) => self.log.say(format!("loop {name} stopped after {:.0} s", now - run.began)),
            Err(error) => {
                self.log.say(format!("loop {name} failed after {:.0} s: {error}", now - run.began));
                self.studio.borrow_mut().failed(name, &error, now);
            }
        }
        self.soon();
    }

    /// The extension says that it can't play a loop, but not which one.
    pub(super) fn look_at_films(&self) {
        let up: Vec<Entry> = self.displays().iter().filter_map(|display| self.scene.borrow().on(&display.id).cloned()).collect();
        let films: BTreeSet<PathBuf> = up.iter().filter_map(|entry| entry.film.clone()).collect();
        self.log.say(format!("the extension can't play a loop: looking at {}", films.len()));
        let (worker, me) = (self.films.clone(), self.me.clone());
        let looked = offload(move || films.into_iter().map(|film| (worker.plays(&film), film)).collect::<Vec<_>>());
        let task = spawn(Box::pin(async move {
            let films = looked.await.unwrap_or_default();
            if let Some(me) = me.upgrade() {
                let ended = me.studio.borrow_mut().checking.take();
                me.sorts_out(&up, films);
                drop(ended);
            }
        }));
        self.studio.borrow_mut().checking = Some(task);
    }

    fn sorts_out(&self, up: &[Entry], films: Vec<(bool, PathBuf)>) {
        let is_only = films.len() == 1;
        for (plays, film) in films {
            let name = file_name(&film);
            let is_drawn = up.iter().filter(|entry| entry.film.as_ref() == Some(&film)).filter_map(|entry| entry.recipe.as_ref());
            let is_drawn = is_drawn.into_iter().any(|recipe| Movement::of(recipe, &self.folder) == Movement::Drawn);
            let mut studio = self.studio.borrow_mut();
            if !plays && is_drawn && studio.remade.insert(name.clone()) {
                self.log.say(format!("{name} is broken: made again"));
                std::fs::remove_file(&film).ok();
            } else if !plays || is_only {
                let why = if plays { "is whole, the extension's log says more" } else { "is broken" };
                self.log.say(format!("{name} can't be played: it {why}"));
                studio.unplayable.insert(film);
            }
        }
        self.refresh_films();
        self.soon();
    }

    pub(super) fn trim_films(&self) {
        if self.is_active() {
            let (films, keeping, room) = (self.films.clone(), self.needed(), self.setup.get().room);
            drop(offload(move || films.trim(&keeping, room)));
        }
    }

    /// How far the film of a picture is.
    pub(super) fn movement(&self, entry: &Entry) -> LoopState {
        if let Some(film) = entry.film.as_ref().filter(|film| film.exists()) {
            let is_unplayable = self.studio.borrow().unplayable.contains(film);
            return if is_unplayable { LoopState::Failed("macOS can't play its film.".into()) } else { LoopState::Ready(film.clone()) };
        }
        let (Some(recipe), Some(size)) = (&entry.recipe, entry.size) else { return LoopState::Still };
        match Movement::of(recipe, &self.folder) {
            Movement::Still => LoopState::Still,
            Movement::Video(film) => LoopState::Ready(film),
            Movement::Drawn => {
                let name = self.films.name(recipe, size);
                let studio = self.studio.borrow();
                match &studio.running {
                    Some(running) if running.name == name => LoopState::Making(running.progress),
                    _ => studio.failure(&name).map_or(LoopState::Waiting, |text| LoopState::Failed(text.to_owned())),
                }
            }
        }
    }

    pub(super) fn needed(&self) -> HashSet<String> {
        let mut needed = if self.is_used() { self.scene.borrow().needed() } else { HashSet::new() };
        if !self.is_active() {
            return needed;
        }
        needed.extend(self.wanted.borrow().values().map(|wanted| file_name(&wanted.still)));
        needed.extend(self.studio.borrow().names().map(|name| format!("{name}.mov")));
        let stills: Vec<String> = self.wanted.borrow().values().map(|wanted| file_name(&wanted.still)).collect();
        let (known, ahead, round) = (self.known.borrow(), self.ahead.borrow(), self.round.borrow());
        for (recipe, size) in stills.iter().chain(&*ahead).chain(&round.drawn).filter_map(|name| known.get(name)) {
            needed.insert(format!("{}.mov", self.films.name(recipe, *size)));
        }
        needed.extend(self.stock(&self.first()).names.iter().map(|name| format!("{name}.mov")));
        needed
    }
}
