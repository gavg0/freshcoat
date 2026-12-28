//! Moving, resizing and widening the words of a poster. Everything is in shares of the display, y down; `display` only gives
//! the shape.

use std::ops::RangeInclusive;

use freshcoat_kit::{Align, Rect, Size, TextBlock, TypeFace};
use unicode_segmentation::UnicodeSegmentation;

pub const SIZES: RangeInclusive<f32> = 0.01..=1.6;
pub const WIDTHS: RangeInclusive<f32> = 50.0..=150.0;
pub const SPACINGS: RangeInclusive<f32> = -0.1..=1.0;

/// A place on the display.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
}

impl Spot {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Where `unit` (0…1) lies in `area`.
    pub fn of(area: &Rect, unit: Spot) -> Self {
        Self::new(area.x + area.width * unit.x, area.y + area.height * unit.y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Handle {
    TopLeft,
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Handle {
    pub const ALL: [Self; 8] =
        [Self::TopLeft, Self::Top, Self::TopRight, Self::Left, Self::Right, Self::BottomLeft, Self::Bottom, Self::BottomRight];

    /// Where it sits on the box, 0…1.
    pub fn unit(self) -> Spot {
        match self {
            Self::TopLeft => Spot::new(0.0, 0.0),
            Self::Top => Spot::new(0.5, 0.0),
            Self::TopRight => Spot::new(1.0, 0.0),
            Self::Left => Spot::new(0.0, 0.5),
            Self::Right => Spot::new(1.0, 0.5),
            Self::BottomLeft => Spot::new(0.0, 1.0),
            Self::Bottom => Spot::new(0.5, 1.0),
            Self::BottomRight => Spot::new(1.0, 1.0),
        }
    }

    /// What stays where it is while this one is dragged.
    pub fn anchor(self) -> Spot {
        let unit = self.unit();
        Spot::new(1.0 - unit.x, 1.0 - unit.y)
    }
}

/// A vertical line at this x, a horizontal one at this y.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Guides {
    pub x: Option<f64>,
    pub y: Option<f64>,
}

// Moving

/// Moves by `delta` and lets the box catch on the middle and the thirds when it comes closer than `reach` (a share of the
/// display's width and height). A reach of zero doesn't catch.
pub fn moved(block: &TextBlock, delta: Spot, display: Size, reach: Spot) -> (TextBlock, Guides) {
    let area = block.frame(display);
    let x = catching(area.x + delta.x, area.max_x() + delta.x, reach.x);
    let y = catching(area.y + delta.y, area.max_y() + delta.y, reach.y);
    let mut copy = block.clone();
    copy.x += (delta.x + x.map_or(0.0, |(_, shift)| shift)) as f32;
    copy.y += (delta.y + y.map_or(0.0, |(_, shift)| shift)) as f32;
    (kept(&copy, display), Guides { x: x.map(|(line, _)| line), y: y.map(|(line, _)| line) })
}

/// The line it catches on, and how far that is.
fn catching(low: f64, high: f64, reach: f64) -> Option<(f64, f64)> {
    let middle = (low + high) / 2.0;
    let thirds = [1.0 / 3.0, 2.0 / 3.0].into_iter().flat_map(|line| [(line, middle), (line, low), (line, high)]);
    let near = [(0.5, middle)].into_iter().chain(thirds).map(|(line, at)| (line, line - at)).filter(|(_, shift)| shift.abs() < reach);
    near.min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
}

/// Always leaves a corner of the words on the display, so they can't be lost.
pub fn kept(block: &TextBlock, display: Size) -> TextBlock {
    const EDGE: f64 = 0.04;
    let mut copy = block.clone();
    let area = block.frame(display);
    if area.width > 0.0 {
        copy.x += ((EDGE - area.max_x()).max(0.0) - (area.x - (1.0 - EDGE)).max(0.0)) as f32;
        copy.y += ((EDGE - area.max_y()).max(0.0) - (area.y - (1.0 - EDGE)).max(0.0)) as f32;
    }
    copy
}

// Resizing

/// A handle dragged to `to`. Corners, top and bottom change the size; the sides make the words wider: Anybody through its
/// own width, the other faces through the space between letters. The opposite side stays put.
pub fn dragged(block: &TextBlock, handle: Handle, to: Spot, display: Size) -> TextBlock {
    let area = block.frame(display);
    if area.width <= 0.0 || area.height <= 0.0 {
        return block.clone();
    }
    let (unit, opposite) = (handle.unit(), handle.anchor());
    let anchor = Spot::of(&area, opposite);
    if block.align != Align::Upright && matches!(handle, Handle::Left | Handle::Right) {
        let way = if handle == Handle::Left { -1.0 } else { 1.0 };
        return pinned(&widened(block, ((to.x - anchor.x) * way).max(0.01), display), opposite, anchor, display);
    }
    // How far the corner is from its anchor along the box's diagonal, in display units.
    let reach = ((to.x - anchor.x) * display.width, (to.y - anchor.y) * display.height);
    let old = ((unit.x - opposite.x) * area.width * display.width, (unit.y - opposite.y) * area.height * display.height);
    let scale = (reach.0 * old.0 + reach.1 * old.1) / (old.0 * old.0 + old.1 * old.1).max(1e-9);
    let copy = TextBlock { size: held(block.size * scale.max(0.0) as f32, &SIZES), ..block.clone() };
    pinned(&copy, opposite, anchor, display)
}

fn held(value: f32, range: &RangeInclusive<f32>) -> f32 {
    value.clamp(*range.start(), *range.end())
}

/// A new size around the box's middle: the slider doesn't push the words off their place.
pub fn sized(block: &TextBlock, size: f32, display: Size) -> TextBlock {
    holding(block, display, |copy| copy.size = held(size, &SIZES))
}

fn widened(block: &TextBlock, width: f64, display: Size) -> TextBlock {
    let is_anybody = block.face == TypeFace::Anybody;
    solved(if is_anybody { WIDTHS } else { SPACINGS }, width, |value| {
        let mut copy = block.clone();
        *(if is_anybody { &mut copy.width } else { &mut copy.spacing }) = value;
        let width = copy.frame(display).width;
        (copy, width)
    })
}

/// Halves the range until the box has the wanted length: a face's own metrics have no formula.
fn solved(range: RangeInclusive<f32>, target: f64, measure: impl Fn(f32) -> (TextBlock, f64)) -> TextBlock {
    let (mut low, mut high) = range.into_inner();
    let widest = measure(high);
    if widest.1 <= target {
        return widest.0;
    }
    let narrowest = measure(low);
    if narrowest.1 >= target {
        return narrowest.0;
    }
    for _ in 0..12 {
        let middle = (low + high) / 2.0;
        *(if measure(middle).1 < target { &mut low } else { &mut high }) = middle;
    }
    measure((low + high) / 2.0).0
}

/// Shifts the block so that a point of its box (0…1) sits at `place` again.
fn pinned(block: &TextBlock, unit: Spot, place: Spot, display: Size) -> TextBlock {
    let area = block.frame(display);
    let mut copy = block.clone();
    if area.width > 0.0 {
        let now = Spot::of(&area, unit);
        copy.x += (place.x - now.x) as f32;
        copy.y += (place.y - now.y) as f32;
    }
    copy
}

/// Any change of type with the box held by the edge the words are aligned to.
pub fn holding(block: &TextBlock, display: Size, edit: impl FnOnce(&mut TextBlock)) -> TextBlock {
    let area = block.frame(display);
    let side = match block.align {
        Align::Left => 0.0,
        Align::Right => 1.0,
        Align::Center | Align::Upright => 0.5,
    };
    let unit = Spot::new(side, 0.5);
    let mut copy = block.clone();
    edit(&mut copy);
    if area.width > 0.0 { pinned(&copy, unit, Spot::of(&area, unit), display) } else { copy }
}

/// Another alignment without the words jumping. Turning them upright (or back) also makes them fit.
pub fn aligned(block: &TextBlock, align: Align, display: Size) -> TextBlock {
    let area = block.frame(display);
    let mut copy = TextBlock { align, ..block.clone() };
    if align == block.align || area.width <= 0.0 {
        return copy;
    }
    if (align == Align::Upright) == (block.align == Align::Upright) {
        return pinned(&copy, Spot::default(), Spot::new(area.x, area.y), display);
    }
    let turned = copy.frame(display);
    copy.size *= (0.9 / turned.height.max(0.01)).min(0.94 / turned.width.max(0.01)).min(1.0) as f32;
    let middle = Spot::new(0.5, 0.5);
    inside(&pinned(&copy, middle, Spot::of(&area, middle), display), display)
}

/// Pushes a box that would fit back onto the display.
fn inside(block: &TextBlock, display: Size) -> TextBlock {
    let area = block.frame(display);
    let held = |at: f64, length: f64| at.max(0.03).min((0.97 - length).max(0.03));
    pinned(block, Spot::default(), Spot::new(held(area.x, area.width), held(area.y, area.height)), display)
}

// Writing

/// How many letters there are, as you count them.
pub fn count(words: &str) -> usize {
    words.graphemes(true).count()
}

/// Where the caret goes before the letter at `offset`, in shares of the display. The renderer draws the words, so this
/// measures the same lines it draws.
pub fn caret(block: &TextBlock, offset: usize, display: Size) -> Rect {
    let lines: Vec<&str> = block.words.split('\n').collect();
    let (mut line, mut column) = (0, offset);
    while line < lines.len() - 1 && column > count(lines[line]) {
        column -= count(lines[line]) + 1;
        line += 1;
    }
    let length = count(lines[line]);
    let column = column.min(length);
    let size = f64::from(block.size);
    let (x, y, spacing) = (f64::from(block.x), f64::from(block.y), f64::from(block.spacing));
    let points = size * display.height;
    if block.align == Align::Upright {
        let left = x - line as f64 * points * 1.5 / display.width;
        let width = points / display.width;
        return Rect::new(left - width / 2.0, y + column as f64 * size * (1.06 + spacing), width, 0.0);
    }
    // The letter height of the face, from a letter that has all of it.
    let letter = with_words(block, "H").frame(display);
    let lead = if block.size < 0.05 { 1.35 } else { 0.93 };
    let whole = measure(lines[line], block, display);
    let before: String = lines[line].graphemes(true).take(column).collect();
    let start = match block.align {
        Align::Center => x - whole / 2.0,
        Align::Right => x - whole,
        Align::Left | Align::Upright => x,
    };
    let kern = if column == 0 || column == length { 0.0 } else { spacing * points / display.width };
    let at = start + measure(&before, block, display) + kern / 2.0;
    Rect::new(at, letter.y + line as f64 * size * lead, 0.0, letter.height)
}

fn with_words(block: &TextBlock, words: &str) -> TextBlock {
    TextBlock { words: words.to_owned(), ..block.clone() }
}

fn measure(text: &str, block: &TextBlock, display: Size) -> f64 {
    if text.is_empty() { 0.0 } else { with_words(block, text).frame(display).width }
}

/// The caret place nearest to a click.
pub fn offset(block: &TextBlock, near: Spot, display: Size) -> usize {
    let distance = |area: &Rect| {
        let across = (area.mid_x() - near.x) * display.width;
        // Lines first: a click past the end of a short line stays on that line.
        let down = (area.y - near.y).max(near.y - area.max_y()).max(0.0) * display.height;
        down * 40.0 + across.abs()
    };
    let places = (0..=count(&block.words)).map(|at| (at, distance(&caret(block, at, display))));
    places.min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |(at, _)| at)
}

/// The part of `area` that lies on the stage. Of one beside it, the edge it is nearest to.
pub fn within(area: Rect, stage: Size) -> Rect {
    let (left, right) = (area.x.clamp(0.0, stage.width), area.max_x().clamp(0.0, stage.width));
    let (top, bottom) = (area.y.clamp(0.0, stage.height), area.max_y().clamp(0.0, stage.height));
    Rect::new(left, top, right - left, bottom - top)
}
