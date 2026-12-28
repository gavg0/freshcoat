use gpui::{Bounds, Pixels, Point, Size, point, px, size};

/// Where the twelve tiles sit, how large the pointed one gets and which one the pointer means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallGrid {
    pub size: Size<Pixels>,
    /// The display's shape, which the grown tile takes.
    pub aspect: f32,
}

impl WallGrid {
    pub const COLUMNS: usize = 4;
    pub const ROWS: usize = 3;
    pub const COUNT: usize = Self::COLUMNS * Self::ROWS;
    pub const GAP: f32 = 6.0;
    /// Between a grown tile and the window's edge.
    pub const MARGIN: f32 = 10.0;

    pub fn new(size: Size<Pixels>, aspect: f32) -> Self {
        Self { size, aspect }
    }

    fn whole(&self) -> (f32, f32) {
        (f32::from(self.size.width), f32::from(self.size.height))
    }

    pub fn window(&self) -> Bounds<Pixels> {
        Bounds::new(Point::default(), self.size)
    }

    pub fn cell(&self, index: usize) -> Bounds<Pixels> {
        let edges = |i: usize, of: usize, length: f32| {
            let step = (length + Self::GAP) / of as f32;
            // The last one ends exactly at the window's edge.
            ((i as f32 * step).round(), if i == of - 1 { length } else { ((i + 1) as f32 * step).round() - Self::GAP })
        };
        let (width, height) = self.whole();
        let (x0, x1) = edges(index % Self::COLUMNS, Self::COLUMNS, width);
        let (y0, y1) = edges(index / Self::COLUMNS, Self::ROWS, height);
        Bounds::new(point(px(x0), px(y0)), size(px((x1 - x0).max(0.0)), px((y1 - y0).max(0.0))))
    }

    /// Half as large again and in the display's shape, so nothing of the picture is cropped. It always covers its own cell's
    /// height and stays inside the window.
    pub fn grown(&self, index: usize) -> Bounds<Pixels> {
        let cell = self.cell(index);
        let (cell_width, cell_height) = (f32::from(cell.size.width), f32::from(cell.size.height));
        let height = (cell_width * cell_height * 1.5 / self.aspect).sqrt().max(cell_height * 1.08);
        let width = height * self.aspect;
        let (whole_width, whole_height) = self.whole();
        let (widest, tallest) = ((whole_width - 2.0 * Self::MARGIN).max(1.0), (whole_height - 2.0 * Self::MARGIN).max(1.0));
        let fit = (widest / width).min(tallest / height).min(1.0);
        let (width, height) = ((width * fit).round(), (height * fit).round());
        let place = |middle: Pixels, length: f32, whole: f32| {
            let last = (whole - Self::MARGIN - length).max(Self::MARGIN);
            px((f32::from(middle) - length / 2.0).max(Self::MARGIN).min(last).round())
        };
        let at = cell.center();
        Bounds::new(point(place(at.x, width, whole_width), place(at.y, height, whole_height)), size(px(width), px(height)))
    }

    /// The grown tile keeps the pointer until it leaves it, so tiles don't flicker where they overlap.
    pub fn index_at(&self, at: Point<Pixels>, holding: Option<usize>) -> Option<usize> {
        if let Some(held) = holding.filter(|held| self.grown(*held).contains(&at)) {
            return Some(held);
        }
        let ((x, y), (width, height)) = ((f32::from(at.x), f32::from(at.y)), self.whole());
        if x < 0.0 || y < 0.0 || x >= width || y >= height {
            return None;
        }
        let column = (x / ((width + Self::GAP) / Self::COLUMNS as f32)) as usize;
        let row = (y / ((height + Self::GAP) / Self::ROWS as f32)) as usize;
        Some(row.min(Self::ROWS - 1) * Self::COLUMNS + column.min(Self::COLUMNS - 1))
    }

    /// One step with an arrow key. Stops at the edges.
    pub fn step(index: usize, columns: isize, rows: isize) -> usize {
        let moved = |at: usize, by: isize, count: usize| at.saturating_add_signed(by).min(count - 1);
        moved(index / Self::COLUMNS, rows, Self::ROWS) * Self::COLUMNS + moved(index % Self::COLUMNS, columns, Self::COLUMNS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(width: f32, height: f32, aspect: f32) -> WallGrid {
        WallGrid::new(size(px(width), px(height)), aspect)
    }

    fn grids() -> [WallGrid; 4] {
        let own = 3456.0 / 2234.0;
        [grid(1728.0, 1080.0, own), grid(1100.0, 760.0, own), grid(1728.0, 1080.0, 2.4), grid(2560.0, 1300.0, 9.0 / 16.0)]
    }

    #[test]
    fn cells_fill_the_window_without_overlapping() {
        for grid in grids() {
            let cells: Vec<_> = (0..12).map(|index| grid.cell(index)).collect();
            assert_eq!(cells[0].origin, Point::default());
            assert_eq!((cells[11].right(), cells[11].bottom()), (grid.size.width, grid.size.height));
            assert_eq!(cells[1].left() - cells[0].right(), px(WallGrid::GAP));
            assert_eq!(cells[4].top() - cells[0].bottom(), px(WallGrid::GAP));
            for a in 0..12 {
                assert!((0..a).all(|b| !cells[a].intersects(&cells[b])));
            }
        }
    }

    #[test]
    fn grown_tiles_show_the_whole_picture_inside_the_window() {
        for grid in grids() {
            for index in 0..12 {
                let grown = grid.grown(index);
                assert!(grown.is_contained_within(&grid.window()));
                assert!((grown.size.width / grown.size.height - grid.aspect).abs() < 0.01);
            }
        }
        assert!(grids()[0].cell(5).is_contained_within(&grids()[0].grown(5)));
    }

    #[test]
    fn a_grown_tile_holds_the_pointer_until_it_leaves() {
        let grid = grids()[0];
        let neighbour = grid.cell(6);
        let edge = point(neighbour.left() + px(10.0), neighbour.center().y);
        assert_eq!(grid.index_at(edge, None), Some(6));
        assert_eq!(grid.index_at(edge, Some(5)), Some(5));
        assert_eq!(grid.index_at(point(neighbour.right() - px(10.0), neighbour.center().y), Some(5)), Some(6));
        assert_eq!(grid.index_at(point(px(-1.0), px(5.0)), None), None);
    }

    #[test]
    fn arrows_stop_at_the_edges() {
        assert_eq!((WallGrid::step(0, -1, 0), WallGrid::step(3, 1, 0)), (0, 3));
        assert_eq!((WallGrid::step(5, 0, 1), WallGrid::step(9, 0, 1)), (9, 9));
    }
}
