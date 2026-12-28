//! Shapes and effects from files: one `.metal` file in the library's `Shapes` folder is one of them, readable by a person and
//! made to be read by a stranger's Mac. `head` reads what stands above the function, `rules` says what isn't allowed in it, and
//! `bounded` writes the text the graphics chip gets, in which nothing goes on for ever.

mod bounded;
mod came_in;
mod head;
mod last;
mod names;
mod registry;
mod rules;
mod shelf;
mod skeleton;
mod waiting;
mod words;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use bounded::{Bounded, LIMIT};
pub(crate) use came_in::came_in;
pub use head::Ground;
pub use last::{last_name, unfinished};
pub use registry::{Look, Own};
pub use shelf::{KeptShape, ShapeFile};
pub use skeleton::skeleton;
pub use waiting::WaitingShape;

use crate::{catalog::Param, effects::Tray, palette::Palette};

/// Something in a file that has to be changed before it can be used, or that would be better changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mistake {
    /// In the file, counted from 1. None: the file as a whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub says: String,
}

impl Mistake {
    pub fn at(line: u32, says: impl Into<String>) -> Self {
        Self { line: Some(line), says: says.into() }
    }

    pub fn whole(says: impl Into<String>) -> Self {
        Self { line: None, says: says.into() }
    }
}

impl fmt::Display for Mistake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "Line {line}: {}", self.says),
            None => f.write_str(&self.says),
        }
    }
}

/// A shape file that was read and keeps to the rules. Whether the graphics chip understands it is another question.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnFile {
    pub own: Own,
    pub is_effect: bool,
    pub title: &'static str,
    /// Who it is from, as they say themselves.
    pub by: Option<String>,
    pub about: Option<String>,
    pub params: &'static [Param],
    pub palettes: Vec<Palette>,
    pub ground: Ground,
    pub grain: Option<f32>,
    pub tray: Tray,
    /// It uses `M(…)`.
    pub moves: bool,
    pub text: String,
    /// Another text has another one.
    pub stamp: u64,
    /// What one pixel may cost at most, `LIMIT` or less. Whoever tried it knows how much it needs.
    pub limit: u32,
    /// How many times as long as an included one it took when it was tried. 0: nobody has.
    pub weight: f32,
    pub bounded: Bounded,
    /// The same with what stands in `M(…)`. None: there is nothing.
    pub moving: Option<Bounded>,
}

impl OwnFile {
    /// More than any shape needs. The longest included one has 2 KB.
    pub const MOST_BYTES: usize = 64 * 1024;

    /// `id` is the file's name without its end.
    pub fn read(id: &str, text: &str) -> Result<Self, Vec<Mistake>> {
        let own = Own::checked(id).ok_or_else(|| {
            vec![Mistake::whole(
                "The name of the file can have up to 60 letters, numbers, spaces and dashes, and no / : or . at its start.",
            )]
        })?;
        if text.len() > Self::MOST_BYTES {
            return Err(vec![Mistake::whole("A shape file can have up to 64 KB.")]);
        }
        let head = head::read(text)?;
        let stamp = stamp(text);
        let (bounded, moving) = bounded::read(text, head.is_effect).map_err(|mistake| vec![mistake])?;
        Ok(Self {
            own,
            is_effect: head.is_effect,
            title: registry::held(&came_in::title_beside(head.title, stamp)),
            by: head.by,
            about: head.about,
            params: registry::params(head.params),
            palettes: head.palettes,
            ground: head.ground,
            grain: head.grain,
            tray: head.tray,
            moves: moving.is_some(),
            text: text.to_owned(),
            stamp,
            limit: LIMIT,
            weight: 0.0,
            bounded,
            moving,
        })
    }
}

/// The functions a shape can use besides Metal's.
pub fn helpers() -> impl Iterator<Item = &'static str> {
    names::HELPERS.into_iter().map(|(name, _)| name)
}

/// The same for the same text, in every version and on every Mac.
pub fn stamp(text: &str) -> u64 {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(text.as_bytes());
    u64::from_be_bytes(std::array::from_fn(|at| digest[at]))
}

#[cfg(test)]
mod tests;
