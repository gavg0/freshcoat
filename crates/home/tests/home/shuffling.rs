//! Which picture Shuffle's buttons mean, and that it is the Shuffle page's own.

use freshcoat_home::Tool;
use freshcoat_model::Route;
use freshcoat_shuffle::{ShuffleWall, Verdict};
use gpui::AsyncApp;

use crate::{stand::Stand, tests};

tests![
    another_one_goes_on_and_back,
    fast_presses_do_not_pile_up,
    save_keeps_the_one_that_is_there_and_takes_it_out_again,
    what_was_saved_stays_when_it_goes_back,
    what_the_shuffle_page_kept_stays_too,
    what_was_saved_teaches_the_dice,
    put_it_on_keeps_and_sets_it,
    the_shuffle_page_has_the_very_picture,
    more_like_this_begins_with_it,
    change_it_opens_the_kept_one,
];

async fn another_one_goes_on_and_back(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let first = stand.one();
    let next = stand.dice(|dice| dice.coming().next().expect("a next one").recipe.clone());
    assert_eq!(stand.shown(), first);
    stand.page(|page, cx| page.another(cx));
    assert_eq!((stand.one(), stand.shown()), (next.clone(), next));
    stand.page(|page, cx| page.take_back(cx));
    assert_eq!((stand.one(), stand.shown()), (first.clone(), first));
}

async fn fast_presses_do_not_pile_up(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    for _ in 0..6 {
        stand.page(|page, cx| page.another(cx));
        assert_eq!(stand.shown(), stand.one());
    }
    // One is on its way, and it is the last one.
    assert!(stand.page(|page, _| page.tools().shuffle.is_turning()));
    let last = stand.one();
    stand.until("the last one", |stand| !stand.page(|page, _| page.tools().shuffle.is_turning())).await;
    assert_eq!(stand.shown(), last);
}

async fn save_keeps_the_one_that_is_there_and_takes_it_out_again(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let (one, before) = (stand.one(), stand.count());
    stand.page(|page, cx| page.save(cx));
    assert_eq!((stand.count(), stand.one()), (before + 1, one.clone()));
    assert!(stand.go(|model, _| model.picture_like(&one).is_some()));
    stand.page(|page, cx| page.save(cx));
    assert_eq!((stand.count(), stand.one()), (before, one));
}

async fn what_was_saved_stays_when_it_goes_back(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let before = stand.count();
    stand.page(|page, cx| {
        page.save(cx);
        page.another(cx);
        page.take_back(cx);
    });
    assert_eq!(stand.count(), before + 1);
}

async fn what_the_shuffle_page_kept_stays_too(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let (one, before) = (stand.one(), stand.count());
    let model = stand.model.clone();
    stand.page(|page, cx| page.dice().clone().update(cx, |dice, cx| dice.answer(Verdict::Keep, &model, cx)));
    assert_eq!(stand.count(), before + 1);
    stand.page(|page, cx| page.take_back(cx));
    assert_eq!((stand.count(), stand.one()), (before + 1, one));
}

async fn what_was_saved_teaches_the_dice(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let taste = |stand: &Stand| stand.dice(|dice| dice.taste().clone());
    let before = taste(&stand);
    stand.page(|page, cx| page.another(cx));
    assert_eq!(taste(&stand), before, "going on is no opinion");
    stand.page(|page, cx| {
        page.save(cx);
        page.another(cx);
    });
    assert_ne!(taste(&stand), before);
    stand.page(|page, cx| page.take_back(cx));
    assert_eq!(taste(&stand), before, "and it is taken back with it");
}

async fn put_it_on_keeps_and_sets_it(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let (one, before) = (stand.one(), stand.count());
    stand.page(|page, cx| page.put_one_on(cx));
    let id = stand.go(|model, _| model.picture_like(&one).expect("kept").id.clone());
    assert!(stand.is_on(&id) && stand.count() == before + 1);
    // A second time it is the same one.
    stand.page(|page, cx| page.put_one_on(cx));
    assert_eq!(stand.count(), before + 1);
}

async fn the_shuffle_page_has_the_very_picture(cx: AsyncApp) {
    let stand = Stand::new(cx.clone()).await;
    stand.page(|page, cx| page.another(cx));
    let one = stand.one();
    stand.page(|page, cx| page.go_to(Tool::Shuffle, cx));
    assert_eq!(stand.route(), Route::Shuffle);
    // What the page does with it.
    let wall = cx.update(|cx| ShuffleWall::of(&stand.model, false, cx));
    assert!(cx.update(|cx| wall.read(cx).stays_put && wall.read(cx).one().is_some_and(|there| there.recipe == one)));
    cx.update(|cx| wall.update(cx, |wall, cx| wall.answer(Verdict::Next, &stand.model, cx)));
    stand.back();
    assert_ne!(stand.one(), one);
    assert_eq!(stand.shown(), stand.one());
}

async fn more_like_this_begins_with_it(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let one = stand.one();
    stand.page(|page, cx| page.more_like_one(cx));
    assert_eq!(stand.route(), Route::Shuffle);
    assert!(stand.dice(|dice| dice.stays_put && dice.like.as_ref().is_some_and(|like| like.recipe == one)));
}

async fn change_it_opens_the_kept_one(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let one = stand.one();
    stand.page(|page, cx| {
        page.save(cx);
        page.change_one(cx);
    });
    assert_eq!(stand.route(), Route::Studio);
    let (draft, kept) = stand.go(|model, _| (model.draft.clone().expect("a draft"), model.picture_like(&one).map(|kept| kept.id.clone())));
    assert_eq!((draft.recipe, draft.picture), (one, kept));
}
