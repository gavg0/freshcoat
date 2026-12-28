use std::collections::HashSet;

use freshcoat_kit::{Palette, Part, Picture, Recipe, Samples, ShapeKind, Taste};
use freshcoat_model::WallpaperModel;
use freshcoat_shuffle::{Held, ShuffleWall, Verdict};
use gpui::{AsyncApp, Context};

use crate::{
    desk::{Desk, GLASS},
    tests,
};

tests!(
    the_next_ones_are_there_before_anybody_asks,
    a_step_back_brings_the_last_one_and_what_was_said_is_gone,
    one_that_found_a_place_since_goes_with_a_notice,
    a_held_part_that_was_turned_comes_back_with_what_is_held,
    a_picture_the_library_had_stays_in_it,
    one_that_was_kept_before_it_went_stays_kept,
    pictures_in_a_row_look_different,
    a_choice_changes_what_comes_and_not_what_was,
    takes_on_one_picture_go_on_until_they_are_stopped,
    a_picture_from_another_page_comes_first,
    trying_on_goes_through_what_comes_next,
    answers_teach_a_taste_that_is_stored_and_can_be_taken_back,
    a_part_is_forgotten_and_what_comes_next_is_dealt_again,
    a_part_that_is_held_stays_and_the_rest_changes,
    a_turned_part_is_one_step_back_however_long_the_turn,
);

fn now(desk: &Desk) -> u64 {
    desk.read(|wall| wall.one().expect("a picture").id)
}

fn coming(desk: &Desk) -> Vec<u64> {
    desk.read(|wall| wall.coming().map(|tile| tile.id).collect())
}

async fn the_next_ones_are_there_before_anybody_asks(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    for _ in 0..60 {
        let next = coming(&desk);
        assert_eq!(next.len(), ShuffleWall::AHEAD);
        assert!(desk.answer(Verdict::Next));
        assert_eq!((now(&desk), &coming(&desk)[..2]), (next[0], &next[1..]));
    }
    assert_eq!(desk.read(|wall| wall.sheets.len()), ShuffleWall::REMEMBERED);
}

async fn a_step_back_brings_the_last_one_and_what_was_said_is_gone(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    assert!(desk.take_back().is_none());
    let library = desk.model(|model, _| model.pictures().len());
    let (first, order) = (now(&desk), coming(&desk));
    desk.answer(Verdict::Keep);
    desk.answer(Verdict::NotThis);
    desk.answer(Verdict::Next);
    assert_eq!((desk.kept().len(), desk.model(|model, _| model.pictures().len())), (1, library + 1));
    assert_eq!(desk.take_back(), Some(Verdict::Next));
    assert_eq!(desk.take_back(), Some(Verdict::NotThis));
    assert_eq!((now(&desk), desk.kept().len()), (order[0], 1));
    assert_eq!(desk.take_back(), Some(Verdict::Keep));
    assert!(now(&desk) == first && desk.kept().is_empty() && coming(&desk)[..3] == order);
    assert_eq!(desk.model(|model, _| (model.pictures().len(), model.notice().is_none())), (library, true));
    // The same ones come again, and it can be said once more.
    desk.answer(Verdict::Keep);
    assert_eq!((now(&desk), desk.kept().len()), (order[0], 1));
}

async fn one_that_found_a_place_since_goes_with_a_notice(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    let touch: [fn(&mut WallpaperModel, &str, &mut Context<WallpaperModel>); 3] = [
        |model, id, cx| model.rename_picture(id, "Mine", cx),
        |model, id, cx| assert!(model.add(&[id.to_owned()], GLASS, None, cx)),
        |model, id, cx| {
            let picture = model.picture(id).expect("it was kept").clone();
            model.save_picture(&Picture { recipe: picture.recipe.clone().with_seed(9.0), ..picture }, cx);
        },
    ];
    for touch in touch {
        let library = desk.model(|model, _| model.pictures().len());
        desk.answer(Verdict::Keep);
        let id = desk.kept_ids().last().expect("it was kept").clone();
        desk.model(|model, cx| {
            model.dismiss_notice(cx);
            touch(model, &id, cx);
            assert!(model.notice().is_none());
        });
        assert_eq!(desk.take_back(), Some(Verdict::Keep));
        assert_eq!(desk.model(|model, _| (model.pictures().len(), model.notice().is_some())), (library, true));
        assert!(!desk.has_picture(&id));
    }
}

async fn a_held_part_that_was_turned_comes_back_with_what_is_held(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    let first = desk.read(|wall| wall.one().cloned()).expect("a picture").recipe;
    let held = first.shape().expect("a shape");
    desk.go(|wall, _| wall.hold(Held::Shape, true));
    let other = if held == ShapeKind::Bubbles { ShapeKind::Pour } else { ShapeKind::Bubbles };
    let turned = Recipe { base: Recipe::shaped(other, [], first.colors).base, ..first.clone() };
    desk.go(|wall, _| wall.turn_part(Held::Shape, turned, true));
    assert!(desk.read(|wall| wall.options.shape == Some(other) && wall.coming().all(|tile| tile.recipe.shape() == Some(other))));
    assert_eq!(desk.take_back(), Some(Verdict::Turned));
    assert!(desk.read(|wall| wall.options.shape == Some(held) && wall.coming().all(|tile| tile.recipe.shape() == Some(held))));
}

async fn a_picture_the_library_had_stays_in_it(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    let tile = desk.read(|wall| wall.one().cloned()).expect("a picture");
    let id = desk.has_already(&tile);
    desk.answer(Verdict::Keep);
    assert_eq!(desk.kept_ids(), std::slice::from_ref(&id));
    desk.take_back();
    assert!(desk.kept_ids().is_empty() && desk.has_picture(&id));
}

async fn one_that_was_kept_before_it_went_stays_kept(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    for verdict in [Verdict::Keep, Verdict::NotThis, Verdict::Next] {
        let first = now(&desk);
        desk.keep(0);
        let ids = desk.kept_ids();
        desk.answer(verdict);
        // "Not this" about one that was just kept teaches nothing.
        assert_eq!(taste(&desk).is_empty(), verdict == Verdict::NotThis);
        assert_eq!(desk.take_back(), Some(verdict));
        assert!(now(&desk) == first && desk.kept_ids() == ids && taste(&desk).is_empty());
        desk.take_out(&ids[0]);
    }
}

async fn pictures_in_a_row_look_different(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    let mut looks = Vec::new();
    for _ in 0..30 {
        let recipe = desk.read(|wall| wall.one().expect("a picture").recipe.clone());
        looks.push((recipe.shape(), recipe.layers.first().map(|layer| layer.kind)));
        desk.answer(Verdict::Next);
    }
    assert!(looks.windows(4).all(|four| four.iter().collect::<HashSet<_>>().len() == 4));
}

async fn a_choice_changes_what_comes_and_not_what_was(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    let first = now(&desk);
    desk.change(|options| options.shape = Some(ShapeKind::Bubbles));
    let is_shape = |desk: &Desk| desk.read(|wall| wall.one().is_some_and(|tile| tile.recipe.shape() == Some(ShapeKind::Bubbles)));
    assert!(is_shape(&desk) && desk.read(|wall| wall.coming().all(|tile| tile.recipe.shape() == Some(ShapeKind::Bubbles))));
    desk.take_back();
    assert!(now(&desk) == first);
}

async fn takes_on_one_picture_go_on_until_they_are_stopped(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    let tile = desk.read(|wall| wall.one().cloned()).expect("a picture");
    desk.go(|wall, _| wall.more_like(&tile));
    assert_eq!(now(&desk), tile.id);
    for _ in 0..6 {
        desk.answer(Verdict::Next);
        let other = desk.read(|wall| wall.one().cloned()).expect("a picture");
        assert!(other.recipe.shape() == tile.recipe.shape() && other.recipe.colors == tile.recipe.colors && other.recipe != tile.recipe);
    }
    let here = now(&desk);
    desk.go(|wall, _| wall.stop_like());
    assert!(now(&desk) == here && desk.read(|wall| wall.like.is_none()));
    assert!(desk.read(|wall| wall.coming().any(|next| next.recipe.shape() != tile.recipe.shape())));
}

async fn a_picture_from_another_page_comes_first(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    let tile = desk.fresh(1).remove(0);
    desk.go(|wall, _| wall.arrive_with(tile.clone()));
    desk.arrive(None);
    assert!(desk.read(|wall| wall.one().is_some_and(|one| one.recipe == tile.recipe)));
    assert!(desk.read(|wall| wall.coming().all(|next| next.recipe.shape() == tile.recipe.shape())));
}

async fn trying_on_goes_through_what_comes_next(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    desk.answer(Verdict::Next);
    let next = desk.read(|wall| wall.coming().next().cloned()).expect("a next one");
    let others = desk.others();
    assert!(others.len() == ShuffleWall::AHEAD + 1 && others[0] == next.recipe);
    assert_eq!(desk.model(|model, _| model.pictures().len()), Samples::pictures().len());
}

fn taste(desk: &Desk) -> Taste {
    let stored = desk.model(|model, _| model.taste().clone());
    assert_eq!(stored, desk.read(|wall| wall.taste().clone()));
    stored
}

async fn answers_teach_a_taste_that_is_stored_and_can_be_taken_back(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    desk.answer(Verdict::Next);
    assert!(taste(&desk).is_empty());
    desk.answer(Verdict::Keep);
    let after = taste(&desk);
    desk.answer(Verdict::NotThis);
    assert!(taste(&desk) != after && !taste(&desk).is_empty());
    desk.take_back();
    assert_eq!(taste(&desk), after);
    desk.take_back();
    assert!(taste(&desk).is_empty());
    // Takes on one picture say nothing about others.
    let tile = desk.read(|wall| wall.one().cloned()).expect("a picture");
    desk.go(|wall, _| wall.more_like(&tile));
    desk.answer(Verdict::Next);
    desk.answer(Verdict::Keep);
    assert!(taste(&desk).is_empty());
}

async fn a_part_is_forgotten_and_what_comes_next_is_dealt_again(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    let liked = |desk: &Desk| desk.read(|wall| wall.taste().likes().first().copied());
    let is_flame = |desk: &Desk| desk.read(|wall| wall.one().is_some_and(|tile| tile.recipe.shape() == Some(ShapeKind::Flame)));
    while liked(&desk) != Some(Part::Shape(ShapeKind::Flame)) {
        let verdict = if is_flame(&desk) { Verdict::Keep } else { Verdict::NotThis };
        assert!(desk.answer(verdict));
    }
    let (here, next) = (now(&desk), coming(&desk));
    desk.both(|wall, model, cx| wall.forget(Part::Shape(ShapeKind::Flame), model, cx));
    assert!(now(&desk) == here && coming(&desk) != next && liked(&desk) != Some(Part::Shape(ShapeKind::Flame)));
    assert_eq!(taste(&desk).lean(Part::Shape(ShapeKind::Flame)), 0.0);
}

async fn a_part_that_is_held_stays_and_the_rest_changes(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    let first = desk.read(|wall| wall.one().cloned()).expect("a picture").recipe;
    desk.go(|wall, _| wall.hold(Held::Colors, true));
    assert_eq!(desk.read(|wall| Held::ALL.map(|part| wall.held(part))), [0, 0, 1]);
    assert_eq!(desk.read(|wall| wall.one().cloned()).expect("a picture").recipe, first);
    let mut shapes = HashSet::new();
    for _ in 0..8 {
        desk.answer(Verdict::Next);
        let recipe = desk.read(|wall| wall.one().cloned()).expect("a picture").recipe;
        assert_eq!(recipe.colors, first.colors);
        shapes.insert(recipe.shape());
    }
    assert!(shapes.len() > 2);
    desk.go(|wall, _| wall.hold(Held::Colors, false));
    assert!(desk.read(|wall| wall.held(Held::Colors) == 0 && wall.coming().any(|next| next.recipe.colors != first.colors)));
}

async fn a_turned_part_is_one_step_back_however_long_the_turn(cx: AsyncApp) {
    let desk = Desk::single(cx);
    desk.arrive(None);
    let first = desk.read(|wall| wall.one().cloned()).expect("a picture");
    let next = coming(&desk);
    desk.go(|wall, _| wall.hold(Held::Colors, true));
    let turned = |palette: Palette| Recipe { colors: palette.colors, ..first.recipe.clone() };
    for (index, palette) in [Palette::EMBER, Palette::MOSS, Palette::CANDY].into_iter().enumerate() {
        desk.go(|wall, _| wall.turn_part(Held::Colors, turned(palette), index == 0));
        // What is held is held to the new one.
        assert_eq!(desk.read(|wall| wall.options.colors), Some(palette.colors));
    }
    assert!(desk.read(|wall| wall.coming().all(|next| next.recipe.colors == Palette::CANDY.colors)) && coming(&desk) != next);
    desk.take_back();
    assert_eq!(now(&desk), first.id);
}
