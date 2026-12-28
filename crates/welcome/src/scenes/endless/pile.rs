//! The pictures that were pressed away: each flies from the window onto the pile, into a slot, or back.

use std::sync::Arc;

use freshcoat_kit::Recipe;
use freshcoat_render::{Card, Plate, Print};
use freshcoat_ui::{Follow, Motion, motion::smoothstep};

use crate::words::Scale;

pub const SLOTS: usize = 3;
/// At 1440 × 900 points. Where the last three lie: their middles, how far these are from the right edge, and how they are turned.
const PLACES: [([f32; 2], f32); 3] = [([264.0, 568.0], 0.052), ([153.0, 389.0], 0.148), ([38.0, 240.0], 0.245)];
const AWAY: ([f32; 2], f32) = ([-300.0, 90.0], 0.4);
const LARGE: [f32; 2] = [440.0, 275.0];
const SLOT: [f32; 2] = [132.0, 80.0];
const PITCH: f32 = 144.0;
/// From the lower edge to the slots' tops.
const SLOTS_UP: f32 = 260.0;

const fn spring(response: f32, damping: f32) -> Motion {
    Motion::Spring { response, damping }
}
/// Across, down, wide, high, turned: not all of them alike, so it flies in a bow.
const FLIES: [Motion; 5] = [spring(0.62, 0.84), spring(0.5, 0.8), spring(0.46, 0.92), spring(0.46, 0.92), spring(0.7, 0.68)];
/// Nothing may be seen at the edges once it is there.
const COMES_BACK: [Motion; 5] = [spring(0.42, 1.0); 5];
const PRINTS: Motion = Motion::Ease(0.26);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    Window,
    Pile,
    Slot(usize),
}

pub struct Sheet {
    pub recipe: Arc<Recipe>,
    pub home: Home,
    spot: [Follow; 5],
    /// How much of it is a print that stands still instead of the picture itself.
    print: Follow,
    /// How far the pointer has lifted it.
    over: f32,
}

#[derive(Default)]
pub struct Pile {
    /// The last one that flew off lies on top.
    sheets: Vec<Sheet>,
}

/// Left, top, width, height in points.
pub type Room = [f32; 4];

pub fn slot(index: usize, scale: Scale) -> Room {
    let unit = scale.unit;
    [scale.side() + PITCH * unit * index as f32, scale.height - SLOTS_UP * unit, SLOT[0] * unit, SLOT[1] * unit]
}

fn place(rank: usize, scale: Scale) -> ([f32; 2], [f32; 2], f32) {
    let ([right, down], turn) = PLACES.get(rank).copied().unwrap_or(AWAY);
    let at = [scale.width - right * scale.unit, scale.height / 2.0 + (down - 450.0) * scale.unit];
    (at, LARGE.map(|side| side * scale.unit), turn)
}

/// Its middle in shares of the window, its size in shares of the height, its turn.
fn spot(home: Home, rank: usize, scale: Scale) -> [f32; 5] {
    let (at, size, turn) = match home {
        Home::Window => ([scale.width / 2.0, scale.height / 2.0], [scale.width, scale.height], 0.0),
        Home::Pile => place(rank, scale),
        Home::Slot(index) => {
            let [left, top, wide, high] = slot(index, scale);
            ([left + wide / 2.0, top + high / 2.0], [wide, high], 0.0)
        }
    };
    [at[0] / scale.width, at[1] / scale.height, size[0] / scale.height, size[1] / scale.height, turn]
}

impl Sheet {
    fn step(&mut self, rank: usize, is_top: bool, scale: Scale, dt: f32) {
        let motions = if self.home == Home::Window { COMES_BACK } else { FLIES };
        for ((follow, to), motion) in self.spot.iter_mut().zip(spot(self.home, rank, scale)).zip(motions) {
            follow.to_with(to, motion);
            follow.step(dt);
        }
        // Only one of them moves as the picture does. The others are too small for that, or in too much of a hurry.
        let is_large = self.spot[3].at() > 0.55 && self.home != Home::Window;
        let is_alive = is_top && (is_large || self.home == Home::Window);
        self.print.to(f32::from(!is_alive));
        self.print.step(dt);
    }

    fn is_moving(&self) -> bool {
        self.spot.iter().chain([&self.print]).any(Follow::is_moving)
    }

    fn cards(&self, plate: Arc<Plate>, scale: Scale) -> impl Iterator<Item = Card> + use<> {
        let [x, y, wide, high, turn] = self.spot.each_ref().map(Follow::at);
        let share = scale.unit / scale.height;
        // 0 while it covers the window, 1 as soon as it is off its edges.
        let off = ((1.0 - high) / 0.12).clamp(0.0, 1.0);
        let is_small = high < 0.2;
        let grown = 1.0 + 0.035 * self.over;
        let card = |print: Print, shown: f32| Card {
            turn: turn * (1.0 - 0.25 * self.over),
            radius: off * if is_small { 12.0 } else { 14.0 } * share,
            rim: if matches!(self.home, Home::Slot(_)) { ((0.3 - high) / 0.15).clamp(0.0, 1.0) * 3.0 * share } else { 0.0 },
            shadow: 0.5 * off,
            shown,
            ..Card::new(print, [x, y], [wide.max(0.0) * grown, high.max(0.0) * grown])
        };
        let print = self.print.at();
        let picture = (print < 1.0).then(|| card(Print::Picture(self.recipe.clone()), 1.0));
        let shadow = if picture.is_some() { 0.0 } else { 0.5 * off };
        let plate = (print > 0.0).then(|| Card { shadow, ..card(Print::Plate(plate), print) });
        picture.into_iter().chain(plate)
    }
}

impl Pile {
    /// `recipe` fills the window and flies off to there.
    pub fn throw(&mut self, recipe: Arc<Recipe>, home: Home, scale: Scale) {
        let from = spot(Home::Window, 0, scale);
        let spot = std::array::from_fn(|part| Follow::new(from[part], FLIES[part]));
        self.sheets.push(Sheet { recipe, home, spot, print: Follow::new(0.0, PRINTS), over: 0.0 });
    }

    /// One that lies on the pile or in a slot comes back over the window.
    pub fn fetch(&mut self, index: usize) -> Option<Arc<Recipe>> {
        let is_there = self.there().any(|(there, _)| there == index);
        let mut sheet = is_there.then(|| self.sheets.remove(index))?;
        (sheet.home, sheet.over) = (Home::Window, 0.0);
        let recipe = sheet.recipe.clone();
        self.sheets.push(sheet);
        Some(recipe)
    }

    /// The one on its way back flies off again.
    pub fn send(&mut self, home: Home) -> Option<Arc<Recipe>> {
        let sheet = self.sheets.iter_mut().rfind(|sheet| sheet.home == Home::Window)?;
        sheet.home = home;
        Some(sheet.recipe.clone())
    }

    /// The one that comes back, whether it is there yet or not.
    pub fn coming(&self) -> Option<&Arc<Recipe>> {
        self.sheets.iter().rfind(|sheet| sheet.home == Home::Window).map(|sheet| &sheet.recipe)
    }

    /// One that covers the window by now.
    pub fn landed(&mut self) -> Option<Arc<Recipe>> {
        let is_there = |sheet: &Sheet| sheet.home == Home::Window && !sheet.is_moving();
        self.sheets.iter().position(is_there).map(|index| self.sheets.remove(index).recipe)
    }

    /// Where the sheets are that somebody can fetch, the uppermost last.
    pub fn there(&self) -> impl Iterator<Item = (usize, Home)> + '_ {
        let there = self.sheets.iter().enumerate().map(|(index, sheet)| (index, sheet.home));
        there.filter(|(index, home)| *home != Home::Window && (*home != Home::Pile || self.rank(*index) < PLACES.len()))
    }

    /// The bounds of one that lies still, in points.
    pub fn room(&self, index: usize, scale: Scale) -> Room {
        let [x, y, wide, high, _] = spot(self.sheets[index].home, self.rank(index), scale);
        let (wide, high) = (wide * scale.height, high * scale.height);
        [x * scale.width - wide / 2.0, y * scale.height - high / 2.0, wide, high]
    }

    #[cfg(test)]
    pub fn recipe(&self, index: usize) -> &Arc<Recipe> {
        &self.sheets[index].recipe
    }

    pub fn lift(&mut self, index: usize, over: f32) {
        self.sheets[index].over = over;
    }

    /// Those in the slots show what became of them.
    pub fn renew(&mut self, now: impl Fn(&Arc<Recipe>) -> Arc<Recipe>) {
        self.sheets.iter_mut().filter(|sheet| matches!(sheet.home, Home::Slot(_))).for_each(|sheet| sheet.recipe = now(&sheet.recipe));
    }

    pub fn free_slot(&self) -> Option<usize> {
        (0..SLOTS).find(|slot| self.sheets.iter().all(|sheet| sheet.home != Home::Slot(*slot)))
    }

    /// 0 is the uppermost on the pile.
    fn rank(&self, index: usize) -> usize {
        self.sheets[index + 1..].iter().filter(|sheet| sheet.home == Home::Pile).count()
    }

    pub fn step(&mut self, scale: Scale, dt: f32) {
        let ranks: Vec<usize> = (0..self.sheets.len()).map(|index| self.rank(index)).collect();
        let last = self.sheets.len();
        for (index, (sheet, rank)) in self.sheets.iter_mut().zip(&ranks).enumerate() {
            sheet.step(*rank, index + 1 == last, scale, dt);
        }
        let mut ranks = ranks.into_iter();
        self.sheets.retain(|sheet| ranks.next().is_some_and(|rank| rank < PLACES.len()) || sheet.home != Home::Pile || sheet.is_moving());
    }

    /// How much of the window something in flight covers, 0 to 1.
    pub fn covers(&self) -> f32 {
        self.sheets.iter().map(|sheet| smoothstep(0.35, 0.6, sheet.spot[3].at())).fold(0.0, f32::max)
    }

    pub fn is_moving(&self) -> bool {
        self.sheets.iter().any(Sheet::is_moving)
    }

    pub fn cards(&self, scale: Scale, mut plate: impl FnMut(&Arc<Recipe>) -> Arc<Plate>) -> Vec<Card> {
        self.sheets.iter().flat_map(|sheet| sheet.cards(plate(&sheet.recipe), scale)).collect()
    }
}
