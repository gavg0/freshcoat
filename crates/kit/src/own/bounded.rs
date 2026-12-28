//! The text of a shape as the graphics chip gets it: what can't change stands outside, the functions become members of
//! `own_Shape`, which counts what they cost. Every line keeps its number, so what the compiler says fits the file.

use std::ops::Range;

use super::{
    Mistake,
    rules::{self, Rules},
    words::{versions, without_comments},
};

/// What one pixel may cost, in words of an ordinary line. Of the included shapes Drops needs the most, 310 000, and most others
/// less than 15 000. A million pixels that all take everything keep an M3 Pro busy for a second and a half at most.
pub const LIMIT: u32 = 800_000;

/// The parts between which freshcoat-render writes its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bounded {
    /// Structs and constant values.
    pub outside: String,
    /// Functions.
    pub inside: String,
    /// The one the picture comes from.
    pub main: String,
}

/// The still picture and the one that moves, each read for itself.
pub fn read(text: &str, is_effect: bool) -> Result<(Bounded, Option<Bounded>), Mistake> {
    let (still, moving) = versions(without_comments(text))?;
    let still = rules::read(still, is_effect);
    let moving = moving.map(|code| rules::read(code, is_effect)).transpose()?;
    let still = still.map_err(|mut mistake| {
        if moving.is_some() {
            mistake.says.push_str(" That is how it reads without M(\u{2026}) and what stands in it, for the still picture.");
        }
        mistake
    })?;
    Ok((write(&still), moving.as_ref().map(write)))
}

fn write(rules: &Rules) -> Bounded {
    let Rules { code, added, outside, dropped, main, .. } = rules;
    let mut only_outside = String::with_capacity(code.len());
    let mut inside = String::with_capacity(code.len() * 2);
    let mut from = 0;
    let mut cuts: Vec<(&Range<usize>, bool)> =
        outside.iter().map(|range| (range, true)).chain(dropped.iter().map(|range| (range, false))).collect();
    cuts.sort_by_key(|(range, _)| range.start);
    for (range, is_outside) in cuts {
        only_outside.push_str(&blank(&code[from..range.start]));
        only_outside.push_str(&if is_outside { code[range.clone()].to_owned() } else { blank(&code[range.clone()]) });
        inside.push_str(&added.write(code, from..range.start));
        inside.push_str(&blank(&code[range.clone()]));
        from = range.end;
    }
    only_outside.push_str(&blank(&code[from..]));
    inside.push_str(&added.write(code, from..code.len()));
    Bounded { outside: only_outside, inside, main: main.clone() }
}

/// Only its line breaks and as much room.
fn blank(text: &str) -> String {
    text.chars().map(|c| if c == '\n' { '\n' } else { ' ' }).collect()
}
