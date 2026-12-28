//! What one step is, and the way back through them.

use std::time::Instant;

use freshcoat_kit::Recipe;

use super::{Selection, StudioEditor};

/// What undo brings back.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Step {
    pub recipe: Recipe,
    pub name: String,
    pub selection: Selection,
}

/// The drag or the typing that is one step so far.
pub(super) struct Run {
    pub key: String,
    pub before: Step,
    /// What could be done again, and when something was changed last, before it.
    future: Vec<Step>,
    changed: Option<Instant>,
}

impl StudioEditor {
    pub(super) fn step(&self) -> Step {
        Step { recipe: self.recipe.clone(), name: self.name.clone(), selection: self.selection }
    }

    /// One step.
    pub fn change(&mut self, edit: impl FnOnce(&mut Recipe)) {
        self.commit(None, |own| edit(&mut own.recipe));
    }

    /// All changes with the same key until `rest()` are one step: a drag, a word.
    pub fn drag(&mut self, key: &str, edit: impl FnOnce(&mut Recipe)) {
        self.commit(Some(key), |own| edit(&mut own.recipe));
    }

    /// The hand is off: the next change is a new step, even with the same key.
    pub fn rest(&mut self) {
        if let Some(run) = self.run.take()
            && run.before != self.step()
        {
            self.push(run.before);
        }
        self.size_before = None;
        self.settle();
    }

    pub(super) fn commit(&mut self, key: Option<&str>, apply: impl FnOnce(&mut Self)) {
        if self.is_deaf && key.is_some() {
            return;
        }
        if self.run.as_ref().is_some_and(|run| Some(run.key.as_str()) != key) {
            self.rest();
        }
        let before = self.step();
        apply(self);
        if self.selection != Selection::Base && self.layer().is_none() {
            let other = self.recipe.layers.iter().rfind(|layer| layer.text.is_none());
            self.selection = other.map_or(Selection::Base, |layer| Selection::Layer(layer.id));
        }
        self.ghost = None;
        if before == self.step() {
            return;
        }
        let changed = self.changed.replace(Instant::now());
        match key {
            Some(key) if self.run.is_none() => {
                let future = std::mem::take(&mut self.future);
                self.run = Some(Run { key: key.to_owned(), before, future, changed });
                self.runs += 1;
            }
            Some(_) => {}
            None => self.push(before),
        }
        self.settle();
    }

    fn push(&mut self, step: Step) {
        self.past.push(step);
        let extra = self.past.len().saturating_sub(Self::LIMIT);
        self.past.drain(..extra);
        self.future.clear();
    }

    fn settle(&mut self) {
        if self.run.is_none() && self.settled != self.recipe {
            self.settled = self.recipe.clone();
        }
    }

    /// Escape in the middle of a drag: everything is as it was before it, and no step remembers it. A run from before `since`,
    /// a word or a nudge, is none of it. False when nothing was changed. Until `hear()` the drag may say what it likes.
    pub fn let_go(&mut self, since: usize) -> bool {
        self.is_deaf = true;
        let Some(Run { before, future, changed, .. }) = self.run.take_if(|_| self.runs > since) else { return false };
        self.restore(before);
        (self.future, self.changed) = (future, changed);
        self.size_before = None;
        true
    }

    /// The mouse is off: the next drag counts again.
    pub fn hear(&mut self) {
        self.is_deaf = false;
    }

    /// Goes up with every drag and every word that begins.
    pub fn runs(&self) -> usize {
        self.runs
    }

    // Undo

    pub fn undo(&mut self) {
        self.rest();
        if let Some(last) = self.past.pop() {
            self.future.push(self.step());
            self.restore(last);
        }
    }

    pub fn redo(&mut self) {
        self.rest();
        if let Some(next) = self.future.pop() {
            self.past.push(self.step());
            self.restore(next);
        }
    }

    fn restore(&mut self, step: Step) {
        self.changed = Some(Instant::now());
        Step { recipe: self.recipe, name: self.name, selection: self.selection } = step;
        if self.layer().is_none() {
            self.selection = Selection::Base;
        }
        self.ghost = None;
        self.settle();
    }
}
