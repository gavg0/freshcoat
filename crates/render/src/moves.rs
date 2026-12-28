use freshcoat_kit::{Base, EffectKind, Recipe, ShapeKind};

/// Whether the picture moves on the lock screen and in the film.
///
/// A grid of hard forms has nowhere to go, and four layers decide dot by dot whether there is one, so they would twinkle.
pub fn moves(recipe: &Recipe) -> bool {
    let twinkles = |kind| matches!(kind, EffectKind::Ascii | EffectKind::Dither | EffectKind::Stipple | EffectKind::FallOut);
    let has_movement = |shape| match shape {
        ShapeKind::Blocks | ShapeKind::Phases => false,
        // They sway as far as they swing.
        ShapeKind::Pleats => !matches!(&recipe.base, Base::Shape(_, values) if values.get("swing").is_some_and(|swing| *swing <= 0.0)),
        ShapeKind::Own(own) => own.file().is_some_and(|file| file.moves),
        _ => true,
    };
    recipe.shape().is_some_and(has_movement)
        && !recipe.layers.iter().any(|layer| layer.is_on && twinkles(layer.kind))
        && recipe.missing().is_none()
}
