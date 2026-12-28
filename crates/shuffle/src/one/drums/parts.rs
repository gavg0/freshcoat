//! What stands on the three drums, and how one part of a picture becomes another.

use freshcoat_kit::{Base, Dice, EffectKind, Layer, Palette, RGB, Recipe, ShapeKind, ShuffleOptions, ShuffleText, Shuffler};
use gpui::SharedString;

use crate::Held;

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Shape(ShapeKind),
    /// None: nothing on top.
    Effect(Option<EffectKind>),
    Colors([RGB; 5], SharedString),
}

/// Shapes and effects are shown without colours of their own.
const GREY: [RGB; 5] = [RGB::code(0x0B0B0C), RGB::code(0x37373A), RGB::code(0x77777B), RGB::code(0xBDBDBF), RGB::code(0xF2F2F2)];

pub fn items(of: Held) -> Vec<Item> {
    match of {
        Held::Shape => ShapeKind::all().into_iter().map(Item::Shape).collect(),
        Held::Effect => {
            let kinds = EffectKind::all().into_iter().filter(|kind| *kind != EffectKind::Text).map(Some);
            std::iter::once(None).chain(kinds).map(Item::Effect).collect()
        }
        Held::Colors => Palette::ALL.into_iter().map(|palette| Item::Colors(palette.colors, palette.title.into())).collect(),
    }
}

/// The effect a picture is known for. Words aren't one here.
pub fn effect(recipe: &Recipe) -> Option<EffectKind> {
    recipe.layers.iter().find(|layer| layer.is_on && layer.kind != EffectKind::Text).map(|layer| layer.kind)
}

pub fn place(items: &[Item], recipe: &Recipe) -> Option<usize> {
    items.iter().position(|item| match item {
        Item::Shape(shape) => recipe.shape().map(ShapeKind::as_listed) == Some(*shape),
        Item::Effect(kind) => effect(recipe) == *kind,
        Item::Colors(colors, _) => recipe.colors == *colors,
    })
}

impl Item {
    pub fn title(&self) -> SharedString {
        match self {
            Self::Shape(shape) => shape.title().into(),
            Self::Effect(None) => "Nothing".into(),
            Self::Effect(Some(kind)) => kind.title().into(),
            Self::Colors(_, title) => title.clone(),
        }
    }

    /// The drawing on its tile. Colours need none.
    pub fn drawing(&self) -> Option<Recipe> {
        let bare = |shape| {
            let options = ShuffleOptions { shape: Some(shape), ..bare(GREY) };
            Shuffler::recipe(&options, &mut Dice::new(if shape == ShapeKind::Trails { 4 } else { 3 }))
        };
        match self {
            Self::Shape(shape) => Some(bare(*shape)),
            Self::Effect(kind) => {
                let layers: Vec<Layer> = kind.iter().map(|kind| crate::pickers::fixed(*kind)).collect();
                let pour = Recipe::shaped(ShapeKind::Pour, [("scale", 0.58)], GREY).with_seed(54.4258);
                Some(pour.with_layers(layers).with_grain(0.03))
            }
            Self::Colors(..) => None,
        }
    }

    /// The picture with this part instead of its own. The same every time, so turning back and forth finds it again.
    pub fn applied(&self, to: &Recipe, wild: f32) -> Recipe {
        let mut made = to.clone();
        match self {
            Self::Shape(shape) => {
                let mut dice = dice(to, shape.raw_value());
                let options = ShuffleOptions { shape: Some(*shape), wild, ..bare(to.colors) };
                let fresh = Shuffler::recipe(&options, &mut dice);
                (made.base, made.seed, made.vignette) = (fresh.base, fresh.seed, fresh.vignette);
                if !effect(to).is_some_and(EffectKind::is_print) {
                    made.grain = fresh.grain;
                }
            }
            Self::Effect(kind) => {
                made.layers.retain(|layer| layer.kind == EffectKind::Text);
                if let Some(kind) = kind {
                    let mut dice = dice(to, kind.raw_value());
                    made.layers.insert(0, Shuffler::layer(*kind, wild, &mut dice));
                }
                let is_print = kind.is_some_and(EffectKind::is_print);
                made.grain = if is_print { 0.04 } else { to.shape().map_or(0.06, ShapeKind::standard_grain) };
            }
            Self::Colors(colors, _) => made.colors = *colors,
        }
        if !matches!(made.base, Base::Shape(..)) && matches!(self, Self::Shape(_)) {
            return to.clone();
        }
        made
    }
}

/// Others for every picture and every part, and the same ones each time.
fn dice(of: &Recipe, part: &str) -> Dice {
    Dice::new(u64::from(of.seed.to_bits()) ^ freshcoat_kit::own::stamp(part))
}

fn bare(colors: [RGB; 5]) -> ShuffleOptions {
    ShuffleOptions { colors: Some(colors), effects: Some(Vec::new()), text: ShuffleText::Off, wild: 0.0, shape: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_of_the_dice_stands_on_the_drums() {
        let mut dice = Dice::new(9);
        let drums = Held::ALL.map(items);
        for _ in 0..300 {
            let recipe = Shuffler::recipe(&ShuffleOptions::default(), &mut dice);
            assert!(drums.iter().all(|items| place(items, &recipe).is_some()));
        }
    }

    #[test]
    fn only_the_turned_part_changes() {
        let mut dice = Dice::new(5);
        for round in 0..60 {
            let recipe = Shuffler::recipe(&ShuffleOptions::default(), &mut dice);
            for of in Held::ALL {
                let items = items(of);
                let item = &items[round % items.len()];
                let made = item.applied(&recipe, 0.4);
                assert_eq!(place(&items, &made), Some(round % items.len()));
                for other in Held::ALL.into_iter().filter(|other| *other != of) {
                    let others = super::items(other);
                    assert_eq!(place(&others, &made), place(&others, &recipe));
                }
                let words = |recipe: &Recipe| recipe.layers.iter().any(|layer| layer.kind == EffectKind::Text);
                assert_eq!(words(&made), words(&recipe));
                let again = item.applied(&recipe, 0.4);
                assert!(again.base == made.base && again.colors == made.colors && again.seed == made.seed);
            }
        }
    }
}
