//! What a window full of moving pictures shows in one frame: a picture, how the next one takes its place, a hand that bends it.

use std::sync::Arc;

use freshcoat_kit::Recipe;

use crate::Card;

/// How a picture takes the place of another over the whole window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Way {
    /// Slats of glass turn over one after the other and bend what is behind them.
    Glass,
    /// The next one opens from a place, with a lens for an edge.
    Ring,
    /// It blows away, speck by speck.
    Grain,
    /// It runs down, and the next one was behind it.
    Melt,
    /// Bands pull apart, each its own way.
    Slices,
    /// A drop of colour soaks into it from a place. For one picture in two colours: both are mixed at the edge.
    Soak,
    /// Wet paint runs over it from the right, with a glossy edge in waves. Of the place, x is how far the waves have gone, in turns,
    /// and y where the largest one hangs.
    Coat,
    /// The next one is pulled over it from the right like a sheet of wet paint, with an edge that leans. Of the place, x is where its
    /// small waves begin, in turns.
    Pull,
}

/// What can lie over the whole window. Places are shares of the window, with y going down.
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Black,
    /// Nothing: what is under the window's film can be seen.
    Clear,
    /// The grey of a desktop nobody looks after.
    Grey,
    /// It moves as it does on the lock screen.
    Picture(Arc<Recipe>),
    /// Upright strips next to each other, each with a picture of its own. What they leave open shows the face under them.
    Strips(Box<Face>, Vec<Strip>),
    /// The last frame that was drawn, standing still. For a change that comes before the last one has ended.
    Held,
}

/// A part of the window with its own picture. The picture is drawn as large as the window and seen through the strip.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub recipe: Arc<Recipe>,
    pub left: f32,
    pub right: f32,
    /// How far the picture is moved to the right behind it.
    pub shift: f32,
    /// How much of its height is there, 0..1.
    pub comes: f32,
    pub from_above: bool,
}

/// One face on its way over another.
#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    pub to: Face,
    pub way: Way,
    /// 0..1, and it can go back. 0 is exactly the one before, 1 exactly the next one.
    pub done: f32,
    /// Where a ring opens and a drop falls.
    pub at: [f32; 2],
}

/// The hand under the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bend {
    pub at: [f32; 2],
    /// 0 is no hand, 1 a whole one.
    pub strength: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub face: Face,
    pub passage: Option<Passage>,
    pub bend: Bend,
    /// Over everything, the last one on top.
    pub cards: Vec<Card>,
}

/// `done` of a coat whose edge is at this share of a window of that shape, without its waves.
pub fn coated(share: f32, aspect: f32) -> f32 {
    let [from, to] = [aspect + COAT[0], -aspect - COAT[1]];
    ((share * 2.0 - 1.0) * aspect - from) / (to - from)
}

/// How far beside the window a coat begins and ends, in halves of its height: `coat` in film.metal has the same.
const COAT: [f32; 2] = [0.75, 0.5];

/// `done` of a pull whose edge is at this share of a window of that shape, half way down.
pub fn pulled(share: f32, aspect: f32) -> f32 {
    0.5 - (share * 2.0 - 1.0) * aspect / (2.0 * (aspect + PULL))
}

/// The same for `pull`, at both sides.
const PULL: f32 = 0.6;

impl Shot {
    pub fn of(face: Face) -> Self {
        Self { face, passage: None, bend: Bend::default(), cards: Vec::new() }
    }
}
