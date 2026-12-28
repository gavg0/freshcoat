//! The row unfolded: the same tiles in as many columns as fit, scrolled by rows. It grows upwards from where the row lies.

use crate::{
    frame::{Frame, LABELS, OVER_LABELS},
    hand::Place,
};

pub const GAP: f32 = 8.0;
const DOWN: f32 = 12.0;
/// A tile's width by its height, and how much smaller it is than one of the row.
const SHAPE: f32 = 1.6;
const SMALLER: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    pub columns: usize,
    pub wide: f32,
    pub tile: f32,
    /// How much more room it takes than the row.
    pub rise: f32,
    count: usize,
    /// Of it that is seen at once, with the last times.
    high: f32,
}

impl Sheet {
    /// With it the panel takes half of the window at most.
    pub fn new(frame: &Frame, count: usize) -> Self {
        let columns = (((frame.room() + GAP) / (frame.tile * SMALLER * SHAPE + GAP)) as usize).max(3);
        let wide = (frame.room() - GAP * (columns - 1) as f32) / columns as f32;
        let tile = (wide / SHAPE).round();
        let row = frame.tile + OVER_LABELS + LABELS;
        let sheet = Self { columns, wide, tile, rise: 0.0, count, high: 0.0 };
        let most = frame.high / 2.0 - (frame.over_row() - frame.rise) + row;
        let high = sheet.length().min(most).max(row);
        Self { rise: high - row, high, ..sheet }
    }

    pub fn pitch(&self) -> f32 {
        self.tile + OVER_LABELS + LABELS + DOWN
    }

    fn length(&self) -> f32 {
        self.count.div_ceil(self.columns).max(1) as f32 * self.pitch() - DOWN
    }

    /// How far it scrolls.
    pub fn most(&self) -> f32 {
        (self.length() - self.high).max(0.0)
    }

    pub fn seen(&self) -> f32 {
        self.high
    }

    /// Column and row of a slot.
    pub fn cell(&self, slot: usize) -> [f32; 2] {
        [(slot % self.columns) as f32, (slot / self.columns) as f32]
    }

    /// From the sheet's own corner.
    pub fn place(&self, [column, row]: [f32; 2], scroll: f32) -> Place {
        [column * (self.wide + GAP), row * self.pitch() - scroll, self.wide, self.tile]
    }

    pub fn slot_at(&self, x: f32, y: f32) -> Option<usize> {
        if x < 0.0 || y < 0.0 {
            return None;
        }
        let (column, row) = ((x / (self.wide + GAP)) as usize, (y / self.pitch()) as usize);
        let is_on = x - column as f32 * (self.wide + GAP) <= self.wide && y - row as f32 * self.pitch() <= self.pitch() - DOWN;
        let slot = row * self.columns + column;
        (is_on && column < self.columns && slot < self.count).then_some(slot)
    }

    /// The place among `count` for something held there, itself counted.
    pub fn gap_at(&self, x: f32, y: f32, count: usize) -> usize {
        let column = ((x / (self.wide + GAP)).max(0.0) as usize).min(self.columns - 1);
        let row = (y / self.pitch()).max(0.0) as usize;
        (row * self.columns + column).min(count.saturating_sub(1))
    }

    /// The nearest scroll at which a slot is seen, and a little of the row beyond it.
    pub fn reveals(&self, slot: usize, scroll: f32) -> f32 {
        let from = self.cell(slot)[1] * self.pitch();
        let ahead = self.pitch() * 0.3;
        let (low, high) = (from + self.pitch() - DOWN + ahead - self.high, from - ahead);
        scroll.clamp(low.min(high), high.max(low)).clamp(0.0, self.most())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(f32, f32); 4] = [(1060.0, 700.0), (1440.0, 900.0), (1728.0, 1080.0), (2560.0, 1080.0)];

    #[test]
    fn the_panel_never_takes_more_than_half_of_the_window() {
        for (wide, high) in SIZES {
            let mut frame = Frame::new(wide, high, 0.0, 0.0);
            let sheet = Sheet::new(&frame, 47);
            frame.rise = sheet.rise;
            assert!(frame.over_row() <= high / 2.0 + 0.5, "{wide} {high}: {}", frame.over_row());
            assert!(sheet.rise > sheet.tile * 0.8, "{wide} {high}: more than the row shows");
            assert!(sheet.columns as f32 * (sheet.wide + GAP) - GAP <= frame.room() + 0.5);
        }
    }

    #[test]
    fn a_tile_is_found_where_it_lies() {
        for (wide, high) in SIZES {
            let sheet = Sheet::new(&Frame::new(wide, high, 0.0, 0.0), 47);
            for slot in [0, sheet.columns, 46] {
                let [left, top, wide, high] = sheet.place(sheet.cell(slot), 0.0);
                assert_eq!(sheet.slot_at(left + wide / 2.0, top + high / 2.0), Some(slot));
                assert_eq!(sheet.gap_at(left + wide / 2.0, top + high / 2.0, 47), slot);
            }
            assert_eq!(sheet.slot_at(sheet.wide + GAP / 2.0, 4.0), None);
        }
    }

    #[test]
    fn the_last_one_can_be_scrolled_into_sight() {
        let sheet = Sheet::new(&Frame::new(1440.0, 900.0, 0.0, 0.0), 47);
        let scroll = sheet.reveals(46, 0.0);
        let [_, top, _, high] = sheet.place(sheet.cell(46), scroll);
        assert!(top >= 0.0 && top + high <= sheet.seen());
        assert_eq!(sheet.reveals(0, scroll), 0.0);
    }

    #[test]
    fn a_few_take_only_the_room_they_need() {
        let frame = Frame::new(1440.0, 900.0, 0.0, 0.0);
        let sheet = Sheet::new(&frame, 15);
        assert_eq!(sheet.most(), 0.0);
        assert!(sheet.rise < Sheet::new(&frame, 47).rise);
    }
}
