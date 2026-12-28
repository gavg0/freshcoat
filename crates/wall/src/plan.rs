//! Where the pictures of a collection are in its tile.

use freshcoat_kit::{Mode, Rect, Size};

use crate::{hung::Rows, shelf::Cover, wall::Face};

/// Between the pictures of one collection.
pub const INNER: f64 = 3.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Home shows one large.
    pub large: Option<Rect>,
    /// The others, in the order of `Cover::slots`. In the Library that is all of them.
    pub tiles: Vec<Rect>,
    /// They are parts of one picture as wide as all of them together: the lights of a day.
    pub is_one: bool,
}

impl Plan {
    pub fn new(cover: &Cover, face: Face, size: Size, pointed: Option<usize>) -> Self {
        let count = cover.slots.len();
        let is_sun = cover.collection.mode == Mode::Sun;
        match face {
            _ if count == 0 => Self::default(),
            Face::Home if count == 1 => Self { large: Some(whole(size)), ..Self::default() },
            // Two or three would be cut to thin stripes in a strip, so they stand beside it.
            Face::Home if count < 4 => {
                let width = (size.width * 0.68).round();
                let side = Size::new(size.width - width - INNER, size.height);
                let turned = beside(count - 1, Size::new(side.height, side.width), INNER, None);
                let tiles = turned.into_iter().map(|tile| Rect::new(width + INNER, tile.x, side.width, tile.width)).collect();
                Self { large: Some(Rect::new(0.0, 0.0, width, size.height)), tiles, is_one: false }
            }
            Face::Home => {
                let low = (size.height * 0.24).round();
                let high = size.height - low - INNER;
                let tiles = beside(count - 1, Size::new(size.width, low), INNER, None);
                let tiles = tiles.into_iter().map(|tile| Rect { y: high + INNER, ..tile }).collect();
                Self { large: Some(Rect::new(0.0, 0.0, size.width, high)), tiles, is_one: false }
            }
            Face::Library => {
                let size = Size::new(size.width, (size.height - Rows::WORDS).max(1.0));
                let shown = if is_sun { count } else { count.min(4) };
                Self { large: None, tiles: beside(shown, size, if is_sun { 0.0 } else { INNER }, pointed), is_one: is_sun }
            }
        }
    }

    /// The picture under the pointer, as its place in `Cover::slots`. A widened one stays under it, so nothing flickers.
    pub fn index(&self, x: f64, y: f64) -> Option<usize> {
        let first = usize::from(self.large.is_some());
        let is_in = |tile: &Rect| {
            let (right, foot) = (tile.max_x() + INNER, tile.max_y() + INNER);
            x >= tile.min_x() && x < right && y >= tile.min_y() && y < foot
        };
        let found = self.tiles.iter().rposition(is_in).filter(|_| self.tiles.len() + first > 1)?;
        Some(found + first)
    }

    /// The part that opens into the collection's page.
    pub fn front(&self, size: Size) -> Rect {
        self.large.unwrap_or_else(|| match (self.tiles.first(), self.tiles.last()) {
            (Some(first), Some(last)) => Rect::new(0.0, 0.0, last.max_x(), first.max_y()),
            _ => whole(size),
        })
    }
}

fn whole(size: Size) -> Rect {
    Rect::new(0.0, 0.0, size.width, size.height)
}

/// Upright ones that fill a size on whole points. The one pointed at is wider and the others give way.
fn beside(count: usize, size: Size, gap: f64, pointed: Option<usize>) -> Vec<Rect> {
    let weight = |index: usize| if Some(index) == pointed && count > 1 { 1.9 } else { 1.0 };
    let all: f64 = (0..count).map(weight).sum();
    let unit = (size.width - gap * count.saturating_sub(1) as f64) / all.max(1.0);
    let mut x = 0.0;
    (0..count)
        .map(|index| {
            let wide = unit * weight(index);
            let start = f64::round(x);
            let end = if index == count - 1 { size.width } else { (x + wide).round() };
            x += wide + gap;
            Rect::new(start, 0.0, (end - start).max(0.0), size.height)
        })
        .collect()
}
