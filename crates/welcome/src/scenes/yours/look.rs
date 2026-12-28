//! What can be made of the picture: other colours, and with the glass over it or without.

use std::sync::Arc;

use freshcoat_kit::{EffectKind, Layer, Palette, RGB, Recipe};

const fn colors(c: [u32; 5]) -> [RGB; 5] {
    [RGB::code(c[0]), RGB::code(c[1]), RGB::code(c[2]), RGB::code(c[3]), RGB::code(c[4])]
}

pub const DROPS: usize = 5;
/// Where its own colours hang.
pub const OWN: usize = 2;
const OTHERS: [[RGB; 5]; 5] = [
    Palette::EMBER.colors,
    Palette::COBALT.colors,
    colors([0x04120C, 0x0B4028, 0x17824C, 0x9BE070, 0xF0FFE0]),
    Palette::GOLDEN.colors,
    Palette::PLUM.colors,
];

#[derive(Clone, Debug)]
pub struct Look {
    own: Arc<Recipe>,
    /// Each colour without the glass and with it.
    pictures: [[Arc<Recipe>; 2]; DROPS],
}

impl Look {
    pub fn new(own: Arc<Recipe>) -> Self {
        let mut others = OTHERS.into_iter().filter(|colors| *colors != own.colors);
        let pictures = std::array::from_fn(|index| {
            let colors = if index == OWN { own.colors } else { others.next().expect("one more than is needed") };
            [false, true].map(|has_glass| Arc::new(with_glass(Recipe { colors, ..(*own).clone() }, has_glass)))
        });
        Self { own, pictures }
    }

    pub fn own(&self) -> &Arc<Recipe> {
        &self.own
    }

    pub fn picture(&self, drop: usize, has_glass: bool) -> Arc<Recipe> {
        self.pictures[drop][usize::from(has_glass)].clone()
    }
}

fn with_glass(mut recipe: Recipe, has_glass: bool) -> Recipe {
    let is_glass = |layer: &Layer| layer.kind == EffectKind::Reeded;
    if !has_glass {
        recipe.layers.retain(|layer| !is_glass(layer));
    } else if !recipe.layers.iter().any(|layer| is_glass(layer) && layer.is_on) {
        // Over everything: it bends all that is under it.
        recipe.layers.push(Layer::with(EffectKind::Reeded, [("amount", 0.56), ("count", 13.0), ("angle", 0.0)]));
    }
    recipe
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenes::starter;

    #[test]
    fn its_own_colours_hang_in_the_middle_and_no_other_drop_has_them() {
        for id in ["starter-rose-metal", "starter-ember-pour", "starter-blue-sheets", "starter-jade"] {
            let own = starter(id).expect("a starter");
            let look = Look::new(own.clone());
            let colors: Vec<_> = (0..DROPS).map(|drop| look.picture(drop, false).colors).collect();
            assert_eq!(colors[OWN], own.colors);
            assert!((0..DROPS).all(|drop| drop == OWN || colors[drop] != own.colors));
            let has_glass = own.layers.iter().any(|layer| layer.kind == EffectKind::Reeded);
            assert_eq!(look.picture(OWN, has_glass), own, "{id}");
            assert_ne!(look.picture(OWN, !has_glass), own, "{id}");
        }
    }
}
