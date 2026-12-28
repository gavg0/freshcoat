//! What came in is where one looks, and a new collection begins with what is chosen.

use freshcoat_kit::{Showing, Size};
use freshcoat_library::{LibraryPage, Mark, announce};
use freshcoat_model::Section;
use freshcoat_wall::{Filter, Piece};
use gpui::{AppContext, AsyncApp};

use crate::{stand::Stand, tests};

tests!(
    what_came_is_lit_and_nothing_hides_it,
    a_page_that_opens_for_it_lights_it_too,
    a_new_collection_begins_with_the_chosen_ones,
    the_place_for_photos_is_the_last_one,
);

async fn what_came_is_lit_and_nothing_hides_it(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let photos = [stand.photo("One.jpg", "starter-golden-pour"), stand.photo("Two.jpg", "starter-slow-halo")];
    let filter = Filter { is_loose: true, is_dark: Some(true), ..Filter::default() };
    stand.page(|page, cx| page.wall().clone().update(cx, |wall, cx| wall.set_filter(filter, cx)));
    let count = stand.whole().pictures.len();
    stand.go(|model, cx| model.take_in(photos.to_vec(), None, cx)).await;
    stand.until(|| stand.whole().pictures.len() == count + 2).await;
    stand.until(|| stand.page(|page, _| page.lit().len() == 2)).await;
    assert_eq!(stand.page(|page, _| page.take_goes()), Some((Section::Pictures, true)));
    let plan = stand.page(|page, cx| page.hang_for(Size::new(1728.0, 1080.0), cx));
    let lit = stand.page(|page, _| page.lit().to_vec());
    let own = plan.hung.pieces.iter().filter(|(piece, _)| matches!(piece, Piece::Picture(_)));
    let first: Vec<_> = own.take(2).map(|(piece, _)| piece.showing()).collect();
    assert!(lit.iter().all(|id| first.contains(&Showing::Picture(id.clone()))), "they stand in front");
    std::fs::remove_dir_all(photos[0].parent().unwrap()).ok();
}

async fn a_page_that_opens_for_it_lights_it_too(cx: AsyncApp) {
    let stand = Stand::new(1, cx.clone());
    let ids = stand.ids[4..6].to_vec();
    let open = || cx.update(|cx| cx.new(|cx| LibraryPage::build(stand.model.clone(), stand.navigator.clone(), cx)));
    cx.update(|cx| announce(ids.clone(), cx));
    let page = open();
    let lit = cx.clone().update_entity(&page, |page, _| (page.lit().to_vec(), page.take_goes()));
    assert_eq!(lit, (ids, Some((Section::Pictures, false))));
    let next = open();
    assert!(cx.clone().update_entity(&next, |page, _| page.lit().is_empty()), "only once");
}

async fn a_new_collection_begins_with_the_chosen_ones(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    let chosen = stand.ids[5..8].to_vec();
    stand.page(|page, cx| {
        let hung = page.hang_for(Size::new(1728.0, 1080.0), cx).hung.clone();
        page.wall().clone().update(cx, |wall, cx| {
            wall.hang(hung);
            wall.choose(|selection| chosen.iter().for_each(|id| selection.toggle(id)), cx);
        });
        page.make_collection(cx);
    });
    let after = stand.whole();
    let made: Vec<_> = after.collections.iter().filter(|(id, _)| !before.collections.contains_key(*id)).collect();
    assert_eq!(made.len(), 1);
    let mut has = made[0].1.pictures.clone();
    has.sort();
    let mut chosen = chosen;
    chosen.sort();
    assert_eq!(has, chosen);
}

async fn the_place_for_photos_is_the_last_one(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    for width in [1060.0, 1440.0, 1728.0, 2560.0] {
        let plan = stand.page(|page, cx| page.hang_for(Size::new(width, 900.0), cx));
        let add = plan.place(Mark::Add).unwrap();
        let own = plan.hung.pieces.iter().filter(|(piece, _)| stand.ids.iter().any(|id| piece.showing() == Showing::Picture(id.clone())));
        for (_, place) in own {
            assert!((place.y, place.x) < (add.y, add.x), "{width}: {place:?} comes after {add:?}");
        }
    }
}
