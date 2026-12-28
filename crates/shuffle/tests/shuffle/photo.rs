use freshcoat_kit::{EffectKind, Palette, Recipe, ShuffleText};
use gpui::AsyncApp;

use crate::{
    desk::{Desk, lone_tree, photo},
    tests,
};

tests!(
    a_photo_starts_with_twelve_finishes_and_goes_on_with_others,
    the_crop_reaches_every_wall_and_stays_inside,
    a_photo_that_was_in_the_library_is_never_deleted_from_the_tray,
    another_photo_starts_over,
);

async fn a_photo_starts_with_twelve_finishes_and_goes_on_with_others(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let (own, tiles) = (lone_tree().photo, || desk.read(|wall| wall.tiles().to_vec()));
    let plain = Recipe::plain(own.clone());
    desk.arrive(Some(lone_tree()));
    assert!(tiles().len() == 12 && tiles()[0].name == "As it is" && tiles()[0].recipe == plain);
    desk.shuffle();
    assert!(tiles().len() == 12 && tiles()[0].recipe == plain);
    assert!(tiles().iter().all(|tile| tile.recipe.photo() == Some(&own)));
    desk.change(|options| (options.colors, options.text) = (Some(Palette::COBALT.colors), ShuffleText::Off));
    assert!(tiles()[1..].iter().all(|tile| {
        tile.recipe.colors == Palette::COBALT.colors && tile.recipe.layers.iter().all(|layer| layer.kind != EffectKind::Text)
    }));
    desk.change(|options| options.effects = Some(vec![]));
    assert!(tiles()[1..].iter().all(|tile| {
        let kinds: Vec<_> = tile.recipe.layers.iter().map(|layer| layer.kind).collect();
        kinds == [EffectKind::Recolour]
    }));
}

async fn the_crop_reaches_every_wall_and_stays_inside(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(Some(lone_tree()));
    desk.keep(2);
    desk.shuffle();
    desk.go(|wall, _| wall.crop(|photo| (photo.zoom, photo.focus_x, photo.focus_y) = (9.0, -1.0, 0.3)));
    let all = desk.read(|wall| wall.sheets.iter().flat_map(|sheet| sheet.tiles.clone()).collect::<Vec<_>>());
    assert_eq!(all.len(), 24);
    assert!(
        all.iter().all(|tile| { tile.recipe.photo().is_some_and(|photo| (photo.zoom, photo.focus_x, photo.focus_y) == (3.0, 0.0, 0.3)) })
    );
    assert_eq!(desk.kept()[0].recipe.photo().map(|photo| photo.zoom), Some(1.0));
    desk.go(|wall, _| wall.go(-1));
    assert!(desk.picture(&desk.tile(2)).is_none());
}

async fn a_photo_that_was_in_the_library_is_never_deleted_from_the_tray(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let there = desk.model(|model, cx| model.keep_photo(&lone_tree(), cx).id);
    desk.arrive(Some(lone_tree()));
    desk.keep(0);
    assert_eq!(desk.kept_ids(), std::slice::from_ref(&there));
    desk.take_out(&there);
    assert!(desk.kept().is_empty() && desk.has_picture(&there));
}

async fn another_photo_starts_over(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(Some(lone_tree()));
    desk.shuffle();
    desk.go(|wall, _| wall.stays_put = true);
    desk.arrive(Some(photo("b.jpg", "Pier")));
    assert!(desk.read(|wall| wall.sheets.len() == 1 && wall.photo.as_ref().is_some_and(|photo| photo.name == "Pier")));
}
