//! "Cobalt Rain": the colour of a picture, and what its style is called.

use super::colour::hue_in;
use crate::{palette::RGB, recipe::Recipe};

const PINKS: [&str; 6] = ["Rose", "Sorbet", "Cherry", "Peony", "Coral", "Blush"];
/// Up to this many degrees, these are the words for it.
const WORDS: [(f32, [&str; 6]); 13] = [
    (14.0, PINKS),
    (34.0, ["Ember", "Brick", "Signal", "Poppy", "Garnet", "Lacquer"]),
    (50.0, ["Rust", "Copper", "Clay", "Paprika", "Henna", "Flare"]),
    (78.0, ["Amber", "Honey", "Tangerine", "Apricot", "Marigold", "Resin"]),
    (110.0, ["Lemon", "Straw", "Brass", "Mustard", "Pollen", "Citron"]),
    (150.0, ["Moss", "Fern", "Lime", "Olive", "Meadow", "Reed"]),
    (185.0, ["Jade", "Mint", "Forest", "Pine", "Clover", "Basil"]),
    (225.0, ["Lagoon", "Petrol", "Teal", "Spruce", "Reef", "Tide"]),
    (250.0, ["Sky", "Harbour", "Glacier", "Lake", "Rainy", "Denim"]),
    (275.0, ["Cobalt", "Royal", "Ink", "Navy", "Midnight", "Lapis"]),
    (305.0, ["Iris", "Violet", "Plum", "Lilac", "Dusk", "Mauve"]),
    (340.0, ["Orchid", "Magenta", "Fuchsia", "Mulberry", "Beet", "Neon"]),
    (361.0, PINKS),
];
/// The same for pale ones: nobody calls a light pink "Paprika".
const PALE: [(f32, [&str; 6]); 6] = [
    (48.0, ["Blush", "Rose", "Peach", "Shell", "Powder", "Petal"]),
    (130.0, ["Butter", "Cream", "Vanilla", "Straw", "Sand", "Wheat"]),
    (225.0, ["Mint", "Sage", "Dew", "Celadon", "Aloe", "Lichen"]),
    (280.0, ["Sky", "Mist", "Glacier", "Cloud", "Ice", "Pearl"]),
    (340.0, ["Lilac", "Lavender", "Mauve", "Wisteria", "Heather", "Thistle"]),
    (361.0, ["Blush", "Rose", "Peach", "Shell", "Powder", "Petal"]),
];
/// From this lightness on, 0 to 1, a picture is a pale one.
const IS_PALE: f32 = 0.8;
const GREYS: [&str; 6] = ["Chalk", "Slate", "Coal", "Bone", "Linen", "Smoke"];
/// Before the colour, once every colour has its picture.
const MORE: [&str; 8] = ["Slow", "Deep", "Far", "Late", "Still", "Low", "Early", "Long"];

/// The longest that has room under the smallest picture, together with a colour.
const LONGEST: usize = 12;

/// The last word of a name that can stand after a colour. A longer name is a sentence, and its last word can be anything.
pub(super) fn noun(name: &str) -> Option<String> {
    const WORDS: usize = 3;
    if name.split_whitespace().filter(|word| word.chars().any(char::is_alphabetic)).count() > WORDS {
        return None;
    }
    let is_word = |word: &&str| (3..=LONGEST).contains(&word.chars().count()) && word.chars().all(char::is_alphabetic);
    let last = name.split_whitespace().rev().find(is_word)?;
    let mut letters = last.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect())
}

/// The first one nobody has. `lot` is where it begins, 0 to 1.
pub(super) fn name(picture: &Recipe, noun: &str, lot: f32, is_taken: impl Fn(&str) -> bool) -> String {
    let all: &[(f32, [&str; 6])] = if picture.colors.iter().map(RGB::lightness).sum::<f32>() / 5.0 < IS_PALE { &WORDS } else { &PALE };
    let words = hue_in(picture).map_or(&GREYS, |hue| all.iter().find(|(to, _)| hue < *to).map_or(&all[0].1, |(_, words)| words));
    let first = (lot * words.len() as f32) as usize;
    let word = |at: usize| words[(first + at) % words.len()];
    // "Rainy Rain" says nothing.
    let fits =
        |word: &&str| !noun.to_lowercase().starts_with(&word.to_lowercase()) && !word.to_lowercase().starts_with(&noun.to_lowercase());
    let best = (0..words.len()).map(word).find(fits).unwrap_or_else(|| word(0));
    let plain = (0..words.len()).map(word).filter(fits).map(|word| format!("{word} {noun}"));
    let more = (0..words.len() * MORE.len()).filter_map(|at| {
        let word = Some(word(at)).filter(fits)?;
        Some(format!("{} {word} {noun}", MORE[(first + at + at / words.len()) % MORE.len()]))
    });
    let counted = (2..).map(|count| format!("{best} {noun} {count}"));
    plain.chain(more).chain(counted).find(|name| !is_taken(name)).unwrap_or_default()
}
