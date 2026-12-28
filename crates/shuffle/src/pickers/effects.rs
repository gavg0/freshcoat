use freshcoat_kit::{Base, EffectKind, Layer, Palette, Recipe, ShapeKind};
use gpui::{AnyElement, App, Window};

use super::{choice, face, grid, mosaic};
use crate::{ShuffleWall, actions::Around};

pub fn effects(around: &Around, window: &Window, cx: &App) -> AnyElement {
    let wall = around.wall.read(cx);
    let chosen = wall.options.effects.as_deref();
    let all = |effects: Option<Vec<EffectKind>>| {
        let around = around.clone();
        move |_: &mut Window, cx: &mut App| {
            let effects = effects.clone();
            around.go(cx, |wall, _| wall.change(|options| options.effects = effects));
        }
    };
    let some = [EffectKind::Reeded, EffectKind::Dots, EffectKind::Swirl, EffectKind::Ascii];
    let any = choice("Any", chosen.is_none(), mosaic(&around.model, some.map(|kind| drawing(wall, Some(kind)))), all(None));
    let none = choice("None", chosen == Some(&[]), face("face", &around.model, drawing(wall, None)), all(Some(Vec::new())));
    let effects = EffectKind::all().into_iter().filter(|kind| *kind != EffectKind::Text).map(|kind| {
        let is_on = chosen.is_some_and(|chosen| chosen.contains(&kind));
        let turns = around.clone();
        let drawing = face("face", &around.model, drawing(wall, Some(kind)));
        choice(kind.title(), is_on, drawing, move |_, cx| turns.go(cx, |wall, _| wall.toggle(kind)))
    });
    grid(&[12, 8, 6], window, [any, none].into_iter().chain(effects))
}

fn drawing(wall: &ShuffleWall, effect: Option<EffectKind>) -> Recipe {
    let layers: Vec<Layer> = effect.into_iter().map(fixed).collect();
    let colors = |or: Palette| wall.options.colors.unwrap_or(or.colors);
    match &wall.photo {
        Some(photo) if effect.is_none() => Recipe::plain(photo.photo.clone()),
        Some(photo) => {
            Recipe::new(Base::Photo(photo.photo.clone()), colors(Palette::RUST)).with_layers(layers).with_grain(0.04).with_vignette(0.0)
        }
        None => Recipe::shaped(ShapeKind::Pour, [("scale", 0.58)], colors(Palette::RING))
            .with_seed(54.4258)
            .with_layers(layers)
            .with_grain(0.06),
    }
}

/// With the same id every time, so it is the same picture every time.
pub fn fixed(kind: EffectKind) -> Layer {
    Layer { id: uuid::Uuid::from_u128(1), ..Layer::new(kind) }
}
