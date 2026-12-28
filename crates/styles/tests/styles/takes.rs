//! From a click on a tile to a picture in the library, and back out of it.

use std::collections::BTreeSet;

use freshcoat_kit::{Base, Layer, Mode, Param, Picture, Recipe, json};
use freshcoat_model::Like;
use gpui::AsyncApp;

use crate::{
    stand::{ROUND, Stand, WINDOW, files},
    tests,
};

tests![
    two_clicks_make_a_saved_collection_with_what_the_tile_showed,
    a_second_click_takes_it_out_as_if_it_had_never_been_there,
    the_other_pictures_stay_when_one_is_taken_out,
    leaving_with_nothing_added_leaves_nothing_behind,
    what_was_taken_and_taken_out_leaves_nothing_after_the_page,
    no_two_pictures_have_the_same_name,
    a_name_the_library_got_since_is_not_given_twice,
    what_is_added_teaches_shuffle_and_taking_out_forgets_it,
    older_versions_can_read_what_was_made,
];

async fn two_clicks_make_a_saved_collection_with_what_the_tile_showed(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    let before = stand.whole();
    stand.pick("Rain");
    assert_eq!(stand.page(|page, _| (page.rounds(), page.round(0).len())), (1, ROUND));
    assert_eq!(stand.page(|page, _| page.collection().map(str::to_owned)), None, "nothing is made before something is taken");
    let (name, recipe, was_taken) = stand.tile(0, 4);
    assert!(!was_taken);
    stand.click(0, 4);
    assert_eq!(stand.taken(0), [4]);

    let made = stand.made().expect("it is in the library");
    assert_eq!((made.name.as_str(), made.pictures.len()), ("Rain", 1));
    assert_eq!((made.mode, made.interval.minutes), (Mode::Interval, 60));
    assert_eq!(stand.inside(&made), [(name, recipe.clone())], "exactly what the tile showed");
    let on_disk = stand.folder.all_pictures().into_iter().find(|own| own.id == made.pictures[0]).expect("a file");
    assert_eq!((&on_disk.recipe, on_disk.deleted_at), (&recipe, None));
    let after = stand.whole();
    assert_eq!(after.pictures.len(), before.pictures.len() + 1);
    assert_eq!(after.collections.len(), before.collections.len() + 1);
    assert_eq!((after.deleted, after.state), (before.deleted, before.state), "the desktop stays as it is");
}

async fn a_second_click_takes_it_out_as_if_it_had_never_been_there(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    let before = stand.whole();
    stand.pick("Rain");
    stand.click(0, 4);
    let with = stand.whole();
    let id = stand.made().unwrap().pictures[0].clone();
    stand.click(0, 4);
    assert_eq!(stand.whole(), before, "not among the recently deleted either");
    assert!(stand.picture(&id).is_none() && stand.taken(0).is_empty());

    assert!(stand.undo());
    assert_eq!(stand.whole(), with, "both are back");
    assert_eq!(stand.taken(0), [4], "and the tile says so");
    assert!(stand.redo());
    assert_eq!(stand.whole(), before);
    assert!(stand.taken(0).is_empty());
    assert!(stand.undo() && stand.undo());
    assert_eq!(stand.whole(), before, "before the first click");
    assert!(!stand.undo(), "there were two steps");
}

async fn the_other_pictures_stay_when_one_is_taken_out(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    stand.pick("Rain");
    [2, 0, 7].into_iter().for_each(|tile| stand.click(0, tile));
    let made = stand.made().unwrap();
    let shown: Vec<_> = [2, 0, 7].map(|tile| stand.tile(0, tile)).into_iter().map(|(name, recipe, _)| (name, recipe)).collect();
    assert_eq!(stand.inside(&made), shown, "in the order of the clicks");
    stand.click(0, 0);
    let after = stand.made().unwrap();
    assert_eq!((&after.id, stand.inside(&after)), (&made.id, vec![shown[0].clone(), shown[2].clone()]));
    assert!(stand.undo());
    assert_eq!(stand.inside(&stand.made().unwrap()), shown, "at its place again");
}

async fn leaving_with_nothing_added_leaves_nothing_behind(cx: AsyncApp) {
    let stand = Stand::new(cx);
    let look = |stand: &Stand| [stand.folder.pictures(), stand.folder.collections(), stand.folder.root.clone()].map(|own| files(&own));
    let (before, there) = (stand.whole(), look(&stand));
    stand.visit(Like::Nothing, WINDOW);
    stand.pick("Rain");
    stand.more();
    stand.wait(900).await;
    stand.leave();
    assert_eq!(stand.whole(), before);
    assert!(look(&stand) == there, "no file was touched");
    assert_eq!(stand.undo_title(), None);
    assert!(stand.read(|model| model.notice().is_none()), "and there is nothing to say");
}

async fn what_was_taken_and_taken_out_leaves_nothing_after_the_page(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    let before = stand.whole();
    stand.pick("Rain");
    stand.pull(&[(0, 1)]);
    stand.let_go();
    stand.pull(&[(0, 1)]);
    stand.let_go();
    stand.page(|page, cx| {
        page.more_like(0, 3, cx);
        page.wish_for(None, 0.9, cx);
    });
    stand.leave();
    assert_eq!(stand.whole(), before, "nothing was kept");
}

async fn no_two_pictures_have_the_same_name(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    // Names this style would give.
    stand.pick("Rain");
    stand.go(|model, cx| {
        let recipe = model.pictures().values().next().expect("a sample").recipe.clone();
        for name in ["Cobalt Rain", "Ember Rain", "Ink Rain", "Amber Rain"] {
            model.keep(&recipe, Some(name), None, cx);
        }
    });
    let old: Vec<String> = stand.read(|model| model.pictures().values().map(|own| own.name.clone()).collect());
    stand.leave();
    stand.visit(Like::Nothing, WINDOW);
    stand.pick("Rain");
    for round in 0..12 {
        if round > 0 {
            stand.more();
        }
        stand.take_all();
        if round == 1 {
            // The next round is made ahead, before this one was kept.
            stand.wait(900).await;
        }
    }
    let wall: Vec<String> =
        stand.page(|page, _| (0..page.rounds()).flat_map(|round| page.round(round)).map(|(name, ..)| name).collect::<Vec<_>>());
    let own = stand.made().unwrap();
    let kept: Vec<String> = stand.inside(&own).into_iter().map(|(name, _)| name).collect();
    assert_eq!((wall.len(), &kept), (12 * ROUND, &wall), "each is kept under the name it had on the wall");
    let mut all = [wall, old].concat();
    all.sort();
    let twice: Vec<_> = all.windows(2).filter(|pair| pair[0] == pair[1]).map(|pair| &pair[0]).collect();
    assert!(twice.is_empty(), "{twice:?}");
}

async fn a_name_the_library_got_since_is_not_given_twice(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    stand.pick("Rain");
    let (name, recipe, _) = stand.tile(0, 0);
    stand.go(|model, cx| model.keep(&recipe, Some(&name), None, cx));
    stand.click(0, 0);
    assert_eq!(stand.inside(&stand.made().unwrap()), [(format!("{name} 2"), recipe)]);
    assert_eq!(stand.taken(0), [0]);
    let count = stand.whole().pictures.len();
    stand.click(0, 0);
    assert_eq!(stand.whole().pictures.len(), count - 1);
    assert!(stand.read(|model| model.pictures().values().any(|own| own.name == name)), "the other one stays");
}

async fn what_is_added_teaches_shuffle_and_taking_out_forgets_it(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    let shown = |tile: usize| stand.tile(0, tile).1;
    // It has known something before.
    let known = stand.read(|model| model.pictures().values().next().expect("a sample").recipe.clone());
    let mut taste = stand.taste();
    taste.learn(&known, &Default::default(), true);
    stand.go(|model, cx| model.set_taste(&taste, cx));
    let before = stand.taste();
    stand.pick("Rain");
    assert_eq!(stand.taste(), before, "looking teaches nothing");
    stand.click(0, 2);
    let mut once = before.clone();
    once.learn(&shown(2), &Default::default(), true);
    assert_eq!(stand.taste(), once);
    stand.take_all();
    let all = stand.taste();
    assert_ne!(all, once);
    assert!(stand.undo());
    assert_eq!(stand.taste(), once, "Undo forgets fourteen");
    assert!(stand.redo());
    assert_eq!(stand.taste(), all);
    assert!(stand.undo() && stand.undo());
    assert_eq!(stand.taste(), before);
    stand.click(0, 5);
    assert_ne!(stand.taste(), before);
    stand.click(0, 5);
    assert_eq!(stand.taste(), before, "a second click forgets it too");
}

/// Every `"key":` of a document. None of its texts has a quote in it.
fn keys(json: &str) -> BTreeSet<String> {
    let parts: Vec<&str> = json.split('"').collect();
    parts.windows(2).skip(1).step_by(2).filter(|pair| pair[1].trim_start().starts_with(':')).map(|pair| pair[0].to_owned()).collect()
}

/// The same shape with the same things on top, as the Studio would make it.
fn by_hand(own: &Picture) -> Picture {
    let all = |params: &'static [Param]| params.iter().map(|param| (param.id.to_owned(), param.standard)).collect();
    let shape = own.recipe.shape().expect("drawn");
    let layer = |own: &Layer| Layer { values: all(own.kind.params()), characters: own.characters.clone(), ..Layer::new(own.kind) };
    let layers: Vec<Layer> = own.recipe.layers.iter().map(layer).collect();
    let recipe = Recipe::new(Base::Shape(shape, all(shape.params())), own.recipe.colors).with_layers(layers).lit(own.recipe.light);
    Picture::new("By hand", recipe)
}

async fn older_versions_can_read_what_was_made(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    for style in stand.page(|page, _| page.styles()) {
        stand.pick(&style);
        // The wildest ones have a turn on top.
        for wild in [0.35, 1.0] {
            stand.page(|page, cx| page.wish_for(None, wild, cx));
            stand.take_all();
            stand.more();
        }
    }
    let made = stand.made().expect("a collection");
    assert_eq!(made.pictures.len(), 22 * ROUND);
    for id in &made.pictures {
        let own = stand.picture(id).unwrap();
        let text = std::fs::read_to_string(stand.folder.picture_file(id)).expect("a file");
        let known = String::from_utf8(json::to_vec(&by_hand(&own)).unwrap()).unwrap();
        let new: Vec<_> = keys(&text).difference(&keys(&known)).cloned().collect();
        assert!(new.is_empty(), "{}: {new:?}", own.name);
        assert!(keys(&text).contains("colors"), "they are read at all");
        assert!(own.recipe.unread.is_empty() && own.recipe.missing().is_none());
    }
}
