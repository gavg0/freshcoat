//! The list of films to make: the pictures that are up first, then the ones drawn ahead, one at a time.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use freshcoat_kit::{PixelSize, Recipe};
use freshcoat_motion::FilmError;
use freshcoat_render::Cancel;

use crate::{Rest, later::Running};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Job {
    /// The loop's, without `.mov`.
    pub name: String,
    pub recipe: Recipe,
    pub size: PixelSize,
}

pub(crate) struct Run {
    pub name: String,
    pub cancel: Cancel,
    pub progress: f32,
    pub began: f64,
    pub _task: Running,
}

struct Failure {
    text: String,
    is_disk_full: bool,
    times: u32,
    at: f64,
}

#[derive(Default)]
pub(crate) struct Studio {
    jobs: Vec<(Job, f64)>,
    pub running: Option<Run>,
    failures: HashMap<String, Failure>,
    /// Loops that were broken and made again. Only once.
    pub remade: HashSet<String>,
    /// Files the extension couldn't play.
    pub unplayable: HashSet<PathBuf>,
    pub checking: Option<Running>,
    rests_until: f64,
    /// Why nothing on the list is made for the moment.
    pub rest: Option<Rest>,
}

impl Studio {
    /// A picture that is changed again at once doesn't start a film.
    const CALM: f64 = 5.0;
    /// While a film is made, for heat and Low Power Mode.
    const LOOKS: f64 = 10.0;
    const COOLS_DOWN: f64 = 300.0;
    const RETRY: f64 = 600.0;
    const TRIES: u32 = 3;

    /// Replaces the list, the most important first. What is being filmed and isn't on it any more is stopped.
    pub fn wants(&mut self, jobs: Vec<Job>, now: f64) {
        let since = |name: &str| self.jobs.iter().find(|(known, _)| known.name == name).map_or(now, |(_, since)| *since);
        let mut next: Vec<(Job, f64)> = Vec::new();
        for job in jobs {
            if next.iter().all(|(known, _)| known.name != job.name) {
                let since = since(&job.name);
                next.push((job, since));
            }
        }
        self.jobs = next;
        if let Some(running) = self.running.as_ref().filter(|running| self.jobs.iter().all(|(job, _)| job.name != running.name)) {
            running.cancel.cancel();
        }
    }

    /// The film to start now, and in how many seconds to ask again.
    pub fn next(&mut self, now: f64, rest: Option<Rest>) -> (Option<Job>, Option<f64>) {
        self.rest = rest;
        if self.jobs.is_empty() {
            return (None, None);
        }
        if let Some(rest) = rest {
            if let Some(running) = &self.running {
                running.cancel.cancel();
            }
            // Films would keep it warm, or be started and stopped every minute.
            if rest == Rest::Hot {
                self.rests_until = now + Self::COOLS_DOWN;
            }
            return (None, Some(60.0));
        }
        if self.running.is_some() {
            return (None, Some(Self::LOOKS));
        }
        if now < self.rests_until {
            return (None, Some(self.rests_until - now));
        }
        let wait = |(job, since): &(Job, f64)| {
            let calm = since + Self::CALM;
            match self.failures.get(&job.name) {
                Some(failure) if failure.times >= Self::TRIES => None,
                Some(failure) => Some((failure.at + Self::RETRY).max(calm) - now),
                None => Some(calm - now),
            }
        };
        let waits: Vec<Option<f64>> = self.jobs.iter().map(wait).collect();
        if let Some(index) = waits.iter().position(|wait| wait.is_some_and(|wait| wait <= 0.0)) {
            return (Some(self.jobs[index].0.clone()), Some(Self::LOOKS));
        }
        (None, waits.into_iter().flatten().min_by(f64::total_cmp))
    }

    pub fn failed(&mut self, name: &str, error: &FilmError, now: f64) {
        let times = self.failures.get(name).map_or(0, |failure| failure.times);
        // Space comes back; a picture that can't be filmed doesn't change.
        let is_disk_full = *error == FilmError::DiskFull;
        let times = if is_disk_full { times } else { times + 1 };
        // macOS's own words and numbers are in the log.
        let text = if let FilmError::Failed(_) = error { "Freshcoat couldn't film it.".to_owned() } else { error.to_string() };
        self.failures.insert(name.to_owned(), Failure { text, is_disk_full, times, at: now });
    }

    pub fn succeeded(&mut self, name: &str) {
        self.failures.remove(name);
    }

    pub fn failure(&self, name: &str) -> Option<&str> {
        self.failures.get(name).map(|failure| failure.text.as_str())
    }

    pub fn gave_up(&self, name: &str) -> bool {
        self.failures.get(name).is_some_and(|failure| failure.times >= Self::TRIES)
    }

    pub fn lacks_space(&self, name: &str) -> bool {
        self.failures.get(name).is_some_and(|failure| failure.is_disk_full)
    }

    /// Somebody asked for new tries.
    pub fn forgives(&mut self) {
        self.failures.clear();
        self.remade.clear();
        self.unplayable.clear();
    }

    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.jobs.iter().map(|(job, _)| &job.name).chain(self.running.as_ref().map(|running| &running.name))
    }
}
