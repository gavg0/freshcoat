//! Where the cells of the wall are: a column for each collection, as high as it has pictures, and how all of it swells under the
//! pointer. In points of the window, with row 0 on the floor.

use freshcoat_ui::motion::lerp;
use gpui::{Bounds, Pixels, point, px, size};

/// A column that is higher shows some of its pictures.
pub const MOST: usize = 10;
/// Of a cell while nobody points at the wall.
const SHAPE: f32 = 1.6;
/// At 1440 × 900 points: around the wall, between two cells, and the widest column.
const SIDE: f32 = 20.0;
const FLOOR: f32 = 18.0;
const GAP: f32 = 6.0;
const WIDEST: f32 = 420.0;
/// How large the cell under the pointer gets.
const LARGE: [f32; 2] = [340.0, 212.0];
/// And how small one far away from it, of how large it rests.
const FAR: f32 = 0.5;
/// How far a wall with room to spare may reach out, of its own size.
const REACHES: f32 = 0.35;

/// What the wall has to stay under, right and bottom edge.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lid {
    pub right: f32,
    pub bottom: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wall {
    /// The edges of the columns from left to right, and of the rows from the floor up. The gap lies half on each side of one.
    xs: Vec<f32>,
    ys: Vec<f32>,
    counts: Vec<usize>,
    gap: f32,
    /// How far left and up it goes while it swells.
    reach: [f32; 2],
    large: [f32; 2],
}

/// Where the pointer is, and how much the wall follows it, 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Swell {
    pub at: [f32; 2],
    pub much: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub column: usize,
    pub row: usize,
}

impl Wall {
    /// `lids` lie over the left part of the window. `under` is where the name of a collection ends, over all of it.
    pub fn new(counts: &[usize], [width, height]: [f32; 2], unit: f32, lids: &[Lid], under: f32) -> Self {
        let counts: Vec<usize> = counts.iter().map(|count| (*count).clamp(1, MOST)).collect();
        let Some(rows) = counts.iter().copied().max() else { return Self::default() };
        let gap = (GAP * unit).clamp(3.0, 9.0);
        let (side, floor) = (SIDE * unit - gap / 2.0, height - FLOOR * unit + gap / 2.0);
        let wide = ((width - 2.0 * side) / counts.len() as f32).min(WIDEST * unit);
        let left = width - side - wide * counts.len() as f32;
        let mut high = wide / SHAPE;
        for (column, count) in counts.iter().enumerate() {
            let from = left + wide * column as f32;
            let lid = lids.iter().filter(|lid| from < lid.right).map(|lid| lid.bottom).fold(under, f32::max);
            high = high.min((floor - lid) / *count as f32);
        }
        let high = high.max(8.0);
        let xs: Vec<f32> = (0..=counts.len()).map(|column| left + wide * column as f32).collect();
        let ys: Vec<f32> = (0..=rows).map(|row| floor - high * row as f32).collect();
        let roof = ys[rows];
        let reach = [side.max(left - REACHES * (width - side - left)), under.max(roof - REACHES * (floor - roof))];
        Self { xs, ys, counts, gap, reach, large: LARGE.map(|long| long * unit) }
    }

    pub fn columns(&self) -> usize {
        self.counts.len()
    }

    pub fn rows(&self, column: usize) -> usize {
        self.counts[column]
    }

    /// How high a cell is while nobody points at the wall.
    pub fn high(&self) -> f32 {
        if self.ys.len() > 1 { self.ys[0] - self.ys[1] - self.gap } else { 0.0 }
    }

    /// The cell that rests there. Nothing else says what the pointer is on, so nothing slips away from under it.
    pub fn hit(&self, [x, y]: [f32; 2]) -> Option<Place> {
        let column = self.xs.windows(2).position(|edge| x >= edge[0] && x < edge[1])?;
        let row = self.ys.windows(2).position(|edge| y <= edge[0] && y > edge[1])?;
        (row < self.counts[column]).then_some(Place { column, row })
    }

    /// The nearest point of the wall to one that lies on it only because it has swollen up to there.
    pub fn held(&self, [x, y]: [f32; 2], swell: Swell) -> Option<[f32; 2]> {
        let (from, to) = (*self.xs.first()?, *self.xs.last()?);
        let x = x.clamp(from + 0.5, to - 0.5);
        let column = self.xs.windows(2).position(|edge| x >= edge[0] && x < edge[1])?;
        let roof = self.ys[self.counts[column]];
        let (left, up) = (self.edge_x(0, swell), self.edge_y(self.counts[column], swell));
        let is_on = x >= left && y >= up && y <= self.ys[0];
        is_on.then_some([x, y.clamp(roof + 0.5, self.ys[0])])
    }

    /// A walk over it for whoever doesn't move, from 0 to 1.
    pub fn walk(&self, share: f32) -> Option<[f32; 2]> {
        let (from, to) = (*self.xs.first()?, *self.xs.last()?);
        let x = lerp(from, to, lerp(0.3, 0.86, share));
        let middle = |column: usize| (self.ys[0] + self.ys[self.counts[column]]) / 2.0;
        let along = ((x - from) / (self.xs[1] - from) - 0.5).clamp(0.0, (self.counts.len() - 1) as f32);
        let next = (along as usize + 1).min(self.counts.len() - 1);
        let own = (((x - from) / (self.xs[1] - from)) as usize).min(self.counts.len() - 1);
        let high = lerp(middle(along as usize), middle(next), along.fract());
        Some([x, high.max(self.ys[self.counts[own]] + 0.5)])
    }

    fn edge_x(&self, edge: usize, swell: Swell) -> f32 {
        let (from, to) = (self.xs[0], self.xs[self.xs.len() - 1]);
        let bulge = bulge(self.xs[1] - self.xs[0], self.large[0], (to - from) / 2.0);
        lerp(self.xs[edge], warp(self.xs[edge], swell.at[0], [from, to], [self.reach[0], to], bulge), swell.much)
    }

    fn edge_y(&self, edge: usize, swell: Swell) -> f32 {
        let (floor, roof) = (self.ys[0], self.ys[self.ys.len() - 1]);
        let bulge = bulge(self.ys[0] - self.ys[1], self.large[1], (floor - roof) / 2.0);
        lerp(self.ys[edge], warp(self.ys[edge], swell.at[1], [roof, floor], [self.reach[1], floor], bulge), swell.much)
    }

    /// Left, right, top and bottom of a column.
    pub fn column(&self, column: usize, swell: Swell) -> [f32; 4] {
        let half = self.gap / 2.0;
        let (left, right) = (self.edge_x(column, swell), self.edge_x(column + 1, swell));
        [left + half, right - half, self.edge_y(self.counts[column], swell) + half, self.ys[0] - half]
    }

    /// Every cell, column by column from the floor up.
    pub fn cells(&self, swell: Swell) -> Vec<(Place, Bounds<Pixels>)> {
        let half = self.gap / 2.0;
        let xs: Vec<f32> = (0..self.xs.len()).map(|edge| self.edge_x(edge, swell)).collect();
        let ys: Vec<f32> = (0..self.ys.len()).map(|edge| self.edge_y(edge, swell)).collect();
        let places = self.counts.iter().enumerate().flat_map(|(column, rows)| (0..*rows).map(move |row| Place { column, row }));
        places
            .map(|place| {
                let (left, right) = (xs[place.column] + half, xs[place.column + 1] - half);
                let (bottom, top) = (ys[place.row] - half, ys[place.row + 1] + half);
                let room = size(px((right - left).max(1.0)), px((bottom - top).max(1.0)));
                (place, Bounds::new(point(px(left), px(top)), room))
            })
            .collect()
    }
}

/// How wide the bulge around the pointer is, so that a cell gets that large, of a length that goes so far to each side.
fn bulge(cell: f32, large: f32, far: f32) -> f32 {
    let (rests, wants) = (cell / 2.0 / far.max(1.0), large / 2.0 / far.max(1.0));
    let (mut narrow, mut wide) = (0.03, 8.0);
    for _ in 0..18 {
        let middle = f32::midpoint(narrow, wide);
        if drawn(rests, middle) > wants { narrow = middle } else { wide = middle }
    }
    wide
}

/// Where a share of the way from the pointer to the end lies. Far away everything is as small as `FAR`.
fn drawn(share: f32, bulge: f32) -> f32 {
    FAR * share + (1.0 - FAR) * (share / bulge).atan() / bulge.recip().atan()
}

/// Draws a length out around `at`, which stays where it is, and both ends go where they shall.
fn warp(x: f32, at: f32, [from, to]: [f32; 2], [first, last]: [f32; 2], bulge: f32) -> f32 {
    let drawn = |far: f32, all: f32| drawn((far / all.max(1e-3)).clamp(0.0, 1.0), bulge);
    let at = at.clamp(from, to);
    if x < at { at - (at - first) * drawn(at - x, at - from) } else { at + (last - at) * drawn(x - at, to - at) }
}

/// One column comes after the other, and each takes so long, in seconds.
const NEXT: f32 = 0.055;
const EACH: f32 = 0.7;

/// How long all of them take to grow.
pub fn grows(count: usize) -> f32 {
    EACH + NEXT * count.saturating_sub(1) as f32
}

/// How far a column is up when all of them have grown so far, 0..1. The higher cells of it come a little later.
pub fn is_up(place: Place, rows: usize, count: usize, grown: f32) -> f32 {
    let late = 0.3 * place.row as f32 / rows.max(1) as f32;
    let share = (grown.clamp(0.0, 1.0) * grows(count) - NEXT * place.column as f32) / EACH;
    let share = ((share - late) / (1.0 - late)).clamp(0.0, 1.0);
    1.0 - (1.0 - share).powi(3)
}

/// `most` of so many, spread evenly, with the first and the last.
pub fn some(count: usize, most: usize) -> Vec<usize> {
    if count <= most { (0..count).collect() } else { (0..most).map(|index| index * (count - 1) / (most - 1).max(1)).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: [[f32; 2]; 4] = [[900.0, 600.0], [1440.0, 900.0], [1728.0, 1080.0], [2560.0, 1080.0]];

    fn wall(counts: &[usize], [width, height]: [f32; 2]) -> (Wall, [Lid; 2]) {
        let unit = (width / 1440.0).min(height / 900.0);
        let lids = [Lid { right: 860.0 * unit, bottom: 300.0 * unit }, Lid { right: 370.0 * unit, bottom: 455.0 * unit }];
        (Wall::new(counts, [width, height], unit, &lids, 232.0 * unit), lids)
    }

    fn walls() -> Vec<Vec<usize>> {
        vec![vec![1], vec![60], vec![1, 60], vec![1, 6, 6, 6, 6, 6, 7, 7, 8, 9, 9, 9, 9, 9], vec![9; 14], vec![8; 30], (1..=30).collect()]
    }

    #[test]
    fn it_stays_in_the_window_and_under_the_words() {
        for window in WINDOWS {
            for counts in walls() {
                let (wall, lids) = wall(&counts, window);
                for (_, cell) in wall.cells(Swell::default()) {
                    let [left, top, right, bottom] = [cell.left(), cell.top(), cell.right(), cell.bottom()].map(f32::from);
                    assert!(left > 0.0 && right < window[0] && bottom < window[1], "{window:?} {counts:?}: {cell:?}");
                    assert!(lids.iter().all(|lid| left >= lid.right || top >= lid.bottom), "{window:?} {counts:?}: {cell:?} lies on words");
                }
            }
        }
    }

    #[test]
    fn what_rests_under_the_pointer_stays_under_it() {
        for window in WINDOWS {
            for counts in walls() {
                let (wall, _) = wall(&counts, window);
                for (place, cell) in wall.cells(Swell::default()) {
                    for share in [0.02, 0.5, 0.98] {
                        let at = [f32::from(cell.left() + cell.size.width * share), f32::from(cell.top() + cell.size.height * share)];
                        assert_eq!(wall.hit(at), Some(place));
                        for much in [0.3, 1.0] {
                            let cells = wall.cells(Swell { at, much });
                            let (_, now) = cells.iter().find(|(own, _)| *own == place).expect("still there");
                            let gap = px(6.0);
                            assert!(now.dilate(gap).contains(&point(px(at[0]), px(at[1]))), "{window:?} {counts:?} {place:?}: {now:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn swollen_it_stays_in_the_window_under_the_name_and_no_cell_lies_on_another() {
        for window in WINDOWS {
            for counts in walls() {
                let (wall, _) = wall(&counts, window);
                let unit = (window[0] / 1440.0).min(window[1] / 900.0);
                for (place, cell) in wall.cells(Swell::default()) {
                    let at = [f32::from(cell.center().x), f32::from(cell.center().y)];
                    let cells = wall.cells(Swell { at, much: 1.0 });
                    for (own, cell) in &cells {
                        let [left, top, right, bottom] = [cell.left(), cell.top(), cell.right(), cell.bottom()].map(f32::from);
                        let is_in = left > 0.0 && right < window[0] && bottom < window[1] && top >= 231.0 * unit;
                        assert!(is_in, "{window:?} {counts:?} {place:?}: {cell:?}");
                        let above = cells.iter().find(|(other, _)| *other == Place { row: own.row + 1, ..*own });
                        let beside = cells.iter().find(|(other, _)| *other == Place { column: own.column + 1, ..*own });
                        assert!(above.is_none_or(|(_, above)| above.bottom() <= cell.top()));
                        assert!(beside.is_none_or(|(_, beside)| beside.left() >= cell.right()));
                    }
                }
            }
        }
    }

    #[test]
    fn the_cell_under_the_pointer_gets_large() {
        let (wall, _) = wall(&walls()[3], WINDOWS[1]);
        let (place, cell) = wall.cells(Swell::default())[40];
        let at = [f32::from(cell.center().x), f32::from(cell.center().y)];
        let now = wall.cells(Swell { at, much: 1.0 })[40];
        assert_eq!(now.0, place);
        assert!(f32::from(now.1.size.width) > 280.0 && f32::from(now.1.size.height) > 160.0, "{now:?}");
    }

    #[test]
    fn a_wall_that_reaches_further_holds_the_pointer_there() {
        let (wall, _) = wall(&walls()[3], WINDOWS[1]);
        let last = wall.xs[13] + 20.0;
        let roof = wall.ys[9];
        let swell = Swell { at: [last, roof + 1.0], much: 1.0 };
        assert_eq!(wall.hit([last, roof - 30.0]), None);
        let held = wall.held([last, roof - 30.0], swell).expect("it is on the swollen cell");
        assert_eq!(wall.hit(held), Some(Place { column: 13, row: 8 }));
        assert_eq!(wall.held([last, 100.0], swell), None);
    }

    #[test]
    fn the_walk_never_leaves_it() {
        for window in WINDOWS {
            for counts in walls() {
                let (wall, _) = wall(&counts, window);
                for step in 0..=100 {
                    let at = wall.walk(step as f32 / 100.0).expect("there is a wall");
                    assert!(wall.hit(at).is_some(), "{window:?} {counts:?} {at:?}");
                }
            }
        }
    }

    #[test]
    fn it_grows_from_nothing_one_after_the_other() {
        let place = |column, row| Place { column, row };
        for column in 0..14 {
            for row in 0..9 {
                assert_eq!((is_up(place(column, row), 9, 14, 0.0), is_up(place(column, row), 9, 14, 1.0)), (0.0, 1.0));
            }
        }
        assert!(is_up(place(0, 0), 9, 14, 0.4) > is_up(place(9, 0), 9, 14, 0.4));
        assert!(is_up(place(0, 0), 9, 14, 0.2) > is_up(place(0, 8), 9, 14, 0.2));
    }

    #[test]
    fn a_long_collection_shows_some_from_all_over() {
        assert_eq!(some(3, 10), [0, 1, 2]);
        let some = some(60, 10);
        assert_eq!((some.len(), some[0], some[9]), (10, 0, 59));
        assert!(some.windows(2).all(|two| two[1] > two[0]));
    }

    #[test]
    fn nothing_is_a_wall_without_cells() {
        let (wall, _) = wall(&[], WINDOWS[1]);
        assert!(wall.cells(Swell::default()).is_empty() && wall.hit([700.0, 700.0]).is_none() && wall.high() == 0.0);
        assert_eq!(wall.held([700.0, 700.0], Swell::default()), None);
    }
}
