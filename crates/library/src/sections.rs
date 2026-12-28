//! What hangs where under the top: your collections, your pictures, and what Freshcoat brought.

use std::rc::Rc;

use freshcoat_kit::{Rect, Showing};
use freshcoat_wall::{Cover, Filter, Hung, Item, Piece, Rows, Shelf};

/// Everything of the page itself that stands between what hangs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Collections,
    Pictures,
    Freshcoat,
    /// The dashed place that makes a collection.
    New,
    /// The dashed place that asks for photos.
    Add,
    /// What is said beside `New` while there is none of your own yet.
    NoCollections,
    /// The same beside `Add`: none yet, or none that fits the filter.
    NoPictures,
}

/// What is shown, sorted into the three sections.
#[derive(Clone, Debug, Default)]
pub struct Shelves {
    pub covers: Vec<Rc<Cover>>,
    pub items: Vec<Rc<Item>>,
    pub fresh_covers: Vec<Rc<Cover>>,
    pub fresh_items: Vec<Rc<Item>>,
    /// Your pictures without the filter.
    pub count: usize,
    pub is_filtered: bool,
}

impl Shelves {
    /// The filter is about pictures. Your collections stand above it and stay; Freshcoat's go when only pictures can fit.
    pub fn of(shelf: &Shelf, filter: &Filter) -> Self {
        let (covers, fresh_covers): (Vec<_>, Vec<_>) = shelf.covers.iter().cloned().partition(|cover| cover.is_own);
        let (items, fresh_items) = shelf.items(filter).into_iter().partition(|item| item.is_own);
        let only_pictures = filter.kind.is_some() || filter.is_dark.is_some() || filter.is_loose;
        let fits = |cover: &Rc<Cover>| !only_pictures && filter.fits_cover(cover);
        Self {
            covers,
            items,
            fresh_covers: fresh_covers.into_iter().filter(fits).collect(),
            fresh_items,
            count: shelf.items.iter().filter(|item| item.is_own).count(),
            is_filtered: filter.is_on(),
        }
    }

    fn has_none(&self) -> bool {
        self.covers.is_empty() && self.count == 0
    }

    /// After "Your pictures".
    pub fn pictures_note(&self) -> String {
        match (self.count, self.is_filtered) {
            (0, _) => String::new(),
            (count, true) => format!("{} of {count}", self.items.len()),
            (count, false) => format!("{count}, from Shuffle, the Studio and your photos"),
        }
    }

    pub fn fresh_note(&self) -> String {
        let count = |count: usize, what: &str| format!("{count} {what}{}", if count == 1 { "" } else { "s" });
        match (self.fresh_covers.len(), self.fresh_items.len()) {
            (0, items) => count(items, "picture"),
            (covers, 0) => count(covers, "collection"),
            (covers, items) => format!("{}, {}", count(covers, "collection"), count(items, "picture")),
        }
    }

    /// Beside the dashed place for photos.
    pub fn no_pictures(&self, filter: &Filter) -> Option<String> {
        if !self.items.is_empty() {
            return None;
        }
        Some(match (self.is_filtered && self.count > 0, self.fresh_items.len()) {
            (false, _) => "What you keep in Shuffle and the Studio is here too.".into(),
            (true, 0) => filter.nothing(),
            (true, 1) => "None of yours, but one from Freshcoat.".into(),
            (true, count) => format!("None of yours, but {count} from Freshcoat."),
        })
    }
}

/// For words at the right of a dashed place, up to `end`.
fn beside(place: Rect, end: f64) -> Rect {
    let x = place.max_x() + 28.0;
    Rect::new(x, place.y, (end - x).max(1.0), place.height)
}

/// Everything under the top, from its own corner.
#[derive(Default)]
pub struct Plan {
    pub hung: Rc<Hung>,
    pub marks: Vec<(Mark, Rect)>,
}

impl Plan {
    /// A heading of its own size and what is under it, before the first row.
    pub const HEAD: f64 = 60.0;
    const QUIET_HEAD: f64 = 50.0;
    const BETWEEN: f64 = 34.0;
    /// The dashed places while there is nothing of your own: low, so what Freshcoat brought can be seen.
    const LOW: f64 = 84.0;
    /// Between them where they stand beside each other.
    const HALVES: f64 = 48.0;

    pub fn new(shelves: &Shelves, width: f64) -> Self {
        let (large, small) = (Rows::covers(width), Rows::pictures(width));
        let (mut pieces, mut marks) = (Vec::new(), Vec::new());
        let down = |place: Rect, by: f64| Rect { y: place.y + by, ..place };
        let mut y = if shelves.has_none() {
            Self::nothing_yet(width, &mut marks)
        } else {
            marks.push((Mark::Collections, Rect::new(0.0, 0.0, width, Self::HEAD)));
            let mut y = Self::HEAD;
            let count = shelves.covers.len();
            for (at, cover) in shelves.covers.iter().enumerate() {
                pieces.push((Piece::Collection(cover.clone()), down(large.place(at), y)));
            }
            let new = down(large.place(count), y);
            // Alone in its row it is low: what comes after it is worth more than an empty place.
            let is_alone = count > 0 && count.is_multiple_of(large.columns);
            let high = if is_alone { Self::LOW } else { new.height - Rows::WORDS };
            let new = Rect { height: high, ..new };
            marks.push((Mark::New, new));
            if count == 0 {
                marks.push((Mark::NoCollections, beside(new, width)));
            }
            y = if count.is_multiple_of(large.columns) { new.max_y() } else { y + large.height(count) };

            y += Self::BETWEEN;
            marks.push((Mark::Pictures, Rect::new(0.0, y, width, Self::HEAD)));
            y += Self::HEAD;
            let count = shelves.items.len();
            // The last one, so what came first is seen first. Alone in its row it is low, like the one for a collection.
            let add = down(small.place(count), y);
            let is_alone = count > 0 && count.is_multiple_of(small.columns);
            let add = Rect { height: if is_alone { Self::LOW } else { add.height }, ..add };
            marks.push((Mark::Add, add));
            for (at, item) in shelves.items.iter().enumerate() {
                pieces.push((Piece::Picture(item.clone()), down(small.place(at), y)));
            }
            if shelves.items.is_empty() {
                marks.push((Mark::NoPictures, beside(add, width)));
            }
            if is_alone { add.max_y() } else { y + small.height(count + 1) }
        };

        let has_fresh = !shelves.fresh_covers.is_empty() || !shelves.fresh_items.is_empty();
        // The filter stands in this heading while there are no pictures of your own, so it stays when nothing fits.
        if has_fresh || (shelves.count == 0 && shelves.is_filtered) {
            y += Self::BETWEEN + 6.0;
            marks.push((Mark::Freshcoat, Rect::new(0.0, y, width, Self::QUIET_HEAD)));
            y += Self::QUIET_HEAD;
            for (at, cover) in shelves.fresh_covers.iter().enumerate() {
                pieces.push((Piece::Collection(cover.clone()), down(large.place(at), y)));
            }
            if !shelves.fresh_covers.is_empty() {
                y += large.height(shelves.fresh_covers.len()) + 26.0;
            }
            for (at, item) in shelves.fresh_items.iter().enumerate() {
                pieces.push((Piece::Picture(item.clone()), down(small.place(at), y)));
            }
        }
        let mut hung = Hung::new(pieces);
        hung.height = marks.iter().map(|(_, place)| place.max_y()).fold(hung.height, f64::max);
        Self { hung: Rc::new(hung), marks }
    }

    /// Both of your sections while there is nothing in them: low, and beside each other where there is room, so what Freshcoat
    /// brought can be seen. Returns where they end.
    fn nothing_yet(width: f64, marks: &mut Vec<(Mark, Rect)>) -> f64 {
        let is_beside = width >= 1100.0;
        let half = if is_beside { ((width - Self::HALVES) / 2.0).round() } else { width };
        let parts = [[Mark::Collections, Mark::New, Mark::NoCollections], [Mark::Pictures, Mark::Add, Mark::NoPictures]];
        let mut end = 0.0;
        for (at, [head, dashed, words]) in parts.into_iter().enumerate() {
            let (x, y) = match (at, is_beside) {
                (0, _) => (0.0, 0.0),
                (_, true) => (width - half, 0.0),
                (_, false) => (0.0, end + Self::BETWEEN),
            };
            marks.push((head, Rect::new(x, y, half, Self::HEAD)));
            let place = Rect::new(x, y + Self::HEAD, (half * 0.45).round().min(320.0), Self::LOW);
            marks.push((dashed, place));
            marks.push((words, beside(place, x + half)));
            end = place.max_y();
        }
        end
    }

    pub fn place(&self, of: Mark) -> Option<Rect> {
        self.marks.iter().find(|(mark, _)| *mark == of).map(|(_, place)| *place)
    }

    /// Whether what hangs is something else than before, or stands in another order: then it moves there.
    pub fn is_other(&self, before: &Self) -> bool {
        let showings = |plan: &Self| plan.hung.pieces.iter().map(|(piece, _)| piece.showing()).collect::<Vec<Showing>>();
        self.hung.pieces.len() != before.hung.pieces.len()
            || showings(self) != showings(before)
            || !self.marks.iter().map(|(mark, _)| mark).eq(before.marks.iter().map(|(mark, _)| mark))
    }
}
