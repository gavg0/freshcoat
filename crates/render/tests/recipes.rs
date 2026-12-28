//! The keys of drawings, and words measured with the real fonts.

mod common;

use freshcoat_kit::{
    Dice, EffectKind, Layer, Palette, PhotoBase, PixelSize, PosterLayout, Recipe, Samples, ShapeKind, ShuffleOptions, Shuffler, Size,
    Starters, SunLight, TypeFace, json,
};
use freshcoat_render::{PictureCache, set_up};

#[test]
fn every_recipe_keeps_its_key_through_json() {
    set_up();
    let mut dice = Dice::new(3);
    let photo = PhotoBase { focus_x: 0.2, zoom: 1.5, ..PhotoBase::file("abc.heic") };
    let mut recipes = Shuffler::recipes(40, &ShuffleOptions::default(), &mut dice);
    recipes.extend(Samples::pictures().iter().map(|picture| picture.recipe.clone()));
    recipes.extend(Shuffler::finishes(&photo, None, &mut dice).into_iter().map(|(_, recipe)| recipe));
    let size = PixelSize::new(100, 50);
    for recipe in recipes {
        let data = json::to_vec(&recipe).expect("a document");
        let back: Recipe = serde_json::from_slice(&data).expect("the same document");
        assert_eq!(PictureCache::key(&back, size), PictureCache::key(&recipe, size));
    }
}

#[test]
fn hidden_layers_and_layer_ids_dont_change_the_key() {
    let size = PixelSize::new(10, 10);
    let one = Recipe::shaped(ShapeKind::Halo, [], Palette::EMBER.colors).with_layers([Layer::new(EffectKind::Dots)]);
    let hidden = Layer { is_on: false, ..Layer::new(EffectKind::Swirl) };
    let two = one.clone().with_layers([Layer::new(EffectKind::Dots), hidden]);
    let key = PictureCache::key(&one, size);
    assert_eq!(key, PictureCache::key(&two, size));
    assert_ne!(key, PictureCache::key(&one, PixelSize::new(11, 10)));
    assert_ne!(key, PictureCache::key(&one.lit(Some(SunLight::Night)), size));
}

#[test]
fn long_words_fit_their_layout() {
    set_up();
    for layout in PosterLayout::ALL {
        for words in ["Halo", "Deep field", "An unreasonably long title"] {
            let (frame, room) = (layout.block(Some(words), None).frame(Size::new(1547.0, 1000.0)), layout.room());
            assert!(frame.width <= room.width + 0.02 && frame.height <= room.height + 0.02, "{layout:?} {words}: {frame:?}");
        }
    }
}

#[test]
fn words_are_not_cut() {
    set_up();
    for picture in Starters::pictures() {
        for block in picture.recipe.layers.iter().filter_map(|layer| layer.text.as_ref()) {
            for display in [Size::new(1547.0, 1000.0), Size::new(3456.0, 2234.0), Size::new(3840.0, 1600.0)] {
                let frame = block.frame(display);
                let is_inside = frame.min_x() >= 0.02 && frame.max_x() <= 0.98 && frame.min_y() >= 0.02 && frame.max_y() <= 0.98;
                assert!(is_inside, "{} {display:?} {frame:?}", picture.name);
            }
        }
    }
}

/// Without the bundled fonts every face would fall back to the same one, and every poster would have other widths.
#[test]
fn every_face_has_its_own_widths() {
    set_up();
    let mut widths: Vec<f64> = TypeFace::ALL
        .into_iter()
        .map(|face| {
            let mut block = PosterLayout::Centre.block(Some("Halo"), None);
            block.face = face;
            block.frame(Size::new(1547.0, 1000.0)).width
        })
        .collect();
    widths.sort_by(f64::total_cmp);
    assert!(widths.windows(2).all(|pair| pair[1] - pair[0] > 0.001), "{widths:?}");
}
