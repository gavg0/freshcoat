//! Walls the `Shuffler` has no call for: more of one picture, and other finishes for a photo.

use freshcoat_kit::{
    Base, EffectKind, Layer, Palette, PhotoBase, RandomNumberGenerator, Recipe, ShuffleOptions, ShuffleText, Shuffler, Tray,
};

use crate::WallGrid;

pub type Named = (&'static str, Recipe);

fn any_seed(dice: &mut impl RandomNumberGenerator) -> f32 {
    (dice.float(1.0..=60.0) * 100.0).round() / 100.0
}

/// Same shape, palette, effects and words; everything a slider sets is new. A plain photo gets other crops.
pub fn like(recipe: &Recipe, wild: f32, dice: &mut impl RandomNumberGenerator) -> Recipe {
    let has_effect = recipe.layers.iter().any(|layer| layer.is_on && layer.kind != EffectKind::Text);
    if recipe.photo().is_some() && !has_effect {
        return Shuffler::new_shape(recipe, dice);
    }
    let mut copy = recipe.clone();
    match recipe.shape() {
        Some(shape) => {
            let options =
                ShuffleOptions { shape: Some(shape), colors: Some(recipe.colors), effects: Some(Vec::new()), text: ShuffleText::Off, wild };
            let fresh = Shuffler::recipe(&options, dice);
            (copy.base, copy.seed) = (fresh.base, fresh.seed);
        }
        None => copy.seed = any_seed(dice),
    }
    for layer in copy.layers.iter_mut().filter(|layer| layer.kind != EffectKind::Text) {
        *layer = Layer { is_on: layer.is_on, ..Shuffler::layer(layer.kind, wild, dice) };
    }
    copy
}

/// Effects that print with the palette's own paper and ink. The rest show the photo's colours unless it is recoloured first.
fn is_inked(kind: EffectKind) -> bool {
    matches!(kind, EffectKind::Dither | EffectKind::Riso | EffectKind::Engraving)
}

fn photo_effects() -> Vec<EffectKind> {
    let others = [EffectKind::Text, EffectKind::FallOut, EffectKind::Frost, EffectKind::Bloom];
    EffectKind::all().into_iter().filter(|kind| !others.contains(kind)).collect()
}

/// Palettes that run from dark to light, so a recoloured photo keeps its light.
fn ramps() -> Vec<Palette> {
    let rises = |palette: &Palette| palette.colors.is_sorted_by(|a, b| a.lightness() < b.lightness());
    Palette::ALL.into_iter().filter(rises).collect()
}

/// "As it is", then eleven others within the options.
pub fn finishes(photo: &PhotoBase, options: &ShuffleOptions, dice: &mut impl RandomNumberGenerator) -> Vec<Named> {
    let kinds = dice.shuffled(&options.effects.clone().unwrap_or_else(photo_effects));
    let palettes = dice.shuffled(&ramps());
    let posters: Vec<_> = (1..WallGrid::COUNT).map(|_| poster(&options.text, dice)).collect();
    let mut made = vec![("As it is", Recipe::plain(photo.clone()))];
    for (index, text) in posters.into_iter().enumerate() {
        let palette = palettes.get(index % palettes.len().max(1)).copied().unwrap_or(Palette::BONE);
        let kind = if kinds.is_empty() { EffectKind::Recolour } else { kinds[index % kinds.len()] };
        let mut layers = vec![Shuffler::layer(kind, options.wild, dice)];
        let recolours = options.colors.is_some() || dice.float(0.0..=1.0) < 0.3 + options.wild * 0.3;
        if kind != EffectKind::Recolour && !is_inked(kind) && recolours {
            layers.insert(0, Shuffler::layer(EffectKind::Recolour, 0.2, dice));
        }
        layers.extend(text);
        let is_print = kind.tray() == Tray::Print || kind == EffectKind::Ascii;
        let recipe = Recipe::new(Base::Photo(photo.clone()), options.colors.unwrap_or(palette.colors))
            .with_seed(any_seed(dice))
            .with_layers(layers)
            .with_grain(if is_print { 0.04 } else { 0.08 })
            .with_vignette(0.12);
        made.push((if kind == EffectKind::Recolour && options.colors.is_none() { palette.title } else { kind.title() }, recipe));
    }
    made
}

/// The text layer the `Shuffler` would put on a poster, as often as it does on shapes.
fn poster(text: &ShuffleText, dice: &mut impl RandomNumberGenerator) -> Option<Layer> {
    if *text == ShuffleText::Off {
        return None;
    }
    let options = ShuffleOptions { effects: Some(Vec::new()), text: text.clone(), ..ShuffleOptions::default() };
    Shuffler::recipe(&options, dice).layers.into_iter().find(|layer| layer.kind == EffectKind::Text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recoloured_photo_keeps_its_light() {
        assert!(ramps().contains(&Palette::COBALT) && !ramps().contains(&Palette::RING));
    }
}
