//! The upper part of the menu: what is on, large, what it can do, and the collections as small pictures.

use std::cell::RefCell;

use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize};

use super::{
    item::Row,
    piece::{Kind, Pick, Piece},
};

/// As wide as three tiles need. The menu makes it wider when another row is longer.
const WIDE: f64 = 285.0;
const EDGE: f64 = 6.0;
/// The menu itself leaves the rest free above its first row.
const TOP: f64 = 1.0;
const GAP: f64 = 6.0;
const CARD: f64 = 138.0;
/// Where each display has its own.
const HALF_CARD: f64 = 104.0;
const BUTTON: f64 = 32.0;
const HEADING: f64 = 20.0;
const ALL: f64 = 84.0;
pub const TILE_PICTURE: f64 = 52.0;
const TILE: f64 = TILE_PICTURE + 19.0;
const COLUMNS: usize = 3;

#[derive(Clone, Default)]
pub struct Board {
    /// One, or one for each display. The first is the one the buttons are about.
    pub cards: Vec<Row>,
    /// The detail is what a button does in full.
    pub buttons: Vec<Row>,
    pub tiles: Vec<Row>,
    /// Leads to the collections that have no tile.
    pub all: Option<Row>,
}

impl Board {
    fn pieces(&self) -> Vec<(Kind, Row)> {
        let of = |kind, rows: &[Row]| rows.iter().map(|row| (kind, row.clone())).collect::<Vec<_>>();
        let mut all = of(Kind::Card, &self.cards);
        all.extend(of(Kind::Button, &self.buttons));
        if !self.tiles.is_empty() {
            all.push((Kind::Heading, Row::new("Collections", None)));
            all.extend(self.all.iter().map(|row| (Kind::Link, row.clone())));
            all.extend(of(Kind::Tile, &self.tiles));
        }
        all
    }
}

/// Where the pieces lie, from the top left, and how high all of it is.
fn places(kinds: &[Kind], wide: f64) -> (Vec<NSRect>, f64) {
    let count = |kind| kinds.iter().filter(|own| **own == kind).count();
    let inner = wide - 2.0 * EDGE;
    let part = |at: usize, of: usize, y: f64, high: f64| {
        let each = (inner - GAP * (of - 1) as f64) / of as f64;
        // On whole pixels, or the edges of the pictures blur.
        let x = |at: usize| ((each + GAP) * at as f64 * 2.0).round() / 2.0;
        NSRect::new(NSPoint::new(EDGE + x(at), y), NSSize::new((each * 2.0).round() / 2.0, high))
    };
    let mut all = Vec::with_capacity(kinds.len());
    let mut y = TOP;
    let cards = count(Kind::Card);
    let high = if cards > 1 { HALF_CARD } else { CARD };
    for at in 0..cards {
        let is_alone = at % 2 == 0 && at + 1 == cards;
        all.push(if is_alone { part(0, 1, y, high) } else { part(at % 2, 2, y, high) });
        if at % 2 == 1 || is_alone {
            y += high + GAP;
        }
    }
    let buttons = count(Kind::Button);
    all.extend((0..buttons).map(|at| part(at, buttons, y, BUTTON)));
    if buttons > 0 {
        y += BUTTON + GAP;
    }
    let tiles = count(Kind::Tile);
    if tiles > 0 {
        y += GAP;
        all.push(NSRect::new(NSPoint::new(EDGE, y), NSSize::new(inner - ALL, HEADING)));
        if count(Kind::Link) > 0 {
            all.push(NSRect::new(NSPoint::new(EDGE + inner - ALL, y), NSSize::new(ALL, HEADING)));
        }
        y += HEADING + 4.0;
        for at in 0..tiles {
            all.push(part(at % COLUMNS, COLUMNS, y + (at / COLUMNS) as f64 * (TILE + GAP), TILE));
        }
        y += tiles.div_ceil(COLUMNS) as f64 * (TILE + GAP);
    }
    (all, y)
}

pub struct Laid {
    pieces: RefCell<Vec<Retained<Piece>>>,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements that aren't met here, and nothing here implements Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "FreshcoatMenuBoard"]
    #[ivars = Laid]
    pub struct BoardView;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for BoardView {}

    impl BoardView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: the signature is NSView's.
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.lay();
        }
    }
);

impl BoardView {
    pub fn new(board: &Board, pick: Pick, main: MainThreadMarker) -> Retained<Self> {
        let pieces: Vec<_> = board.pieces().into_iter().map(|(kind, row)| Piece::new(kind, row, pick.clone(), main)).collect();
        let kinds: Vec<_> = pieces.iter().map(|piece| piece.kind()).collect();
        let (_, high) = places(&kinds, WIDE);
        let this = Self::alloc(main).set_ivars(Laid { pieces: RefCell::new(pieces) });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WIDE, high));
        // SAFETY: the signature is NSView's.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        for piece in this.ivars().pieces.borrow().iter() {
            this.addSubview(piece);
        }
        this.lay();
        this
    }

    fn lay(&self) {
        let pieces = self.ivars().pieces.borrow();
        let kinds: Vec<_> = pieces.iter().map(|piece| piece.kind()).collect();
        for (piece, place) in pieces.iter().zip(places(&kinds, self.bounds().size.width).0) {
            piece.setFrame(place);
        }
    }

    /// Shows something else while the menu is open. False when that has other pieces.
    pub fn renew(&self, board: &Board) -> bool {
        let (next, pieces) = (board.pieces(), self.ivars().pieces.borrow());
        let is_same = next.len() == pieces.len() && next.iter().zip(pieces.iter()).all(|((kind, _), piece)| *kind == piece.kind());
        if is_same {
            next.into_iter().zip(pieces.iter()).for_each(|((_, row), piece)| piece.renew(row));
            self.hint();
        }
        is_same
    }

    /// The first card says what the button under the pointer does.
    pub fn hint(&self) {
        let pieces = self.ivars().pieces.borrow();
        let said = pieces.iter().find_map(|piece| piece.hint());
        if let Some(card) = pieces.first().filter(|piece| piece.kind() == Kind::Card) {
            card.say(said);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(cards: usize, buttons: usize, tiles: usize) -> Vec<Kind> {
        let mut all = vec![Kind::Card; cards];
        all.extend(vec![Kind::Button; buttons]);
        if tiles > 0 {
            all.extend([Kind::Heading, Kind::Link]);
            all.extend(vec![Kind::Tile; tiles]);
        }
        all
    }

    #[test]
    fn everything_has_a_place_of_its_own() {
        for (cards, buttons, tiles) in [(1, 3, 6), (2, 3, 6), (3, 3, 4), (1, 0, 0), (1, 3, 1)] {
            for wide in [WIDE, 340.0] {
                let kinds = kinds(cards, buttons, tiles);
                let (all, high) = places(&kinds, wide);
                assert_eq!(all.len(), kinds.len());
                for (at, a) in all.iter().enumerate() {
                    let (right, low) = (a.origin.x + a.size.width, a.origin.y + a.size.height);
                    assert!(a.origin.x >= EDGE && right <= wide - EDGE + 0.5 && low <= high - EDGE + 0.5, "{a:?} in {wide}x{high}");
                    for b in &all[at + 1..] {
                        let apart = right <= b.origin.x || b.origin.x + b.size.width <= a.origin.x || low <= b.origin.y;
                        assert!(apart, "{a:?} lies on {b:?}");
                    }
                }
            }
        }
    }
}
