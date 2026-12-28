//! Where everything hangs. All places are from the wall's own corner and on whole points.

use std::{collections::HashMap, rc::Rc};

use freshcoat_kit::{PictureID, Rect, Showing, Size};

use crate::shelf::{Cover, Item, Piece};

/// A wall that is hung.
#[derive(Default)]
pub struct Hung {
    pub pieces: Vec<(Piece, Rect)>,
    pub height: f64,
    pub(crate) keys: Vec<Showing>,
    places: HashMap<Showing, usize>,
}

impl Hung {
    pub fn new(pieces: Vec<(Piece, Rect)>) -> Self {
        let height = pieces.iter().map(|(_, place)| place.max_y()).fold(0.0, f64::max);
        let keys: Vec<_> = pieces.iter().map(|(piece, _)| piece.showing()).collect();
        let places = keys.iter().cloned().enumerate().map(|(at, key)| (key, at)).collect();
        Self { pieces, height, keys, places }
    }

    pub fn place(&self, of: &Showing) -> Option<Rect> {
        self.places.get(of).map(|at| self.pieces[*at].1)
    }

    /// The pictures in the order they are read in, for the arrow keys and shift.
    pub fn order(&self) -> Vec<PictureID> {
        let mut found: Vec<_> = self.pieces.iter().filter_map(|(piece, place)| Some((picture_of(piece)?, place))).collect();
        found.sort_by(|(_, a), (_, b)| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        found.into_iter().map(|(id, _)| id.clone()).collect()
    }

    /// The pictures a rectangle drawn over the wall touches.
    pub fn touched(&self, by: &Rect) -> Vec<PictureID> {
        let meets = |place: &Rect| {
            place.min_x() < by.max_x() && place.max_x() > by.min_x() && place.min_y() < by.max_y() && place.max_y() > by.min_y()
        };
        self.pieces.iter().filter(|(_, place)| meets(place)).filter_map(|(piece, _)| picture_of(piece)).cloned().collect()
    }

    /// How far what is on screen from `top` to `bottom` moves up or down when `next` hangs in its place: the first piece that
    /// stays keeps its height. None when nothing of it stays.
    pub fn keeps(&self, next: &Hung, top: f64, bottom: f64) -> Option<f64> {
        let mut seen: Vec<_> = self.pieces.iter().filter(|(_, place)| place.mid_y() > top && place.min_y() < bottom).collect();
        seen.sort_by(|(_, a), (_, b)| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        seen.into_iter().find_map(|(piece, place)| Some(next.place(&piece.showing())?.y - place.y))
    }
}

fn picture_of(piece: &Piece) -> Option<&PictureID> {
    match piece {
        Piece::Picture(item) => Some(item.id()),
        Piece::Collection(_) => None,
    }
}

pub const GAP: f64 = 14.0;

/// `count` columns of a width: where one that spans `span` of them stands.
fn column(width: f64, count: usize, at: usize, span: usize, gap: f64) -> (f64, f64) {
    let one = (width - gap * (count - 1) as f64) / count as f64;
    let from = (at as f64 * (one + gap)).round();
    let to = if at + span >= count { width } else { ((at + span) as f64 * (one + gap) - gap).round() };
    (from, to - from)
}

/// The wall of Home: collections as large as four pictures, pictures between them. It hangs in bands two pictures high, and
/// the large ones stand somewhere else in every band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bands {
    pub width: f64,
    /// Always even, so any number of large ones leaves no hole.
    pub columns: usize,
    /// One picture.
    pub tile: Size,
}

impl Bands {
    pub fn new(width: f64) -> Self {
        // Six in the usual window, and larger ones rather than only more of them in a very wide one.
        let good = 238.0 + (width - 1628.0).max(0.0) * 0.06 + GAP;
        let columns = 2 * ((width + GAP) / (2.0 * good)).round().max(1.0) as usize;
        let side = (width - GAP * (columns - 1) as f64) / columns as f64;
        Self { width, columns, tile: Size::new(side.max(1.0), (side / 1.6).round().max(1.0)) }
    }

    /// From one row of pictures to the next.
    pub fn row(&self) -> f64 {
        self.tile.height + GAP
    }

    pub fn hang(&self, covers: Vec<Rc<Cover>>, items: Vec<Rc<Item>>) -> Hung {
        let own = |of: &dyn Fn(usize) -> bool, count: usize| (0..count).take_while(|at| of(*at)).count();
        let own_covers = own(&|at| covers[at].is_own || covers[at].on.is_some(), covers.len());
        let own_items = own(&|at| items[at].is_own || items[at].on.is_some(), items.len());
        let (mut covers_left, mut items_left) = (covers.into_iter().peekable(), items.into_iter().peekable());
        let (mut hung_covers, mut hung_items) = (0, 0);
        let mut pieces = Vec::new();
        let mut owed = 0.0;
        for band in 0.. {
            let (more_covers, more_items) = (covers_left.len(), items_left.len());
            if more_covers + more_items == 0 {
                break;
            }
            // Their own come first, so they decide how a band is made up as long as they fill one.
            let left = (own_covers.saturating_sub(hung_covers), own_items.saturating_sub(hung_items));
            let counted = if left.0 * 4 + left.1 >= self.columns * 2 { left } else { (more_covers, more_items) };
            let large = self.large(counted, band, &mut owed).min(more_covers).max(self.least(more_covers, more_items));
            let slots = self.slots(large, band);
            let y = (band * 2) as f64 * self.row();
            for at in slots.iter().filter(|(_, is_large)| *is_large).map(|(at, _)| *at) {
                if let Some(cover) = covers_left.next() {
                    let (x, width) = column(self.width, self.columns, at, 2, GAP);
                    pieces.push((Piece::Collection(cover), Rect::new(x, y, width, self.tile.height * 2.0 + GAP)));
                    hung_covers += 1;
                }
            }
            let single: Vec<usize> = slots.iter().filter(|(_, is_large)| !is_large).map(|(at, _)| *at).collect();
            for row in 0..2 {
                for at in &single {
                    if let Some(item) = items_left.next() {
                        let (x, width) = column(self.width, self.columns, *at, 1, GAP);
                        pieces.push((Piece::Picture(item), Rect::new(x, y + row as f64 * self.row(), width, self.tile.height)));
                        hung_items += 1;
                    }
                }
            }
        }
        Hung::new(self.closed_up(pieces))
    }

    /// A last band that isn't full would leave holes: there the large ones stand together at the left, and the pictures follow.
    fn closed_up(&self, pieces: Vec<(Piece, Rect)>) -> Vec<(Piece, Rect)> {
        let is_large = |piece: &Piece| matches!(piece, Piece::Collection(_));
        let last = pieces.iter().map(|(_, place)| (place.y / (self.row() * 2.0)).floor() * self.row() * 2.0).fold(0.0, f64::max);
        let (mut hung, ends): (Vec<_>, Vec<_>) = pieces.into_iter().partition(|(_, place)| place.y < last);
        let large = ends.iter().filter(|(piece, _)| is_large(piece)).count();
        if large == 0 || large * 4 + (ends.len() - large) >= self.columns * 2 {
            hung.extend(ends);
            return hung;
        }
        let beside = self.columns - large * 2;
        let (mut larges, mut singles) = (0, 0);
        for (piece, place) in ends {
            let (at, span, row) = if is_large(&piece) {
                larges += 1;
                (larges * 2 - 2, 2, 0)
            } else {
                singles += 1;
                (large * 2 + (singles - 1) % beside, 1, (singles - 1) / beside)
            };
            let (x, width) = column(self.width, self.columns, at, span, GAP);
            hung.push((piece, Rect::new(x, last + row as f64 * self.row(), width, place.height)));
        }
        hung
    }

    /// So many large ones in this band that both kinds run out together. What a band has too few of, a later one gets.
    fn large(&self, (covers, items): (usize, usize), band: usize, owed: &mut f64) -> usize {
        let most = self.columns / 2;
        if covers == 0 {
            return 0;
        }
        let (covers, items, columns) = (covers as f64, items as f64, self.columns as f64);
        let share = (2.0 * covers * columns / (items + 4.0 * covers)).clamp(0.0, most as f64);
        let wanted = share + *owed;
        // The first band shows what a wall is: large ones and small ones.
        let least = usize::from(band == 0);
        let large = (wanted.round().max(0.0) as usize).clamp(least, most.max(1));
        *owed = (wanted - large as f64).clamp(-1.0, 1.0);
        large
    }

    /// Without enough pictures for the rest of the band, large ones fill it.
    fn least(&self, covers: usize, items: usize) -> usize {
        let most = self.columns / 2;
        (0..=most).find(|large| (self.columns - large * 2) * 2 <= items).unwrap_or(most).min(covers)
    }

    /// The columns of a band and which of them a large one begins in.
    fn slots(&self, large: usize, band: usize) -> Vec<(usize, bool)> {
        const TURNS: [f64; 5] = [0.0, 0.62, 0.99, 0.3, 0.8];
        let count = self.columns - large;
        let is_large =
            |index: usize| (0..large).any(|one| ((one as f64 + TURNS[band % 5]) * count as f64 / large as f64) as usize == index);
        let mut at = 0;
        (0..count)
            .map(|index| {
                let slot = (at, is_large(index));
                at += if slot.1 { 2 } else { 1 };
                slot
            })
            .collect()
    }
}

/// Rows of the same shape: the collections and the pictures of the Library.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rows {
    pub width: f64,
    pub columns: usize,
    pub gap: f64,
    pub tile: Size,
    /// Between rows.
    pub between: f64,
}

impl Rows {
    /// Collections: four of their pictures beside each other, the words under them.
    pub fn covers(width: f64) -> Self {
        let gap = 24.0;
        let good = 396.0 + (width - 1628.0).max(0.0) * 0.06;
        let columns = ((width + gap) / (good + gap)).round().max(1.0) as usize;
        let side = (width - gap * (columns - 1) as f64) / columns as f64;
        let tile = Size::new(side, (side * 0.389).round() + Self::WORDS);
        Self { width, columns, gap, tile, between: 24.0 }
    }

    /// Under a collection of the Library.
    pub const WORDS: f64 = 38.0;

    pub fn pictures(width: f64) -> Self {
        let columns = (((width + GAP) / (212.0 + (width - 1628.0).max(0.0) * 0.06)) as usize).max(2);
        let side = (width - GAP * (columns - 1) as f64) / columns as f64;
        Self { width, columns, gap: GAP, tile: Size::new(side, (side / 1.6).round()), between: GAP }
    }

    pub fn place(&self, index: usize) -> Rect {
        let (x, width) = column(self.width, self.columns, index % self.columns, 1, self.gap);
        Rect::new(x, (index / self.columns) as f64 * (self.tile.height + self.between), width, self.tile.height)
    }

    pub fn height(&self, count: usize) -> f64 {
        let rows = count.div_ceil(self.columns);
        rows as f64 * self.tile.height + rows.saturating_sub(1) as f64 * self.between
    }
}

/// A little more than what is on screen, in steps, so scrolling only sometimes changes what is there.
pub fn near(from: f64, to: f64) -> (f64, f64) {
    const AHEAD: f64 = 320.0;
    const STEP: f64 = 160.0;
    let top = ((from - AHEAD) / STEP).floor() * STEP;
    (top, (((to + AHEAD) / STEP).ceil() * STEP).max(top))
}
