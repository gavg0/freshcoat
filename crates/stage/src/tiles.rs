//! The timeline of Interval and Single: the pictures as equal tiles in their order, with the time each comes up. This is
//! where each of them lies, in the row and in the sheet it unfolds to.

use std::{collections::HashMap, time::Instant};

use freshcoat_kit::{PictureID, Recipe};
use freshcoat_ui::{
    FADE, Follow, HOVER, Many, Presence, SNAPPY,
    motion::{lerp, smoothstep},
};
use gpui::{Pixels, Point, Window};

use crate::{
    frame::{LABELS, OVER_LABELS},
    hand::Place,
    page::Scene,
    row::{self, Row},
};

/// Room over and beside the tiles for the ring around one.
pub(crate) const RING: f32 = 8.0;
/// How far a tile that the row didn't show comes up into the sheet.
const COMES_UP: f32 = 14.0;
/// One tile after the other gets paler when dark mode would leave them out.
const WAVE: f32 = 0.022;

pub(crate) struct Tiles {
    /// The place of each in the row. In between while the others make room.
    slots: Many<PictureID>,
    /// And in the sheet.
    across: Many<PictureID>,
    down: Many<PictureID>,
    pub there: Many<PictureID>,
    pub chosen: Many<PictureID>,
    pub picked: Many<PictureID>,
    pub waits: Many<PictureID>,
    pub over: Many<PictureID>,
    /// Of those that are on their way out too.
    pub recipes: HashMap<PictureID, Recipe>,
    pub count: Follow,
    pub scroll: Follow,
    /// The row is unfolded, and how far that is scrolled.
    pub sheet: Presence,
    pub sheet_scroll: Follow,
    known: Vec<PictureID>,
    wave: Option<(Vec<PictureID>, Instant)>,
    pulled: Option<Instant>,
    /// The mouse is over the row, and here.
    pub mouse: Option<Point<Pixels>>,
    pub empty: Follow,
    reveal: Option<PictureID>,
}

impl Default for Tiles {
    fn default() -> Self {
        Self {
            slots: Many::new(SNAPPY),
            across: Many::new(SNAPPY),
            down: Many::new(SNAPPY),
            there: Many::new(FADE),
            chosen: Many::new(FADE),
            picked: Many::new(FADE),
            waits: Many::new(FADE),
            over: Many::new(HOVER),
            recipes: HashMap::new(),
            count: Follow::new(0.0, SNAPPY),
            scroll: Follow::new(0.0, SNAPPY),
            sheet: Presence::new(false, SNAPPY),
            sheet_scroll: Follow::new(0.0, SNAPPY),
            known: Vec::new(),
            wave: None,
            pulled: None,
            mouse: None,
            empty: Follow::new(0.0, FADE),
            reveal: None,
        }
    }
}

/// What the tiles follow besides the collection.
pub(crate) struct Hands<'a> {
    pub lifted: &'a [PictureID],
    pub gap: Option<usize>,
    pub shown: Option<&'a PictureID>,
    pub looked: Option<&'a PictureID>,
    pub picked: &'a [PictureID],
}

impl Tiles {
    /// It comes to `slot` out of the hand, so it is there at once.
    pub fn land(&mut self, id: &PictureID, slot: usize) {
        self.arrive(id, slot);
        self.there.snap(id.clone(), 1.0);
    }

    /// It was under the one in the hand: it comes up at its place.
    pub fn arrive(&mut self, id: &PictureID, slot: usize) {
        self.slots.snap(id.clone(), slot as f32);
        self.across.remove(id);
        self.down.remove(id);
        self.there.snap(id.clone(), 0.0);
        if !self.known.contains(id) {
            self.known.push(id.clone());
        }
    }

    pub fn forget(&mut self, id: &PictureID) {
        self.slots.remove(id);
        self.there.remove(id);
        self.known.retain(|other| other != id);
    }

    pub fn reveal(&mut self, id: &PictureID) {
        self.reveal = Some(id.clone());
    }

    pub fn row(&self, scene: &Scene) -> Row {
        let frame = scene.frame;
        Row { count: scene.all.pictures.len(), width: Row::width(self.count.at(), frame.room(), frame.tile) }
    }

    /// How far the row scrolls.
    pub fn most(&self, scene: &Scene) -> f32 {
        (self.row(scene).pitch() * self.count.target() - row::GAP - scene.frame.room()).max(0.0)
    }

    /// Where a picture's tile lies in the window.
    pub fn place(&self, id: &PictureID, scene: &Scene) -> Option<Place> {
        let cell = [self.across.at(id).unwrap_or(0.0), self.down.at(id).unwrap_or(0.0)];
        Some(self.spot(self.slots.at(id)?, cell, scene).0)
    }

    pub fn gap_place(&self, gap: usize, scene: &Scene) -> Place {
        self.spot(gap as f32, scene.sheet.cell(gap), scene).0
    }

    /// On its way from the row to the sheet, and how much of it is seen: what was outside of the row comes up in the sheet.
    fn spot(&self, slot: f32, cell: [f32; 2], scene: &Scene) -> (Place, f32) {
        let (row, frame, much) = (self.row(scene), scene.frame, scene.unfolded);
        let left = frame.left() + row.left(slot) - self.scroll.at();
        let in_row = [left, frame.floor() - frame.tile, row.width, frame.tile];
        if much <= 0.0 {
            return (in_row, 1.0);
        }
        let ends = [frame.left() - row.width, frame.left() + frame.room()];
        let is_out = left <= ends[0] || left >= ends[1];
        let mut to = scene.sheet.place(cell, self.sheet_scroll.at());
        to[0] += frame.left();
        to[1] += frame.ceiling();
        if is_out {
            let seen = smoothstep(0.45, 1.0, much);
            to[1] += COMES_UP * (1.0 - seen);
            return (to, seen);
        }
        (std::array::from_fn(|side| lerp(in_row[side], to[side], much)), 1.0)
    }

    /// Where it is in this frame. None for one that has gone.
    pub fn step(&mut self, id: &PictureID, scene: &Scene, window: &Window) -> Option<(Place, f32)> {
        let (Some(slot), Some(there)) = (self.slots.now(id, window), self.there.now(id, window)) else {
            for many in [&mut self.slots, &mut self.across, &mut self.down] {
                many.remove(id);
            }
            return None;
        };
        let cell = [self.across.now(id, window).unwrap_or(0.0), self.down.now(id, window).unwrap_or(0.0)];
        let (place, seen) = self.spot(slot, cell, scene);
        Some((place, there.min(1.0) * seen))
    }

    /// The slot that lies there, wherever the tiles still are on their way.
    pub fn slot_at(&self, at: Point<Pixels>, scene: &Scene) -> Option<usize> {
        let frame = scene.frame;
        let (x, y) = (f32::from(at.x) - frame.left(), f32::from(at.y));
        if y < frame.ceiling() || y > frame.floor() + OVER_LABELS + LABELS {
            return None;
        }
        if self.sheet.is_shown() {
            return scene.sheet.slot_at(x, y - frame.ceiling() + self.sheet_scroll.at());
        }
        self.row(scene).tile_at(x + self.scroll.at())
    }

    /// The place among the others for what is held there, one of `count`.
    pub fn gap_at(&self, at: Point<Pixels>, count: usize, scene: &Scene) -> usize {
        let frame = scene.frame;
        let x = f32::from(at.x) - frame.left();
        if self.sheet.is_shown() {
            return scene.sheet.gap_at(x, f32::from(at.y) - frame.ceiling() + self.sheet_scroll.at(), count);
        }
        Row::new(count, frame.room(), frame.tile).gap_at(x + self.scroll.at())
    }

    /// Scrolls on by itself while something is held near an end.
    pub fn pull(&mut self, at: Point<Pixels>, count: usize, scene: &Scene, window: &Window) {
        let frame = scene.frame;
        let (speed, most) = if self.sheet.is_shown() {
            (row::pull(f32::from(at.y) - frame.ceiling(), scene.sheet.seen()), scene.sheet.most())
        } else {
            let row = Row::new(count, frame.room(), frame.tile);
            (row::pull(f32::from(at.x) - frame.left(), frame.room()), row.length() - frame.room())
        };
        let now = Instant::now();
        let last = self.pulled.replace(now);
        let scroll = if self.sheet.is_shown() { &mut self.sheet_scroll } else { &mut self.scroll };
        if speed == 0.0 {
            self.pulled = None;
        } else if let Some(last) = last {
            let step = speed * now.duration_since(last).as_secs_f32().min(0.05);
            scroll.snap((scroll.target() + step).clamp(0.0, most.max(0.0)));
        }
        if speed != 0.0 {
            window.request_animation_frame();
        }
    }

    pub fn scroll_by(&mut self, by: Point<Pixels>, scene: &Scene) {
        let (x, y) = (f32::from(by.x), f32::from(by.y));
        if self.sheet.is_shown() {
            return self.sheet_scroll.snap((self.sheet_scroll.target() - y).clamp(0.0, scene.sheet.most()));
        }
        let by = if x.abs() > y.abs() { x } else { y };
        self.scroll.snap((self.scroll.target() - by).clamp(0.0, self.most(scene)));
    }

    /// Everything follows what the collection holds now.
    pub fn settle(&mut self, scene: &Scene, hands: &Hands) {
        let ids = &scene.all.pictures;
        let is_first = self.known.is_empty() && self.count.at() == 0.0;
        let resting: Vec<&PictureID> = ids.iter().filter(|id| !hands.lifted.contains(id)).collect();
        for (index, id) in resting.iter().enumerate() {
            let slot = row::beside(index, hands.gap);
            let cell = scene.sheet.cell(slot);
            if self.known.contains(id) || is_first {
                self.slots.to((*id).clone(), slot as f32);
                self.there.to((*id).clone(), 1.0);
            } else {
                self.slots.snap((*id).clone(), slot as f32);
                self.there.enter((*id).clone(), 0.0, 1.0);
                self.reveal = Some((*id).clone());
            }
            self.across.to((*id).clone(), cell[0]);
            self.down.to((*id).clone(), cell[1]);
        }
        for id in ids {
            self.chosen.to(id.clone(), f32::from(hands.shown == Some(id)));
            self.picked.to(id.clone(), f32::from(hands.picked.contains(id)));
        }
        for id in hands.lifted {
            self.there.snap(id.clone(), 0.0);
        }
        self.there.leave_others(ids, 0.0);
        self.known = ids.clone();
        let count = (resting.len() + usize::from(hands.gap.is_some())) as f32;
        if is_first {
            self.count.snap(count);
        }
        self.count.to(count);
        self.wave(ids, &scene.waiting.pictures, hands.looked, is_first);
        self.settle_scroll(scene);
    }

    fn settle_scroll(&mut self, scene: &Scene) {
        let most = self.most(scene);
        if let Some(slot) = self.reveal.take().and_then(|id| self.known.iter().position(|other| *other == id)) {
            let (row, room) = (self.row(scene), scene.frame.room());
            let from = row.left(slot as f32);
            // The one beside it is seen too, so you know it goes on.
            let ahead = row.pitch() * 0.6;
            let (low, high) = (from + row.width + ahead - room, from - ahead);
            let to = self.scroll.target().clamp(low.min(high), high.max(low)).clamp(0.0, most);
            let sheet_to = scene.sheet.reveals(slot, self.sheet_scroll.target());
            // The one that isn't seen is there at once.
            if self.sheet.is_shown() || scene.unfolded > 0.5 {
                self.sheet_scroll.to(sheet_to);
            } else {
                self.sheet_scroll.snap(sheet_to);
            }
            if scene.unfolded < 1.0 { self.scroll.to(to) } else { self.scroll.snap(to) }
        }
        for (scroll, most) in [(&mut self.scroll, most), (&mut self.sheet_scroll, scene.sheet.most())] {
            if scroll.target() > most {
                scroll.to(most);
            }
        }
    }

    fn wave(&mut self, ids: &[PictureID], waiting: &[PictureID], back: Option<&PictureID>, is_first: bool) {
        if self.wave.as_ref().is_none_or(|(last, _)| last != waiting) {
            self.wave = Some((waiting.to_vec(), Instant::now()));
        }
        let gone = self.wave.as_ref().map_or(9.0, |(_, began)| began.elapsed().as_secs_f32());
        for (index, id) in ids.iter().enumerate() {
            let much = if waiting.contains(id) { if back == Some(id) { 0.25 } else { 1.0 } } else { 0.0 };
            if is_first || back == Some(id) || gone >= index.min(12) as f32 * WAVE {
                self.waits.to(id.clone(), much);
            }
        }
    }

    pub fn is_waving(&self) -> bool {
        self.wave.as_ref().is_some_and(|(_, began)| began.elapsed().as_secs_f32() < 13.0 * WAVE)
    }

    /// The keys took over: what the mouse rests on doesn't count until it moves again.
    pub fn leave_mouse(&mut self) {
        self.mouse = None;
    }
}
