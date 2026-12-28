use freshcoat_kit::{EffectKind, Layer, Samples, ShapeKind};
use freshcoat_shuffle::{Key, Picker, ShuffleWall};
use gpui::AsyncApp;

use crate::{
    desk::{Desk, POSTERS},
    tests,
};

tests!(
    every_shuffle_is_a_new_wall_and_the_old_ones_stay,
    remembered_walls_have_a_limit,
    options_change_the_wall_only_when_they_change,
    effects_toggle_and_none_left_means_any,
    more_like_this_keeps_shape_palette_and_effects,
    coming_back_from_the_studio_finds_the_same_wall,
    a_picture_from_the_main_page_starts_a_new_visit,
    arrows_flip_walls_until_a_tile_is_chosen,
    a_pointed_tile_leaves_the_arrows_to_the_walls,
    return_keeps_once_and_space_lets_go,
    escape_closes_one_thing_at_a_time,
);

async fn every_shuffle_is_a_new_wall_and_the_old_ones_stay(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    let first = desk.read(|wall| wall.sheet().cloned()).expect("a wall");
    desk.shuffle();
    let second = desk.read(|wall| wall.sheet().cloned()).expect("a wall");
    assert!(first.tiles.len() == 12 && second.tiles.len() == 12 && first != second);
    desk.go(|wall, _| wall.go(-1));
    assert!(desk.read(|wall| wall.sheet() == Some(&first) && !wall.can_go_back() && wall.can_go_forward()));
    desk.shuffle();
    assert_eq!(desk.read(|wall| (wall.sheets.len(), wall.index)), (3, 2));
    desk.go(|wall, _| wall.go(-1));
    assert!(desk.read(|wall| wall.sheet() == Some(&second)));
}

async fn remembered_walls_have_a_limit(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    for _ in 0..50 {
        desk.shuffle();
    }
    assert_eq!(desk.read(|wall| (wall.sheets.len(), wall.index)), (ShuffleWall::REMEMBERED, ShuffleWall::REMEMBERED - 1));
}

async fn options_change_the_wall_only_when_they_change(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    desk.change(|options| options.shape = Some(ShapeKind::Bubbles));
    assert!(desk.read(|wall| wall.sheets.len() == 2 && wall.tiles().iter().all(|tile| tile.recipe.shape() == Some(ShapeKind::Bubbles))));
    desk.change(|options| options.shape = Some(ShapeKind::Bubbles));
    assert_eq!(desk.read(|wall| wall.sheets.len()), 2);
}

async fn effects_toggle_and_none_left_means_any(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let toggle = |kind| desk.go(|wall, _| wall.toggle(kind));
    let effects = || desk.read(|wall| wall.options.effects.clone());
    desk.arrive(None);
    toggle(EffectKind::Reeded);
    toggle(EffectKind::Dots);
    assert_eq!(effects(), Some(vec![EffectKind::Reeded, EffectKind::Dots]));
    toggle(EffectKind::Reeded);
    toggle(EffectKind::Dots);
    assert_eq!(effects(), None);
    desk.change(|options| options.effects = Some(vec![]));
    toggle(EffectKind::Dots);
    assert_eq!(effects(), Some(vec![EffectKind::Dots]));
}

async fn more_like_this_keeps_shape_palette_and_effects(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let kinds = |layers: &[Layer]| layers.iter().map(|layer| layer.kind).collect::<Vec<_>>();
    desk.arrive(None);
    desk.change(|options| options.effects = Some(vec![EffectKind::Reeded]));
    let tile = desk.keep(4);
    desk.go(|wall, _| wall.more_like(&tile));
    assert!(desk.tile(0).recipe == tile.recipe && desk.picture(&desk.tile(0)).is_some());
    for other in desk.read(|wall| wall.tiles()[1..].to_vec()) {
        assert!(other.recipe.shape() == tile.recipe.shape() && other.recipe.colors == tile.recipe.colors);
        assert_eq!(kinds(&other.recipe.layers), kinds(&tile.recipe.layers));
        assert_ne!(other.recipe.seed, tile.recipe.seed);
    }
    desk.go(|wall, _| wall.stop_like());
    assert!(desk.read(|wall| wall.like.is_none()));
}

async fn coming_back_from_the_studio_finds_the_same_wall(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    desk.keep(0);
    let sheet = desk.read(|wall| wall.sheet().cloned());
    desk.go(|wall, _| wall.stays_put = true);
    desk.arrive(None);
    assert!(desk.read(|wall| wall.sheet().cloned()) == sheet && desk.kept().len() == 1);
    desk.arrive(None);
    assert!(desk.read(|wall| wall.sheet().cloned()) != sheet && desk.kept().is_empty());
    assert_eq!(desk.model(|model, _| model.pictures().len()), Samples::pictures().len() + 1);
}

async fn a_picture_from_the_main_page_starts_a_new_visit(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    desk.keep_into(POSTERS);
    desk.keep(0);
    let (tile, walls) = (desk.fresh(1).remove(0), desk.read(|wall| wall.sheets.len()));
    desk.go(|wall, _| wall.arrive_with(tile.clone()));
    assert!(desk.read(|wall| wall.collection.is_none()) && desk.kept().is_empty());
    assert!(desk.tile(0).recipe == tile.recipe && desk.read(|wall| wall.like.as_ref().map(|like| &like.recipe) == Some(&tile.recipe)));
    assert_eq!(desk.read(|wall| wall.sheets.len()), walls + 1);
    // The page appears after that and leaves it as it is.
    let sheet = desk.read(|wall| wall.sheet().cloned());
    desk.arrive(None);
    assert!(desk.read(|wall| wall.sheet().cloned()) == sheet);
}

// Keys ----------------------------------------------------------------------------------------------------------------

async fn arrows_flip_walls_until_a_tile_is_chosen(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let at = || desk.read(|wall| (wall.index, wall.selected));
    desk.arrive(None);
    desk.shuffle();
    assert!(desk.press(Key::Left) && at().0 == 0);
    assert!(desk.press(Key::Right) && at().0 == 1);
    desk.press(Key::Down);
    assert_eq!(at().1, Some(0));
    desk.press(Key::Right);
    desk.press(Key::Down);
    assert_eq!(at(), (1, Some(5)));
    desk.press(Key::Escape);
    assert_eq!(at().1, None);
    desk.press(Key::Left);
    assert_eq!(at().0, 0);
}

async fn a_pointed_tile_leaves_the_arrows_to_the_walls(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    desk.shuffle();
    desk.go(|wall, _| wall.point_at(Some(6)));
    desk.press(Key::Left);
    assert_eq!(desk.read(|wall| (wall.index, wall.selected)), (0, None));
}

async fn return_keeps_once_and_space_lets_go(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    assert!(!desk.press(Key::Enter));
    desk.go(|wall, _| wall.select(Some(3), true));
    assert!(desk.press(Key::Enter) && desk.press(Key::Enter));
    assert_eq!(desk.kept().len(), 1);
    desk.press(Key::Space);
    assert_eq!(desk.read(|wall| (wall.selected, wall.sheets.len())), (None, 2));
}

async fn escape_closes_one_thing_at_a_time(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let at = || desk.read(|wall| (wall.is_open, wall.selected));
    desk.arrive(None);
    desk.go(|wall, _| wall.open(2));
    assert_eq!(at(), (true, Some(2)));
    desk.press(Key::Left);
    assert_eq!(at(), (true, Some(1)));
    assert!(desk.press(Key::Escape));
    assert_eq!(at(), (false, Some(1)));
    desk.go(|wall, _| wall.pick(Some(Picker::Effects)));
    assert_eq!(at().1, None);
    assert!(desk.press(Key::Escape) && desk.read(|wall| wall.picker.is_none()));
    assert!(!desk.press(Key::Escape));
}
