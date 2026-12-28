//! Where the tiles of the timeline lie, and where a thing goes that is let go over them.

pub const GAP: f32 = 6.0;
/// How narrow and how wide a tile gets, by its height.
const NARROW: f32 = 0.86;
const WIDE: f32 = 2.6;

/// `count` equal tiles in a room. They fill it, until they would be too wide or too narrow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub count: usize,
    pub width: f32,
}

impl Row {
    pub fn new(count: usize, room: f32, height: f32) -> Self {
        Self { count, width: Self::width(count as f32, room, height) }
    }

    /// In between two counts while one comes or goes.
    pub fn width(count: f32, room: f32, height: f32) -> f32 {
        let count = count.max(1.0);
        ((room - GAP * (count - 1.0)) / count).clamp(height * NARROW, height * WIDE)
    }

    pub fn pitch(&self) -> f32 {
        self.width + GAP
    }

    pub fn length(&self) -> f32 {
        (self.pitch() * self.count as f32 - GAP).max(0.0)
    }

    pub fn left(&self, slot: f32) -> f32 {
        slot * self.pitch()
    }

    /// `x` from the start of the row, scrolled or not.
    pub fn tile_at(&self, x: f32) -> Option<usize> {
        let slot = (x / self.pitch()).floor();
        (x >= 0.0 && slot < self.count as f32 && x - slot * self.pitch() <= self.width).then_some(slot as usize)
    }

    /// The place among the others for something held at `x`. `self` counts it already, so what lies under the hand is the
    /// place itself, and it doesn't flutter while the others move over.
    pub fn gap_at(&self, x: f32) -> usize {
        ((x / self.pitch()).floor().max(0.0) as usize).min(self.count.saturating_sub(1))
    }
}

/// Where the tile that is `index` among the resting ones lies while there is a gap for another.
pub fn beside(index: usize, gap: Option<usize>) -> usize {
    index + usize::from(gap.is_some_and(|gap| index >= gap))
}

/// Points a second the row scrolls by itself while something is held near one of its ends.
pub fn pull(x: f32, room: f32) -> f32 {
    const EDGE: f32 = 56.0;
    const FAST: f32 = 900.0;
    let near = |from: f32| ((EDGE - from) / EDGE).clamp(0.0, 1.0);
    (near(room - x) - near(x)) * FAST
}

#[cfg(test)]
#[path = "tests/row.rs"]
mod tests;
