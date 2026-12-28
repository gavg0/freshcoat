//! Which pictures come: first some picked ones, then new ones nobody has seen.

use std::sync::Arc;

use freshcoat_kit::{
    Dice, EffectKind, Layer, Palette, RandomNumberGenerator, Recipe, ShapeKind, ShuffleOptions, ShuffleText, Shuffler, Starters,
};

/// The first one is the paint of the scene before.
const PICKED: [&str; 13] = [
    "starter-cobalt-pour",
    "starter-rose-metal",
    "starter-ember-pour",
    "starter-petrol",
    "starter-wet-asphalt",
    "starter-copper-sheet",
    "starter-reeded-sheets",
    "starter-pilot-light",
    "starter-night-chrome",
    "starter-blue-sheets",
    ORCHID,
    "starter-jade",
    "starter-black-chrome",
];
const ORCHID: &str = "orchid-pools";

type Kind = (ShapeKind, &'static [EffectKind], &'static [Palette]);

/// What new ones are made of. Everything else the kit can throw is either too pale for the words on it or too quiet next to the
/// picked ones. Each has three palettes or more: one is left that the last two pictures didn't have.
const KINDS: [Kind; 6] = [
    (ShapeKind::Pour, &[EffectKind::Reeded], &[Palette::RING, Palette::COBALT, Palette::ORCHID, Palette::LAGOON, Palette::PLUM]),
    (ShapeKind::Cloth, &[], &[Palette::EMBER, Palette::COBALT, Palette::LAGOON, Palette::PLUM, Palette::GOLDEN]),
    (ShapeKind::Foil, &[], &[Palette::FOIL, Palette::PLUM, Palette::EMBER, Palette::LAGOON]),
    (ShapeKind::Flame, &[EffectKind::Reeded, EffectKind::Spray], &[Palette::FLARE, Palette::RING, Palette::PLUM, Palette::COBALT]),
    (ShapeKind::Sheets, &[EffectKind::Reeded], &[Palette::PLUM, Palette::EMBER, Palette::COBALT, Palette::LAGOON]),
    (ShapeKind::Pools, &[EffectKind::Reeded], &[Palette::EMBER, Palette::COBALT, Palette::RING]),
];

pub struct Pictures {
    count: usize,
    dice: Dice,
    /// The last two, so the next one looks like neither.
    lately: [Option<(ShapeKind, &'static str)>; 2],
    /// Seen for a moment only.
    again: Vec<Arc<Recipe>>,
}

impl Pictures {
    pub fn new(dice: Dice) -> Self {
        Self { count: 0, dice, lately: [None; 2], again: Vec::new() }
    }

    pub fn next(&mut self) -> Arc<Recipe> {
        if let Some(again) = self.again.pop() {
            return again;
        }
        let picked = PICKED.get(self.count).and_then(|id| picked(id));
        self.count += 1;
        Arc::new(picked.unwrap_or_else(|| self.made()))
    }

    /// Comes next once more.
    pub fn put_back(&mut self, recipe: Arc<Recipe>) {
        self.again.push(recipe);
    }

    fn made(&mut self) -> Recipe {
        let lately = self.lately;
        let is_new = |shape: ShapeKind| lately.iter().flatten().all(|(known, _)| *known != shape);
        let has_new_colors = |palette: &&Palette| lately.iter().flatten().all(|(_, known)| *known != palette.id);
        let kinds: Vec<&Kind> = KINDS.iter().filter(|(shape, ..)| is_new(*shape)).collect();
        let (shape, effects, palettes) = kinds[self.dice.below(kinds.len() as u64) as usize];
        let palettes: Vec<&Palette> = palettes.iter().filter(has_new_colors).collect();
        let palette = palettes[self.dice.below(palettes.len() as u64) as usize];
        self.lately = [Some((*shape, palette.id)), lately[0]];
        let options = ShuffleOptions {
            shape: Some(*shape),
            colors: Some(palette.colors),
            effects: Some(effects.to_vec()),
            text: ShuffleText::Off,
            wild: 0.4,
        };
        Shuffler::recipe(&options, &mut self.dice)
    }
}

fn picked(id: &str) -> Option<Recipe> {
    if id == ORCHID {
        let grain = Layer::with(EffectKind::Spray, [("amount", 0.8)]);
        return Some(Recipe::shaped(ShapeKind::Pools, [], Palette::ORCHID.colors).with_seed(15.8).with_layers([grain]));
    }
    Starters::pictures().iter().find(|picture| picture.id == id).map(|picture| picture.recipe.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picked_ones_are_all_there_and_one_that_is_put_back_comes_again() {
        assert!(PICKED.iter().all(|id| picked(id).is_some()));
        let mut pictures = Pictures::new(Dice::new(1));
        let two = [pictures.next(), pictures.next()];
        pictures.put_back(two[0].clone());
        assert!(pictures.next() == two[0] && !two.contains(&pictures.next()));
    }

    #[test]
    fn afterwards_every_one_is_new_and_looks_like_neither_of_the_two_before() {
        let mut pictures = Pictures::new(Dice::new(7));
        (0..PICKED.len()).for_each(|_| _ = pictures.next());
        let new: Vec<Arc<Recipe>> = (0..60).map(|_| pictures.next()).collect();
        for (i, recipe) in new.iter().enumerate() {
            assert!(!new[..i].contains(recipe));
            assert!(!recipe.layers.iter().any(|layer| layer.kind == EffectKind::Text));
            let near = &new[i.saturating_sub(2)..i];
            assert!(near.iter().all(|other| other.shape() != recipe.shape() && other.colors != recipe.colors), "{i}");
        }
    }

    #[test]
    fn what_nobody_wants_never_comes() {
        assert!(KINDS.iter().all(|(shape, ..)| !matches!(shape, ShapeKind::Petals | ShapeKind::Halo)));
    }
}
