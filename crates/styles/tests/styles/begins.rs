//! Where the page begins, where the way back leads, and which collection the pictures go into.

use freshcoat_kit::{PhotoBase, PhotoBaseSource, Recipe};
use freshcoat_model::{Like, Route};
use gpui::AsyncApp;

use crate::{
    stand::{Stand, WINDOW},
    tests,
};

tests![
    the_way_back_leads_to_the_styles_first,
    a_second_style_after_that_begins_a_collection_of_its_own,
    another_style_on_the_wall_goes_into_the_same_collection,
    more_in_this_style_goes_into_that_collection,
    an_old_collection_that_was_emptied_stays,
    more_like_this_makes_a_collection_of_its_own,
    what_has_no_look_begins_with_the_styles,
];

fn is_on_the_wall(stand: &Stand) -> bool {
    stand.page(|page, _| page.is_on_the_wall())
}

async fn the_way_back_leads_to_the_styles_first(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    assert_eq!((is_on_the_wall(&stand), stand.back_title().as_deref()), (false, Some("Library")));
    stand.pick("Rain");
    assert_eq!((is_on_the_wall(&stand), stand.back_title().as_deref()), (true, Some("Styles")));
    stand.click(0, 1);
    let with = stand.whole();
    stand.back();
    assert_eq!((stand.route(), is_on_the_wall(&stand)), (Route::Styles(Like::Nothing), false));
    assert_eq!((stand.page(|page, _| page.rounds()), stand.back_title().as_deref()), (0, Some("Library")));
    assert_eq!(stand.whole(), with, "what was taken is in the library");
    let said = stand.read(|model| model.notice().map(|notice| notice.text.to_string()));
    assert_eq!(said.as_deref(), Some("Rain is in your library"));
    stand.back();
    assert_eq!(stand.route(), Route::LIBRARY);
}

async fn a_second_style_after_that_begins_a_collection_of_its_own(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    stand.pick("Rain");
    stand.click(0, 1);
    let first = stand.made().unwrap();
    stand.back();
    assert!(stand.made().is_none());
    stand.pick("Velvet");
    assert_eq!((is_on_the_wall(&stand), stand.back_title().as_deref()), (true, Some("Styles")));
    stand.click(0, 3);
    let second = stand.made().unwrap();
    assert_ne!(second.id, first.id);
    assert_eq!((second.name.as_str(), second.pictures.len()), ("Velvet", 1));
    assert_eq!(stand.own(&first.id), first, "the first one stays as it was");
    // The same style once more: two of that name can't be told apart.
    stand.back();
    stand.pick("Rain");
    stand.click(0, 0);
    assert_eq!(stand.made().unwrap().name, "Rain 2");
    assert_eq!(stand.own(&first.id), first);
}

async fn another_style_on_the_wall_goes_into_the_same_collection(cx: AsyncApp) {
    let stand = Stand::open(Like::Nothing, cx);
    stand.pick("Rain");
    stand.click(0, 1);
    stand.pick("Velvet");
    stand.click(1, 2);
    stand.page(|page, cx| page.more_like(1, 4, cx));
    let like = stand.tile(1, 4).0;
    assert!(stand.page(|page, _| page.styles()).contains(&like), "the picture has a strip of its own");
    stand.click(2, 0);
    let made = stand.made().unwrap();
    assert_eq!((made.name.as_str(), made.pictures.len()), ("Rain", 3), "it keeps the name it began with");
    stand.back();
    assert!(!is_on_the_wall(&stand), "one way back, however many styles it were");
    assert!(!stand.page(|page, _| page.styles()).contains(&like));
    // Two together have both names.
    stand.pick("Rain");
    stand.page(|page, cx| page.pick_style("Velvet", true, cx));
    stand.click(1, 0);
    assert_eq!(stand.made().unwrap().name, "Rain and velvet");
}

async fn more_in_this_style_goes_into_that_collection(cx: AsyncApp) {
    let stand = Stand::new(cx);
    let (mine, old) = stand.mine();
    let before = stand.whole();
    stand.visit(Like::Collection(mine.clone()), WINDOW);
    assert_eq!((is_on_the_wall(&stand), stand.page(|page, _| page.rounds())), (true, 1));
    assert_eq!(stand.page(|page, _| (page.styles()[0].clone(), page.collection().map(str::to_owned))), ("Mine".into(), Some(mine.clone())));
    assert_eq!(stand.whole(), before, "opening it changes nothing");
    [4, 2].into_iter().for_each(|tile| stand.click(0, tile));
    let after = stand.own(&mine);
    assert_eq!((&after.pictures[..2], after.pictures.len()), (&old[..], 4), "behind what it had");
    assert_eq!(stand.inside(&after)[2..], [4, 2].map(|tile| stand.tile(0, tile)).map(|(name, recipe, _)| (name, recipe)));
    assert_eq!(stand.whole().collections.len(), before.collections.len());
    [4, 2].into_iter().for_each(|tile| stand.click(0, tile));
    assert_eq!(stand.whole(), before, "the old ones stay");
    assert_eq!(stand.back_title().as_deref(), Some("Library"));
    stand.back();
    assert_eq!(stand.route(), Route::LIBRARY, "back leaves at once");
}

async fn an_old_collection_that_was_emptied_stays(cx: AsyncApp) {
    let stand = Stand::new(cx);
    let (mine, old) = stand.mine();
    stand.visit(Like::Collection(mine.clone()), WINDOW);
    stand.click(0, 0);
    stand.go(|model, cx| old.iter().for_each(|id| model.take_out(id, &mine, cx)));
    stand.click(0, 0);
    assert_eq!(stand.own(&mine).pictures, [""; 0]);
    assert!(old.iter().all(|id| stand.picture(id).is_some()), "what was taken out elsewhere is still in the library");
    stand.click(0, 1);
    assert_eq!((stand.own(&mine).pictures.len(), stand.made().unwrap().id), (1, mine), "and it goes on in there");
}

async fn more_like_this_makes_a_collection_of_its_own(cx: AsyncApp) {
    let stand = Stand::new(cx);
    let (mine, old) = stand.mine();
    let picture = stand.picture(&old[0]).unwrap();
    let before = stand.whole();
    stand.visit(Like::Picture(old[0].clone()), WINDOW);
    assert_eq!((is_on_the_wall(&stand), stand.page(|page, _| page.styles()[0].clone())), (true, picture.name.clone()));
    assert!(stand.made().is_none());
    stand.click(0, 6);
    let made = stand.made().unwrap();
    assert_eq!((made.name.as_str(), made.pictures.len()), (picture.name.as_str(), 1));
    assert!(made.id != mine && !made.pictures.contains(&old[0]), "only the new one is in it");
    let after = stand.whole();
    assert!(before.pictures.iter().all(|(id, own)| after.pictures[id] == *own), "the picture stays as it is");
    stand.click(0, 6);
    assert_eq!(stand.whole(), before);
    stand.back();
    assert_eq!(stand.route(), Route::LIBRARY);
}

/// A link or a menu from before the picture was changed.
async fn what_has_no_look_begins_with_the_styles(cx: AsyncApp) {
    let stand = Stand::new(cx);
    let photo = Recipe::plain(PhotoBase::new(PhotoBaseSource::File("0000.heic".into())));
    let id = stand.go(|model, cx| model.keep(&photo, Some("Harbour"), None, cx).id);
    for like in [Like::Picture(id), Like::Picture("nobody".into()), Like::Collection("nobody".into())] {
        stand.visit(like.clone(), WINDOW);
        assert!(!is_on_the_wall(&stand), "{like:?}");
        stand.pick("Rain");
        stand.click(0, 0);
        assert_eq!(stand.made().unwrap().pictures.len(), 1, "{like:?}");
        stand.click(0, 0);
        stand.leave();
    }
}
