//! One picture as a card: covering the window, pulled by a hand, at the edge, on the pile, or on its way between them.

use std::sync::Arc;

use freshcoat_kit::Recipe;
use freshcoat_render::{Card, Plate, Print};
use freshcoat_ui::{Follow, Motion, motion::smoothstep};

use super::{prints::Prints, words::Words};
use crate::Verdict;

/// The window in points, and how large things are in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub width: f32,
    pub height: f32,
    pub unit: f32,
    /// The drums lie over its left side: then nothing looks in at the right, and the pile is up there.
    pub has_drums: bool,
}

impl Room {
    pub fn new(width: f32, height: f32) -> Self {
        let (width, height) = (width.max(1.0), height.max(1.0));
        Self { width, height, unit: (width / 1440.0).min(height / 900.0).clamp(0.72, 1.3), has_drums: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    Window,
    /// Beside the window at the right, where the next one looks in.
    Edge,
    /// Thrown out to the left.
    Out,
    /// 0 is the uppermost.
    Pile(usize),
}

/// At 1440 × 900 points: how far their middles are from the left and from the lower edge, and how they are turned.
const PILE: [([f32; 2], f32); 3] = [([164.0, 101.0], -0.03), ([151.0, 100.0], 0.09), ([139.0, 87.0], -0.13)];
const PILED: [f32; 2] = [140.0, 88.0];
/// The place around it: from the left, from the lower edge, wide, high.
const PILE_BOX: [f32; 4] = [52.0, 156.0, 190.0, 122.0];
pub const SHOWN: usize = PILE.len();
/// How much of the next one shows, and its height of the window's.
const LOOKS_IN: f32 = 34.0;
const LEANS_IN: f32 = 26.0;
const EDGE_HIGH: f32 = 0.778;

const fn spring(response: f32, damping: f32) -> Motion {
    Motion::Spring { response, damping }
}
/// Across, down, wide, high, turned: not all of them alike, so it flies in a bow.
const FLIES: [Motion; 5] = [spring(0.56, 0.86), spring(0.5, 0.82), spring(0.44, 0.94), spring(0.44, 0.94), spring(0.66, 0.7)];
const LEAVES: [Motion; 5] = [spring(0.62, 1.0); 5];
/// Nothing may be seen at the edges once it covers the window.
const COVERS: [Motion; 5] = [spring(0.42, 1.0); 5];
const FADES: Motion = Motion::Ease(0.24);

/// Its middle in shares of the window, its size in shares of the height, its turn.
pub type Spot = [f32; 5];

pub fn spot(home: Home, leans: f32, room: Room) -> Spot {
    let whole = room.width / room.height;
    match home {
        Home::Window => [0.5, 0.5, whole, 1.0, 0.0],
        Home::Edge => {
            let wide = whole * EDGE_HIGH;
            let shows = if room.has_drums { -20.0 } else { LOOKS_IN + LEANS_IN * leans } * room.unit / room.height;
            [1.0 + (wide / 2.0 - shows) / whole, 0.489, wide, EDGE_HIGH, 0.0]
        }
        Home::Out => [-0.72, 0.6, whole * 0.85, 0.85, -0.42],
        Home::Pile(rank) => {
            let ([left, up], turn) = PILE[rank.min(SHOWN - 1)];
            let unit = room.unit;
            let [wide, high] = PILED.map(|side| side * unit / room.height);
            let [x, y, ..] = pile_place(room);
            [(x + (left - PILE_BOX[0]) * unit) / room.width, (y + (PILE_BOX[1] - up) * unit) / room.height, wide, high, turn]
        }
    }
}

/// Left, top, width, height in points.
pub type Place = [f32; 4];

/// Where the pile lies, with room around it for a pointer.
pub fn pile_place(room: Room) -> Place {
    let [left, up, wide, high] = PILE_BOX.map(|at| at * room.unit);
    if room.has_drums { [room.width - 246.0 * room.unit, 92.0 * room.unit, wide, high] } else { [left, room.height - up, wide, high] }
}

/// Where the next one looks in.
pub fn edge_place(room: Room) -> Place {
    let wide = 38.0 * room.unit;
    [room.width - wide, room.height * 0.1, wide, room.height * EDGE_HIGH]
}

/// Pulled so many points off its place it is lifted, and leans the way it goes.
pub fn pulled(by: [f32; 2], room: Room) -> Spot {
    let [across, down] = [by[0] / room.width, by[1] / room.height];
    let size = 1.0 - 0.15 * smoothstep(0.0, 0.26, across.abs());
    let lift = 0.03 * smoothstep(0.0, 0.3, across.abs());
    let turn = (across * 0.58).clamp(-0.36, 0.36);
    [0.5 + across, 0.5 + down * 0.3 - lift, room.width / room.height * size, size, turn]
}

/// What a leaf shows. Something finer, or another picture, comes in over what was there.
struct Face {
    layers: Vec<(Arc<Plate>, f32)>,
    of: Arc<Recipe>,
}

impl Face {
    fn put(&mut self, plate: Arc<Plate>) {
        if self.layers.last().is_none_or(|(there, _)| *there != plate) {
            let shown = if self.layers.is_empty() { 1.0 } else { 0.0 };
            self.layers.push((plate, shown));
        }
    }

    fn step(&mut self, dt: f32) {
        self.layers.iter_mut().for_each(|(_, shown)| *shown = (*shown + dt / 0.26).min(1.0));
        if let Some(covers) = self.layers.iter().rposition(|(_, shown)| *shown >= 1.0) {
            self.layers.drain(..covers);
        }
    }

    fn is_moving(&self) -> bool {
        self.layers.iter().any(|(_, shown)| *shown < 1.0)
    }
}

pub struct Leaf {
    pub recipe: Arc<Recipe>,
    pub home: Home,
    /// As the library has it.
    pub kept: Option<String>,
    spot: [Follow; 5],
    face: Face,
    /// How much of it is the small print instead of the large one.
    small: Follow,
    pub shown: Follow,
    said: Option<(Verdict, Follow)>,
    is_held: bool,
    /// How far the pointer has lifted it.
    pub over: f32,
}

impl Leaf {
    pub fn at(recipe: &Arc<Recipe>, home: Home, room: Room) -> Self {
        let spot = spot(home, 0.0, room).map(|at| Follow::new(at, COVERS[0]));
        let small = Follow::new(f32::from(matches!(home, Home::Pile(_))), FADES);
        let face = Face { layers: Vec::new(), of: recipe.clone() };
        let shown = Follow::new(1.0, FADES);
        Self { recipe: recipe.clone(), home, kept: None, spot, face, small, shown, said: None, is_held: false, over: 0.0 }
    }

    /// Comes in where it is.
    pub fn fading(mut self) -> Self {
        self.shown.snap(0.0);
        self.shown.to(1.0);
        self
    }

    /// Sets out to its home from there.
    pub fn starts(&mut self, spot: Spot) {
        for (follow, at) in self.spot.iter_mut().zip(spot) {
            follow.snap(at);
        }
    }

    pub fn is_home(&self) -> bool {
        !self.is_held && !self.spot.iter().any(Follow::is_moving)
    }

    /// How far it is off its place in the window, in points.
    pub fn off(&self, room: Room) -> f32 {
        (self.spot[0].at() - 0.5) * room.width
    }

    /// Of the window's height.
    pub fn high(&self) -> f32 {
        self.spot[3].at()
    }

    pub fn hold(&mut self, by: [f32; 2], room: Room) {
        self.is_held = true;
        for (follow, at) in self.spot.iter_mut().zip(pulled(by, room)) {
            follow.snap(at);
        }
    }

    /// It goes on to its home, as fast as the hand was.
    pub fn let_go(&mut self, speed: f32, room: Room) {
        self.is_held = false;
        self.spot[0].push(speed / room.width);
    }

    pub fn send(&mut self, home: Home, says: Option<Verdict>) {
        (self.home, self.is_held) = (home, false);
        self.said = says.map(|verdict| {
            let at = self.said.filter(|(there, _)| *there == verdict).map_or(0.0, |(_, seen)| seen.at());
            let mut seen = Follow::new(at, Motion::EaseOut(0.14));
            seen.to(1.0);
            (verdict, seen)
        });
    }

    pub fn step(&mut self, leans: f32, prints: &Prints, room: Room, dt: f32) {
        // A picture that was swapped for another one stays until that is drawn as finely.
        let is_same = self.face.of == self.recipe;
        if (is_same || self.face.layers.is_empty() || prints.is_ready(&self.recipe))
            && let Some(plate) = prints.best(&self.recipe)
        {
            self.face.of = self.recipe.clone();
            self.face.put(plate);
        }
        self.face.step(dt);
        let motions = match self.home {
            Home::Window | Home::Edge => COVERS,
            Home::Out => LEAVES,
            Home::Pile(_) => FLIES,
        };
        if !self.is_held {
            for ((follow, to), motion) in self.spot.iter_mut().zip(spot(self.home, leans, room)).zip(motions) {
                follow.to_with(to, motion);
                follow.step(dt);
            }
            if self.home == Home::Window {
                let across = (self.spot[0].at() - 0.5).abs();
                self.said = self.said.map(|(verdict, mut seen)| {
                    seen.snap(says(across).min(seen.at()));
                    (verdict, seen)
                });
            }
        } else {
            let across = self.spot[0].at() - 0.5;
            let verdict = if across > 0.0 { Verdict::Keep } else { Verdict::NotThis };
            self.said = Some((verdict, Follow::new(says(across.abs()), FADES)));
        }
        if let Some((_, seen)) = &mut self.said {
            seen.step(dt);
        }
        self.small.to(f32::from(matches!(self.home, Home::Pile(_)) && self.high() < 0.5));
        self.small.step(dt);
        self.shown.step(dt);
    }

    pub fn is_moving(&self) -> bool {
        let follows = self.spot.iter().chain([&self.small, &self.shown]).chain(self.said.as_ref().map(|(_, seen)| seen));
        self.face.is_moving() || follows.into_iter().any(Follow::is_moving)
    }

    pub fn cards(&self, prints: &Prints, words: &Words, room: Room, cards: &mut Vec<Card>) {
        let [x, y, wide, high, turn] = self.spot.each_ref().map(Follow::at);
        let shown = self.shown.at();
        if shown <= 0.0 || x + wide * room.height / room.width < 0.0 {
            return;
        }
        let share = room.unit / room.height;
        // 0 while it covers the window, 1 as soon as it is off its edges.
        let off = ((1.0 - high) / 0.08).max((x - 0.5).abs() / 0.03).clamp(0.0, 1.0);
        let piled = smoothstep(0.3, 0.14, high);
        let grown = 1.0 + 0.05 * self.over;
        let shadow = 0.55 * off;
        let said = self.said.map(|(verdict, seen)| (verdict, seen.at() * smoothstep(0.24, 0.5, high)));
        // A word has to stand out from a pale picture.
        let dims = said.map_or(0.0, |(_, seen)| seen) * smoothstep(0.25, 0.7, prints.light(&self.recipe)) * 0.45;
        let card = |plate: &Arc<Plate>, seen: f32, shadow: f32| Card {
            turn: turn * (1.0 - 0.3 * self.over),
            radius: off * (24.0 - 14.0 * piled) * share,
            rim: off * (0.7 + 1.3 * piled) * share,
            shadow: shadow * shown,
            light: 1.0 - dims,
            shown: seen * shown,
            ..Card::new(Print::Plate(plate.clone()), [x, y], [wide.max(0.0) * grown, high.max(0.0) * grown])
        };
        let small = prints.small(&self.recipe).filter(|_| self.small.at() > 0.0);
        if small.is_none() || self.small.at() < 1.0 {
            let layers = self.face.layers.iter().enumerate();
            cards.extend(layers.map(|(index, (plate, seen))| card(plate, *seen, if index == 0 { shadow } else { 0.0 })));
        }
        if let Some(small) = small {
            let is_alone = self.small.at() >= 1.0 || self.face.layers.is_empty();
            cards.push(card(&small, self.small.at(), if is_alone { shadow } else { 0.0 }));
        }
        if let Some((verdict, seen)) = said.filter(|(_, seen)| *seen > 0.0) {
            cards.extend(words.card(verdict, seen * shown, [x, y, wide, high, turn], room));
        }
    }
}

/// How much of a word is there when its picture is pulled across so far.
fn says(across: f32) -> f32 {
    smoothstep(0.025, 0.15, across)
}
