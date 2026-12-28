//! The loops of everything the running collections show, so none of their pictures has to wait for its own.

use std::collections::HashSet;

use freshcoat_kit::{PixelSize, Recipe};
use freshcoat_motion::Movement;

use super::{Inner, studio::Job};

/// How the loops are made and kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilmSetup {
    /// For every picture of the collections that run, not only for the next one.
    pub whole_collections: bool,
    /// What they may take on disk, in bytes. The ones not used the longest go first.
    pub room: u64,
    pub only_plugged_in: bool,
}

impl Default for FilmSetup {
    fn default() -> Self {
        Self { whole_collections: false, room: Self::GIGABYTE, only_plugged_in: false }
    }
}

impl FilmSetup {
    /// As Finder counts.
    pub const GIGABYTE: u64 = 1_000_000_000;
}

/// How far the loops of the running collections are. Nothing while only the next one is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ahead {
    pub ready: usize,
    pub all: usize,
    /// Why the others aren't made. None while they are.
    pub limit: Option<Limit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// All that fit into the room there is are made.
    Room,
    /// The disk is nearly full.
    Disk,
}

/// What `Inner::stock` finds.
#[derive(Default)]
pub(super) struct Stock {
    /// Still to be made, what comes soonest first.
    pub jobs: Vec<Job>,
    /// Loops that have their place, made or not, without `.mov`.
    pub names: HashSet<String>,
    pub ahead: Ahead,
}

impl Inner {
    pub(super) fn set_films(&self, setup: FilmSetup) {
        if self.setup.replace(setup) == setup {
            return;
        }
        self.log.say(format!("films: {setup:?}"));
        self.trim_films();
        self.soon();
    }

    /// Goes through the collections and takes as much as there is room for. The loops of `first` have their place in any case.
    pub(super) fn stock(&self, first: &[String]) -> Stock {
        let (setup, mut stock) = (self.setup.get(), Stock::default());
        if !setup.whole_collections || !self.is_active() {
            return stock;
        }
        let moves = |(recipe, _): &&(Recipe, PixelSize)| Movement::of(recipe, &self.folder) == Movement::Drawn;
        let weight = |recipe: &Recipe, size| self.films.ready(recipe, size).map(|film| self.films.weigh(&film));
        let (known, studio, mut used, mut is_full) = (self.known.borrow(), self.studio.borrow(), 0, false);
        for (recipe, size) in first.iter().filter_map(|name| known.get(name)).filter(moves) {
            if stock.names.insert(self.films.name(recipe, *size)) {
                used += weight(recipe, *size).unwrap_or_else(|| self.films.guess(*size));
            }
        }
        let (coming, mut seen) = (self.coming.borrow(), HashSet::new());
        for (recipe, size) in coming.iter().filter(moves) {
            let name = self.films.name(recipe, *size);
            if !seen.insert(name.clone()) {
                continue;
            }
            let (made, guess) = (weight(recipe, *size), self.films.guess(*size));
            if made.is_none() && studio.gave_up(&name) {
                continue;
            }
            stock.ahead.all += 1;
            stock.ahead.ready += usize::from(made.is_some());
            if stock.names.contains(&name) {
                continue;
            }
            // Nobody knows before what a loop takes. One that took more than was thought still has its place: thrown out again
            // it would be made over and over.
            let fits = made.map_or(used + guess <= setup.room, |made| used + made <= setup.room + guess);
            if !fits {
                is_full = true;
                continue;
            }
            used += made.unwrap_or(guess);
            stock.names.insert(name.clone());
            if made.is_none() {
                stock.jobs.push(Job { name, recipe: recipe.clone(), size: *size });
            }
        }
        // Most turn out smaller than thought, so there may be room once these are made.
        stock.ahead.limit = match stock.jobs.first() {
            None => is_full.then_some(Limit::Room),
            Some(job) => (studio.running.is_none() && studio.lacks_space(&job.name)).then_some(Limit::Disk),
        };
        stock
    }
}
