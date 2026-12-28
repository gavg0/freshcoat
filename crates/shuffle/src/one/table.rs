//! Everything that lies in the window: the picture that is there, the next one under it and at the edge, the pile, and what flies.

use std::sync::Arc;

use freshcoat_kit::Recipe;
use freshcoat_render::{Card, Print};
use freshcoat_ui::{Follow, Motion};

use super::{
    leaf::{Home, Leaf, Room, SHOWN, spot},
    prints::Prints,
    words::Words,
};
use crate::Verdict;

const LOOKS_IN: Motion = Motion::Spring { response: 0.5, damping: 0.8 };

pub struct Table {
    /// These cover the window or are about to. The last one is the picture that is there.
    stack: Vec<Leaf>,
    /// On their way out of it.
    leaving: Vec<Leaf>,
    /// The last one kept lies on top.
    pile: Vec<Leaf>,
    next: Option<Arc<Recipe>>,
    /// How far the next one looks in at the edge, and how far the pointer has drawn it out.
    looks: Follow,
    leans: Follow,
    room: Room,
}

impl Table {
    pub fn new() -> Self {
        Self {
            stack: Vec::new(),
            leaving: Vec::new(),
            pile: Vec::new(),
            next: None,
            looks: Follow::new(0.0, LOOKS_IN),
            leans: Follow::new(0.0, freshcoat_ui::SNAPPY),
            room: Room::new(1440.0, 900.0),
        }
    }

    /// What should be there. Without a word said about it another picture comes in over the one before, right where it is.
    pub fn show(&mut self, now: &Arc<Recipe>, next: Option<&Arc<Recipe>>, kept: &[(String, Arc<Recipe>)], room: Room) {
        self.room = room;
        match self.stack.last_mut() {
            Some(top) if top.recipe != *now => top.recipe = now.clone(),
            Some(_) => {}
            None => self.stack.push(Leaf::at(now, Home::Window, room)),
        }
        self.next = next.cloned();
        let is_first = self.pile.is_empty();
        for (id, recipe) in &kept[kept.len().saturating_sub(SHOWN)..] {
            match self.pile.iter_mut().find(|leaf| leaf.kept.as_ref() == Some(id)) {
                Some(leaf) => {
                    leaf.recipe.clone_from(recipe);
                    leaf.shown.to(1.0);
                }
                None => {
                    let mut leaf = Leaf::at(recipe, Home::Pile(0), room);
                    leaf.kept = Some(id.clone());
                    self.pile.push(if is_first { leaf } else { leaf.fading() });
                }
            }
        }
        let order = |leaf: &Leaf| kept.iter().position(|(id, _)| leaf.kept.as_ref() == Some(id));
        self.pile.iter_mut().filter(|leaf| order(leaf).is_none()).for_each(|leaf| leaf.shown.to(0.0));
        self.pile.sort_by_key(|leaf| order(leaf).unwrap_or(0));
        for index in 0..self.pile.len() {
            let rank = self.pile[index + 1..].iter().filter(|leaf| leaf.shown.target() > 0.0).count();
            self.pile[index].home = Home::Pile(rank);
        }
    }

    pub fn top(&self) -> Option<&Leaf> {
        self.stack.last()
    }

    pub fn hold(&mut self, by: [f32; 2]) {
        let room = self.room;
        if let Some(top) = self.stack.last_mut() {
            top.hold(by, room);
        }
    }

    /// It goes back to its place.
    pub fn let_go(&mut self, speed: f32) {
        let room = self.room;
        if let Some(top) = self.stack.last_mut() {
            top.let_go(speed, room);
        }
    }

    /// The picture that is there goes where `verdict` sends it, and `next` is there. `kept` is what the library calls it.
    pub fn send(&mut self, verdict: Verdict, next: &Arc<Recipe>, kept: Option<String>, speed: f32) {
        let room = self.room;
        if verdict == Verdict::Next {
            let mut leaf = Leaf::at(next, Home::Window, room);
            leaf.starts(spot(Home::Edge, self.leans.at(), room));
            self.stack.push(leaf);
        } else {
            let mut leaf = self.stack.pop().unwrap_or_else(|| Leaf::at(next, Home::Window, room));
            leaf.let_go(speed, room);
            if verdict == Verdict::Keep {
                leaf.send(Home::Pile(0), Some(verdict));
                leaf.kept = kept;
                self.pile.retain(|there| there.kept != leaf.kept);
                self.pile.push(leaf);
            } else {
                leaf.send(Home::Out, Some(verdict));
                self.leaving.push(leaf);
            }
            self.stack = vec![Leaf::at(next, Home::Window, room)];
        }
        self.looks.snap(0.0);
    }

    /// The last one comes back from where `verdict` had sent it. `kept` is what the library called it.
    pub fn bring_back(&mut self, verdict: Verdict, recipe: &Arc<Recipe>, kept: Option<&String>) {
        let room = self.room;
        let is_it = |leaf: &Leaf| leaf.recipe == *recipe;
        let there = match verdict {
            Verdict::Next => {
                if let Some(mut top) = self.stack.pop() {
                    top.send(Home::Edge, None);
                    self.leaving.push(top);
                }
                self.stack = vec![Leaf::at(recipe, Home::Window, room)];
                self.looks.snap(0.0);
                return;
            }
            Verdict::Turned => return,
            Verdict::Keep => self.pile.iter().rposition(|leaf| kept.is_some() && leaf.kept.as_ref() == kept).map(|at| self.pile.remove(at)),
            Verdict::NotThis => self.leaving.iter().rposition(is_it).map(|at| self.leaving.remove(at)),
        };
        let from = if verdict == Verdict::Keep { Home::Pile(0) } else { Home::Out };
        let mut leaf = there.unwrap_or_else(|| Leaf::at(recipe, from, room));
        leaf.recipe = recipe.clone();
        leaf.send(Home::Window, None);
        (leaf.kept, leaf.over) = (None, 0.0);
        self.stack.push(leaf);
        self.looks.snap(0.0);
    }

    /// `over` says whether the pointer is on the pile and on the picture at the edge.
    pub fn step(&mut self, over: [bool; 2], prints: &Prints, dt: f32) {
        let room = self.room;
        self.leans.to(f32::from(over[1]));
        self.leans.step(dt);
        let leans = self.leans.at();
        for leaf in self.stack.iter_mut().chain(&mut self.leaving).chain(&mut self.pile) {
            leaf.step(leans, prints, room, dt);
        }
        // The lowest one goes as soon as what covers it is there.
        if self.pile.len() > SHOWN && self.pile.iter().all(Leaf::is_home) {
            let much = self.pile.len() - SHOWN;
            self.pile[..much].iter_mut().for_each(|leaf| leaf.shown.to(0.0));
        }
        let last = self.pile.len();
        for (index, leaf) in self.pile.iter_mut().enumerate() {
            let to = f32::from(over[0] && index + 1 == last);
            leaf.over += (to - leaf.over) * (1.0 - (-dt * 16.0).exp());
        }
        self.leaving.retain(|leaf| !leaf.is_home());
        self.pile.retain(|leaf| leaf.shown.target() > 0.0 || leaf.shown.is_moving());
        if let Some(covers) = self.stack.iter().rposition(|leaf| leaf.is_home() && leaf.home == Home::Window && leaf.shown.at() >= 1.0) {
            self.stack.drain(..covers);
        }
        let is_calm = !room.has_drums && self.is_calm() && !self.leaving.iter().any(|leaf| leaf.home == Home::Edge);
        self.looks.to(f32::from(is_calm && self.next.is_some()));
        self.looks.step(dt);
        if let Some(top) = self.stack.last().filter(|_| self.looks.at() > 0.0) {
            let left = 1.0 - (top.off(room).abs() / (0.05 * room.width)).min(1.0);
            if left < self.looks.at() {
                self.looks.snap(left);
            }
        }
    }

    /// One picture covers the window, and nobody pulls it.
    pub fn is_calm(&self) -> bool {
        self.stack.len() == 1 && self.stack[0].is_home()
    }

    /// How far a hand has pulled the picture that is there, or how far it is off its place while it comes back, in points.
    pub fn off(&self) -> f32 {
        self.top().map_or(0.0, |top| top.off(self.room))
    }

    pub fn is_moving(&self, over: [bool; 2]) -> bool {
        let lifts = self.pile.last().is_some_and(|leaf| (leaf.over - f32::from(over[0])).abs() > 0.004);
        let mut leaves = self.stack.iter().chain(&self.leaving).chain(&self.pile);
        lifts || self.looks.is_moving() || self.leans.is_moving() || leaves.any(Leaf::is_moving)
    }

    /// The pictures that have to fill the window, and those that only are small now.
    pub fn wants(&self) -> (Vec<Arc<Recipe>>, Vec<Arc<Recipe>>) {
        let on_top = self.stack.iter().rev().map(|leaf| leaf.recipe.clone());
        let large = on_top.chain(self.leaving.iter().map(|leaf| leaf.recipe.clone())).collect();
        (large, self.pile.iter().map(|leaf| leaf.recipe.clone()).collect())
    }

    pub fn cards(&self, prints: &Prints, words: &Words) -> Vec<Card> {
        let (room, mut cards) = (self.room, Vec::new());
        // Pulled aside, the picture lies on the next one.
        let is_open = self.stack.len() < 2 && self.stack.first().is_none_or(|leaf| !leaf.is_home());
        if let Some(next) = self.next.as_ref().filter(|_| is_open)
            && let Some(plate) = prints.best(next)
        {
            cards.push(Card::new(Print::Plate(plate), [0.5; 2], [room.width / room.height, 1.0]));
        }
        self.stack.iter().for_each(|leaf| leaf.cards(prints, words, room, &mut cards));
        if let Some(next) = self.next.as_ref().filter(|_| self.looks.at() > 0.0)
            && let Some(plate) = prints.best(next)
        {
            let [x, y, wide, high, _] = spot(Home::Edge, self.leans.at(), room);
            let hidden = (1.0 - self.looks.at()) * 60.0 * room.unit / room.width;
            let card = Card::new(Print::Plate(plate), [x + hidden, y], [wide, high]);
            cards.push(Card { radius: 22.0 * room.unit / room.height, rim: 0.7 * room.unit / room.height, shadow: 0.55, ..card });
        }
        self.pile.iter().for_each(|leaf| leaf.cards(prints, words, room, &mut cards));
        self.leaving.iter().for_each(|leaf| leaf.cards(prints, words, room, &mut cards));
        cards
    }
}
