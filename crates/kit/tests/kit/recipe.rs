use freshcoat_kit::*;
use serde_json::Value;
use std::collections::BTreeSet;

fn trip(recipe: &Recipe) -> Recipe {
    json::from_slice(&json::to_vec(recipe).unwrap()).unwrap()
}

#[test]
fn layers_of_a_newer_version_stay_in_the_document() {
    let known = json::to_string(&Layer::with(EffectKind::Reeded, [("count", 9.0)])).unwrap();
    let text = r#"{"shape":"pour","seed":3,"colors":[],"layers":[{"kind":"hologram","depth":[1,{"a":null}],"on":true},LAYER,{"kind":"later"}],"grain":0.1,"vignette":0}"#;
    let mut recipe: Recipe = json::from_slice(text.replace("LAYER", &known).as_bytes()).unwrap();
    assert_eq!(recipe.layers.iter().map(|layer| layer.kind).collect::<Vec<_>>(), [EffectKind::Reeded]);
    recipe.layers.push(Layer::new(EffectKind::Dots));
    let written: Value = json::from_slice(&json::to_vec(&recipe).unwrap()).unwrap();
    let layers = written["layers"].as_array().unwrap();
    assert_eq!(layers.iter().map(|layer| layer["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["hologram", "reeded", "later", "dots"]);
    assert_eq!(json::to_string(&layers[0]).unwrap(), r#"{"depth":[1,{"a":null}],"kind":"hologram","on":true}"#);
    assert_eq!(trip(&recipe), recipe);
}

#[test]
fn every_recipe_survives_the_trip_through_json() {
    let mut dice = Dice::new(3);
    let mut recipes = Shuffler::recipes(40, &ShuffleOptions::default(), &mut dice);
    recipes.extend(Samples::pictures().iter().map(|picture| picture.recipe.clone()));
    let photo = PhotoBase { focus_x: 0.2, zoom: 1.5, ..PhotoBase::file("abc.heic") };
    recipes.extend(Shuffler::finishes(&photo, None, &mut dice).into_iter().map(|(_, recipe)| recipe));
    for recipe in recipes {
        assert_eq!(trip(&recipe), recipe);
        assert_eq!(json::to_vec(&trip(&recipe)).unwrap(), json::to_vec(&recipe).unwrap());
    }
}

#[test]
fn a_layer_from_a_newer_version_is_left_out() {
    let text = r#"{"shape":"halo","seed":2,"colors":["000000","FFFFFF"],"layers":[{"id":"x","kind":"hologram"},{"id":"5B0F7D2A-0000-0000-0000-000000000001","isOn":true,"kind":"dots","values":{}}],"grain":0,"vignette":0}"#;
    let recipe: Recipe = json::from_slice(text.as_bytes()).unwrap();
    assert_eq!(recipe.layers.iter().map(|layer| layer.kind).collect::<Vec<_>>(), [EffectKind::Dots]);
    assert_eq!(recipe.colors, [0, 0xFFFFFF, 0xFFFFFF, 0xFFFFFF, 0xFFFFFF].map(RGB::code));
    assert!(json::to_string(&recipe).unwrap().contains(r#""id":"5B0F7D2A-0000-0000-0000-000000000001""#));
}

#[test]
fn what_is_missing_gets_its_standard() {
    let recipe: Recipe = json::from_slice(br#"{"shape":"pools","seed":null}"#).unwrap();
    assert_eq!(recipe, Recipe::shaped(ShapeKind::Pools, [], Palette::BONE.colors));
    let photo: Recipe = json::from_slice(br#"{"photo":{"mac":"Tree"},"shape":"unknown","grain":0,"vignette":0}"#).unwrap();
    assert_eq!(photo, Recipe::plain(PhotoBase::mac("Tree")));
    assert!(photo.is_plain_photo());
    for text in [
        r#"{"shape":"hologram"}"#,
        r#"{}"#,
        r#"{"shape":"pools","colors":["red"]}"#,
        r#"{"photo":{}}"#,
        r#"{"shape":"pools","light":"dusk"}"#,
    ] {
        assert!(json::from_slice::<Recipe>(text.as_bytes()).is_err(), "{text}");
    }
}

#[test]
fn params_read_distinct_places() {
    for params in ShapeKind::ALL.map(ShapeKind::params).into_iter().chain(EffectKind::ALL.map(EffectKind::params)) {
        assert_eq!(params.iter().map(|param| param.slot).collect::<BTreeSet<_>>().len(), params.len());
        assert_eq!(params.iter().map(|param| param.id).collect::<BTreeSet<_>>().len(), params.len());
        for param in params {
            assert!(param.slot < 8 && param.range.contains(&param.standard), "{param:?}");
            assert!(param.lucky.start() >= param.range.start() && param.lucky.end() <= param.range.end(), "{param:?}");
        }
    }
    assert_eq!(EffectKind::ALL.map(EffectKind::kernel).into_iter().collect::<BTreeSet<_>>().len(), EffectKind::ALL.len());
    assert_eq!(ShapeKind::ALL.map(ShapeKind::kernel), std::array::from_fn(|index| index as i32));
}

#[test]
fn raw_values_are_what_the_documents_say() {
    for shape in ShapeKind::ALL {
        assert_eq!(json::to_string(&shape).unwrap(), format!("\"{}\"", shape.raw_value()));
    }
    for effect in EffectKind::ALL {
        assert_eq!(json::to_string(&effect).unwrap(), format!("\"{}\"", effect.raw_value()));
    }
    assert_eq!(Tray::ALL.iter().flat_map(|tray| tray.effects()).count(), EffectKind::ALL.len());
}

#[test]
fn settings_read_like_words() {
    let param = |params: &'static [Param], id: &str| params.iter().find(|param| param.id == id).unwrap();
    assert_eq!(param(EffectKind::Reeded.params(), "amount").text(0.54), "54 %");
    assert_eq!(param(EffectKind::Reeded.params(), "angle").text(-12.4), "-12°");
    assert_eq!(param(ShapeKind::Halo.params(), "x").text(0.125), "0.12");
    assert_eq!(param(ShapeKind::Terrain.params(), "draw").text(9.0), "Lines");
    assert_eq!(param(ShapeKind::Sheets.params(), "count").snapped(99.0), 16.0);
    assert_eq!(param(ShapeKind::Sheets.params(), "count").snapped(6.5), 7.0);
}

#[test]
fn crop_keeps_the_focus_in_view_and_inside_the_photo() {
    let wide = PhotoBase { focus_x: 0.9, focus_y: 0.1, ..PhotoBase::mac("x") };
    let crop = wide.crop(1.5, 2.4);
    assert!((crop.width - 1.0).abs() < 0.001 && (crop.height - 0.625).abs() < 0.001);
    assert!(crop.min_y() == 0.0 && crop.max_x() <= 1.0001);
    let near = PhotoBase { focus_x: 0.9, zoom: 2.0, ..PhotoBase::mac("x") }.crop(1.6, 1.6);
    assert!((near.width - 0.5).abs() < 0.001 && (near.max_x() - 1.0).abs() < 0.001);
}

/// With the estimate; the renderer repeats this with real letters.
#[test]
fn long_words_fit_their_layout() {
    for layout in PosterLayout::ALL {
        for words in ["Halo", "Deep field", "An unreasonably long title"] {
            let area = layout.block(Some(words), None).frame(Size::new(1547.0, 1000.0));
            let room = layout.room();
            assert!(area.width <= room.width + 0.02 && area.height <= room.height + 0.02, "{layout:?} {words} {area:?}");
        }
    }
}

#[test]
fn a_new_form_keeps_the_shape_and_a_new_shape_does_not() {
    for shape in ShapeKind::ALL {
        let mut dice = Dice::new(7);
        let options = ShuffleOptions {
            shape: Some(shape),
            effects: Some(vec![EffectKind::Reeded]),
            text: ShuffleText::Off,
            ..ShuffleOptions::default()
        };
        let mut recipe = Shuffler::recipe(&options, &mut dice);
        for _ in 0..20 {
            let form = Shuffler::new_form(&recipe, &mut dice);
            assert!(form.shape() == Some(shape) && form.colors == recipe.colors && form.layers == recipe.layers);
            assert!(form.base != recipe.base || shape.params().is_empty());
            assert!(form.seed != recipe.seed);
            let other = Shuffler::new_shape(&recipe, &mut dice);
            assert!(other.shape() != Some(shape) && other.colors == recipe.colors && other.layers == recipe.layers);
            recipe = form;
        }
    }
}

#[test]
fn every_pattern_has_one_number() {
    let recipe = Recipe::shaped(ShapeKind::Halo, [("scale", 0.5)], Palette::EMBER.colors);
    for number in 100..=6000 {
        let next = recipe.clone().with_pattern(number);
        let seed: f32 = format!("{}.{:02}", number / 100, number % 100).parse().unwrap();
        assert_eq!((next.pattern(), next.seed), (number, seed));
    }
    let fine = recipe.with_seed(18.1537);
    assert_eq!((fine.pattern(), fine.seed), (1815, 18.1537), "it only shows the nearest");
    assert_eq!((fine.clone().with_pattern(7).seed, fine.with_pattern(9999).seed), (1.0, 60.0));
}

#[test]
fn a_new_pattern_is_another_number_and_nothing_else() {
    let mut dice = Dice::new(11);
    let mut recipe = Recipe::shaped(ShapeKind::Halo, [("scale", 0.5)], Palette::EMBER.colors).with_seed(18.1537);
    for _ in 0..500 {
        let next = Shuffler::new_pattern(&recipe, &mut dice);
        assert!(next.pattern() != recipe.pattern() && (1.0..=60.0).contains(&next.seed));
        assert_eq!(next.clone().with_pattern(next.pattern()), next, "typed, the number gives the same picture");
        assert_eq!(Recipe { seed: recipe.seed, ..next.clone() }, recipe);
        recipe = next;
    }
}

#[test]
fn new_settings_are_those_of_one_part() {
    let mut dice = Dice::new(5);
    for shape in ShapeKind::ALL.into_iter().filter(|shape| !shape.params().is_empty()) {
        let layers = [EffectKind::Reeded, EffectKind::Dots].map(Layer::new);
        let recipe = Recipe::shaped(shape, [], Palette::EMBER.colors).with_seed(18.1537).with_layers(layers.clone());
        let next = Shuffler::new_settings(&recipe, None, &mut dice);
        let Base::Shape(_, values) = &next.base else { panic!("another base") };
        assert!(shape.params().iter().all(|param| values.get(param.id).is_none_or(|value| param.range.contains(value))));
        assert!(next.base != recipe.base);
        assert_eq!(Recipe { base: recipe.base.clone(), ..next }, recipe, "only the shape's");

        let next = Shuffler::new_settings(&recipe, Some(layers[1].id), &mut dice);
        assert!(next.layers[1].values != layers[1].values && next.layers[1].id == layers[1].id);
        assert_eq!((&next.base, next.seed, &next.layers[0]), (&recipe.base, recipe.seed, &layers[0]), "only that layer's");
    }
    let photo = Recipe::plain(PhotoBase::mac("Tree"));
    assert_eq!(Shuffler::new_settings(&photo, None, &mut dice), photo);
}

#[test]
fn a_photo_has_no_form_to_shuffle() {
    let photo = Recipe::plain(PhotoBase::mac("Tree"));
    assert_eq!(Shuffler::new_form(&photo, &mut Dice::new(7)), photo);
}

#[test]
fn equal_recipes_hash_alike() {
    use std::hash::{BuildHasher, RandomState};
    let state = RandomState::new();
    let a = Recipe::shaped(ShapeKind::Halo, [("x", 0.0)], Palette::EMBER.colors);
    let b = Recipe::shaped(ShapeKind::Halo, [("x", -0.0)], Palette::EMBER.colors);
    assert_eq!(a, b);
    assert_eq!(state.hash_one(&a), state.hash_one(&b));
    assert_ne!(a, a.lit(Some(SunLight::Night)));
}

#[test]
fn no_two_palettes_share_an_id_a_name_or_their_colours() {
    let (mut ids, mut titles, mut colors) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for palette in Palette::ALL {
        assert!(ids.insert(palette.id), "{} is there twice", palette.id);
        assert!(titles.insert(palette.title), "{} is there twice", palette.title);
        assert!(colors.insert(palette.colors.map(|color| color.hex())), "{} has the colours of another one", palette.title);
    }
}
