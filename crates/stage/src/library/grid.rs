//! Where the pictures of the library lie: as many columns as fit, scrolled by rows.

use gpui::{Pixels, Point};

use crate::{
    frame::{Frame, PAD, ROW},
    hand::Place,
};

pub(super) const GAP: f32 = 14.0;
const DOWN: f32 = 18.0;
/// The name under a picture.
const NAME: f32 = 26.0;
pub(super) const UNDER_HEAD: f32 = 14.0;
/// A list grows by columns, not by wide pictures.
const COLUMN: f32 = 198.0;

/// The grid in the window.
#[derive(Clone, Copy)]
pub(super) struct Grid {
    pub left: f32,
    pub top: f32,
    pub high: f32,
    pub columns: usize,
    pub wide: f32,
}

impl Grid {
    pub fn new(frame: &Frame) -> Self {
        let columns = (((frame.room() + GAP) / COLUMN) as usize).max(2);
        let wide = (frame.room() - GAP * (columns - 1) as f32) / columns as f32;
        let head = PAD + ROW + UNDER_HEAD;
        Self { left: frame.left(), top: frame.top() + head, high: frame.library() + PAD - head, columns, wide }
    }

    pub fn picture(&self) -> f32 {
        (self.wide * 113.0 / 184.0).round()
    }

    pub fn pitch(&self) -> f32 {
        self.picture() + NAME + DOWN
    }

    pub fn most(&self, count: usize) -> f32 {
        let rows = count.div_ceil(self.columns) as f32;
        (rows * self.pitch() - DOWN - self.high).max(0.0)
    }

    pub fn index_at(&self, at: Point<Pixels>, scroll: f32) -> Option<usize> {
        let (x, y) = (f32::from(at.x) - self.left, f32::from(at.y) - self.top);
        if x < 0.0 || !(0.0..self.high).contains(&y) {
            return None;
        }
        let (column, row) = ((x / (self.wide + GAP)) as usize, ((y + scroll) / self.pitch()) as usize);
        let is_on = x - column as f32 * (self.wide + GAP) <= self.wide && (y + scroll) - row as f32 * self.pitch() <= self.picture() + NAME;
        (is_on && column < self.columns).then_some(row * self.columns + column)
    }

    pub fn place(&self, index: usize, scroll: f32) -> Place {
        let (column, row) = ((index % self.columns) as f32, (index / self.columns) as f32);
        [self.left + column * (self.wide + GAP), self.top + row * self.pitch() - scroll, self.wide, self.picture()]
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px};

    use super::*;

    #[test]
    fn a_picture_is_found_where_it_lies() {
        for (wide, high) in [(1060.0, 700.0), (1440.0, 900.0), (1728.0, 1080.0)] {
            let grid = Grid::new(&Frame::new(wide, high, 0.0, 1.0));
            for (index, scroll) in [(0, 0.0), (grid.columns + 1, 40.0), (3 * grid.columns - 1, 2.0 * grid.pitch())] {
                let [left, top, wide, high] = grid.place(index, scroll);
                assert_eq!(grid.index_at(point(px(left + wide / 2.0), px(top + high / 2.0)), scroll), Some(index));
                assert_eq!(grid.index_at(point(px(left + wide + GAP / 2.0), px(top + high / 2.0)), scroll), None);
            }
        }
    }

    #[test]
    fn the_last_row_can_be_scrolled_into_sight() {
        let grid = Grid::new(&Frame::new(1440.0, 900.0, 0.0, 1.0));
        assert_eq!(grid.most(grid.columns), 0.0);
        let [_, top, _, high] = grid.place(84, grid.most(85));
        assert!(top + high < grid.top + grid.high && top >= grid.top);
    }
}
