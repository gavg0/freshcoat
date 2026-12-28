use std::collections::HashSet;

use freshcoat_kit::{CharacterRamp, EffectKind, Layer, PhotoBase, PhotoBaseSource, PosterLayout, Recipe, SunLight, Tray};
use freshcoat_studio::{
    editor::Selection,
    options::{StudioOption, colored, options, tray_of},
};

use crate::editor::{colors, recipe};

crate::tests! { [] [
    every_tray_has_tiles_with_their_own_ids, colours_on_a_photo_need_a_layer_that_shows_them, a_hidden_recolour_is_turned_on_again,
    the_light_that_is_on_turns_off, other_characters_keep_the_settings, another_layout_keeps_words_you_wrote,
    big_letters_go_under_the_glass, the_tray_follows_the_selection,
] }

fn photo() -> Recipe {
    Recipe::plain(PhotoBase::new(PhotoBaseSource::Mac("Big Sur".into())))
}

fn option(id: &str, tray: Tray, recipe: &Recipe, layer: Option<&Layer>) -> StudioOption {
    let selection = layer.map_or(Selection::Base, |layer| Selection::Layer(layer.id));
    options(tray, recipe, selection, false).into_iter().find(|option| option.id == id).expect("a tile")
}

fn kinds(recipe: &Recipe) -> Vec<EffectKind> {
    recipe.layers.iter().map(|layer| layer.kind).collect()
}

fn every_tray_has_tiles_with_their_own_ids() {
    for tray in Tray::ALL {
        let made = options(tray, &recipe(&[]), Selection::Base, false);
        let ids: HashSet<_> = made.iter().map(|option| &option.id).collect();
        assert!(!made.is_empty() && ids.len() == made.len(), "{tray:?}");
    }
}

fn colours_on_a_photo_need_a_layer_that_shows_them() {
    let photo = photo();
    let tinted = option("colours.cobalt", Tray::Colours, &photo, None).recipe;
    assert!(kinds(&tinted) == [EffectKind::Recolour] && tinted.colors == colors("cobalt"));
    assert!(option("colours.own", Tray::Colours, &tinted, None).recipe.layers.is_empty());

    let dithered = Recipe { layers: vec![Layer::new(EffectKind::Dither)], ..photo };
    assert_eq!(kinds(&option("colours.cobalt", Tray::Colours, &dithered, None).recipe), [EffectKind::Dither]);
    assert!(option("colours.bone", Tray::Colours, &recipe(&[]), None).recipe.layers.is_empty());
}

fn a_hidden_recolour_is_turned_on_again() {
    let photo = Recipe { layers: vec![Layer { is_on: false, ..Layer::new(EffectKind::Recolour) }], ..photo() };
    let tinted = colored(&photo, colors("cobalt"));
    assert!(tinted.layers.len() == 1 && tinted.layers[0].is_on);
}

fn the_light_that_is_on_turns_off() {
    let dawn = option("light.dawn", Tray::Light, &recipe(&[]), None);
    assert!(dawn.recipe.light == Some(SunLight::Dawn) && !dawn.is_current);
    let off = option("light.dawn", Tray::Light, &dawn.recipe, None);
    assert!(off.recipe.light.is_none() && off.is_current);
}

fn other_characters_keep_the_settings() {
    let mut ascii = Layer { characters: Some(" .:".into()), ..Layer::new(EffectKind::Ascii) };
    ascii.values.insert("ink".into(), 1.0);
    let recipe = recipe(std::slice::from_ref(&ascii));
    let other = CharacterRamp::ALL.last().expect("a set");
    let made = option(&format!("ascii.{}", other.id), Tray::Ascii, &recipe, Some(&ascii));
    assert_eq!(made.recipe.layers, [Layer { characters: Some(other.characters.into()), ..ascii.clone() }]);
    assert!(option("ascii.own", Tray::Ascii, &recipe, Some(&ascii)).is_current);
}

fn another_layout_keeps_words_you_wrote() {
    let stock = PosterLayout::Stacked.block(None, None);
    let mut block = stock.clone();
    block.words = "BIG\nDAY".into();
    let words = |layer: Layer| {
        let recipe = recipe(std::slice::from_ref(&layer));
        option("text.centre", Tray::Text, &recipe, Some(&layer)).recipe.layers[0].text.clone().expect("words").words
    };
    assert_eq!(words(Layer::text(block)), "BIG DAY");
    assert_eq!(words(Layer::text(stock)), PosterLayout::Centre.block(None, None).words);
}

fn big_letters_go_under_the_glass() {
    let glass = Layer::new(EffectKind::Reeded);
    let one = recipe(std::slice::from_ref(&glass));
    assert_eq!(kinds(&option("text.stacked", Tray::Text, &one, Some(&glass)).recipe), [EffectKind::Text, EffectKind::Reeded]);
    assert_eq!(kinds(&option("text.footer", Tray::Text, &one, Some(&glass)).recipe), [EffectKind::Reeded, EffectKind::Text]);
    let two = recipe(&[glass.clone(), Layer::new(EffectKind::Swirl)]);
    assert_eq!(kinds(&option("text.stacked", Tray::Text, &two, Some(&glass)).recipe).last(), Some(&EffectKind::Text));
}

fn the_tray_follows_the_selection() {
    let ascii = Layer::new(EffectKind::Ascii);
    let recipe = recipe(std::slice::from_ref(&ascii));
    assert_eq!(tray_of(Selection::Layer(ascii.id), &recipe), Tray::Ascii);
    assert_eq!(tray_of(Selection::Base, &recipe), Tray::Shape);
}
