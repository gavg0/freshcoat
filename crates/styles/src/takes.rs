//! Pictures on their way from the wall into the collection, and out of it again.

use freshcoat_kit::{PictureID, Style};
use gpui::{Context, Pixels, Point};

use crate::{
    fly::{Flight, To},
    keeping::{Wanted, name_for},
    page::StylesPage,
    roll::At,
};

/// A pull across the wall: every picture on the way is taken, or taken out again.
pub(crate) struct Pull {
    takes: bool,
    last: Option<At>,
    from: Point<Pixels>,
}

impl StylesPage {
    pub(crate) fn is_taken(&self, at: At) -> bool {
        self.roll.tile(at).is_some_and(|tile| self.keeping.taken(tile.id, &tile.recipe).is_some())
    }

    fn name_of_new(&self) -> String {
        let picked: Vec<&Style> = self.strips.picked.iter().filter_map(|key| Some(&*self.strips.get(*key)?.style)).collect();
        name_for(&picked)
    }

    /// Puts pictures of the wall into the collection. Each flies there from its tile, one after the other.
    pub(crate) fn take(&mut self, all: &[At], cx: &mut Context<Self>) {
        let new = all.iter().filter(|at| !self.is_taken(**at)).filter_map(|at| self.roll.tile(*at));
        let wanted: Vec<Wanted> =
            new.map(|tile| Wanted { tile: tile.id, name: tile.name.to_string(), recipe: tile.recipe.clone() }).collect();
        let (name, model) = (self.name_of_new(), self.model.clone());
        let added = self.keeping.add(&wanted, &name, &model, cx);
        for (order, (tile, id)) in added.into_iter().enumerate() {
            let Some(at) = self.roll.find(tile) else { continue };
            let (from, recipe) = (self.on_screen(at), self.roll.batches[at.0].tiles[at.1].recipe.clone());
            self.flights.push(Flight::new(recipe, from, To::Thumb(id), order as u64));
        }
        cx.notify();
    }

    pub(crate) fn take_out(&mut self, ids: &[PictureID], cx: &mut Context<Self>) {
        let model = self.model.clone();
        self.keeping.take_out(ids, &model, cx);
        self.flights.retain(|flight| !matches!(&flight.to, To::Thumb(id) if ids.contains(id)));
        cx.notify();
    }

    /// In when it is out, out when it is in.
    pub(crate) fn turn(&mut self, at: At, cx: &mut Context<Self>) {
        let id = self.roll.tile(at).and_then(|tile| self.keeping.taken(tile.id, &tile.recipe)).cloned();
        match id {
            Some(id) => self.take_out(&[id], cx),
            None => self.take(&[at], cx),
        }
    }

    /// Every picture of the last round.
    pub(crate) fn take_all(&mut self, cx: &mut Context<Self>) {
        let Some(last) = self.roll.batches.len().checked_sub(1) else { return };
        let all: Vec<At> = (0..self.roll.batches[last].tiles.len()).map(|tile| (last, tile)).collect();
        self.roll.scroll.go(f64::from(self.roll.top(last, &self.sizes) - crate::sizes::TOP));
        self.take(&all, cx);
    }

    pub(crate) fn has_all(&self) -> bool {
        let last = self.roll.batches.len().checked_sub(1);
        last.is_some_and(|last| (0..self.roll.batches[last].tiles.len()).all(|tile| self.is_taken((last, tile))))
    }

    pub(crate) fn begin_pull(&mut self, from: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(at) = self.tile_at(from) else { return };
        self.model.update(cx, |model, cx| model.begin_pull(cx));
        self.pull = Some(Pull { takes: !self.is_taken(at), last: Some(at), from });
        self.turn(at, cx);
    }

    /// A quick hand is seen every few tiles only: everything on the straight way there counts.
    pub(crate) fn pull_to(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) {
        const STEP: f32 = 24.0;
        let Some(pull) = &mut self.pull else { return };
        let from = std::mem::replace(&mut pull.from, to);
        let way = to - from;
        let steps = (f32::from(way.x).hypot(way.y.into()) / STEP).ceil().max(1.0);
        for step in 1..=steps as usize {
            if let Some(at) = self.tile_at(from + way * (step as f32 / steps)) {
                self.pull_over(at, cx);
            }
        }
    }

    fn pull_over(&mut self, at: At, cx: &mut Context<Self>) {
        let Some(pull) = self.pull.as_mut().filter(|pull| pull.last != Some(at)) else { return };
        pull.last = Some(at);
        let takes = pull.takes;
        if takes != self.is_taken(at) {
            self.turn(at, cx);
        }
    }

    pub(crate) fn end_pull(&mut self, cx: &mut Context<Self>) {
        if self.pull.take().is_some() {
            self.model.update(cx, |model, cx| model.end_pull(cx));
        }
    }
}
