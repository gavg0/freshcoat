//! While the page is open, the library changes somewhere else too: on another page, by an agent, from the menu bar.

use freshcoat_kit::{Picture, Showing};
use freshcoat_model::Like;
use gpui::AsyncApp;

use crate::{
    stand::{Stand, WINDOW},
    tests,
};

tests![
    a_picture_somebody_renamed_stays_in_the_library,
    a_picture_somebody_changed_stays_in_the_library,
    a_picture_somebody_put_elsewhere_stays_in_the_library,
    a_picture_somebody_called_dark_stays_in_the_library,
    a_collection_that_is_on_is_emptied_and_stays,
    a_deleted_collection_makes_room_for_a_new_one,
    a_deleted_collection_that_comes_back_goes_on,
    a_deleted_picture_is_no_longer_taken,
    a_new_name_is_followed,
    undo_leads_back_to_the_collection_from_before,
    it_comes_back_under_the_name_it_had_last,
    undo_after_the_way_back_forgets_it_too,
];

fn open(cx: AsyncApp) -> Stand {
    let stand = Stand::open(Like::Nothing, cx);
    stand.pick("Rain");
    stand
}

/// Takes two, lets somebody do something to the first, and takes that out here.
fn taken_out_after(stand: &Stand, change: impl FnOnce(&Stand, &Picture)) -> Picture {
    [0, 1].into_iter().for_each(|tile| stand.click(0, tile));
    let made = stand.made().unwrap();
    let own = stand.picture(&made.pictures[0]).unwrap();
    change(stand, &own);
    let changed = stand.picture(&own.id).unwrap();
    assert_eq!(stand.taken(0), [0, 1], "it is still the one that was taken");
    stand.click(0, 0);
    assert_eq!((stand.taken(0), &stand.made().unwrap().pictures[..]), (vec![1], &made.pictures[1..]));
    assert_eq!(stand.picture(&own.id).as_ref(), Some(&changed), "it stays as somebody left it");
    stand.whole();
    changed
}

async fn a_picture_somebody_renamed_stays_in_the_library(cx: AsyncApp) {
    let stand = open(cx);
    let own = taken_out_after(&stand, |stand, own| stand.go(|model, cx| model.rename_picture(&own.id, "Kitchen window", cx)));
    assert_eq!(own.name, "Kitchen window");
    // The other one is as it was made, so it goes, and the collection with it.
    let id = stand.made().unwrap().pictures[0].clone();
    stand.click(0, 1);
    assert!(stand.made().is_none() && stand.picture(&id).is_none());
}

async fn a_picture_somebody_changed_stays_in_the_library(cx: AsyncApp) {
    let stand = open(cx);
    let own = taken_out_after(&stand, |stand, own| {
        let other = Picture { recipe: own.recipe.clone().with_grain(0.42), ..own.clone() };
        stand.go(|model, cx| assert!(model.save_picture(&other, cx)));
    });
    assert_eq!(own.recipe.grain, 0.42);
}

async fn a_picture_somebody_put_elsewhere_stays_in_the_library(cx: AsyncApp) {
    let stand = open(cx);
    let (mine, old) = stand.mine();
    let own = taken_out_after(&stand, |stand, own| {
        stand.go(|model, cx| assert!(model.add(std::slice::from_ref(&own.id), &mine, None, cx)));
    });
    assert_eq!(stand.own(&mine).pictures, [&old[..], &[own.id]].concat());
    let next = stand.made().unwrap().pictures[0].clone();
    stand.go(|model, cx| model.set(Showing::Picture(next.clone()), None, cx));
    stand.click(0, 1);
    assert!(stand.picture(&next).is_some(), "the one on the desktop stays too");
}

async fn a_picture_somebody_called_dark_stays_in_the_library(cx: AsyncApp) {
    let stand = open(cx);
    let own = taken_out_after(&stand, |stand, own| stand.go(|model, cx| model.set_counts_as_dark(Some(true), &own.id, cx)));
    assert_eq!(own.counts_as_dark, Some(true));
}

async fn a_collection_that_is_on_is_emptied_and_stays(cx: AsyncApp) {
    let stand = open(cx);
    stand.click(0, 0);
    let made = stand.made().unwrap();
    stand.go(|model, cx| model.put_on(Showing::Collection(made.id.clone()), None, cx));
    stand.click(0, 0);
    assert_eq!(stand.own(&made.id).pictures, [""; 0], "the desktop has nothing else to say what it is");
    stand.click(0, 1);
    assert_eq!((stand.own(&made.id).pictures.len(), stand.made().unwrap().id), (1, made.id));
}

async fn a_deleted_collection_makes_room_for_a_new_one(cx: AsyncApp) {
    let stand = open(cx);
    [0, 1].into_iter().for_each(|tile| stand.click(0, tile));
    let (first, learned) = (stand.made().unwrap(), stand.taste());
    stand.go(|model, cx| model.delete_collection(&first.id, cx));
    assert!(stand.made().is_none() && stand.taken(0).is_empty());
    assert_eq!(stand.taste(), learned, "its pictures are kept, and so is what Shuffle learned from them");
    stand.click(0, 2);
    let second = stand.made().unwrap();
    assert_ne!(second.id, first.id);
    assert_eq!((second.name.as_str(), second.pictures.len(), stand.taken(0)), ("Rain", 1, vec![2]));
    assert!(first.pictures.iter().all(|id| stand.picture(id).is_some()), "deleting a collection keeps its pictures");
    // The same when it was one that had been there before.
    let (mine, _) = stand.mine();
    stand.leave();
    stand.visit(Like::Collection(mine.clone()), WINDOW);
    stand.click(0, 0);
    stand.go(|model, cx| model.delete_collection(&mine, cx));
    stand.take_all();
    let third = stand.made().unwrap();
    assert!(third.id != mine && third.id != second.id);
    assert_eq!(third.pictures.len(), 15);
    stand.click(0, 3);
    assert_eq!(stand.made().unwrap().pictures.len(), 14);
}

async fn a_deleted_collection_that_comes_back_goes_on(cx: AsyncApp) {
    let stand = open(cx);
    [0, 1].into_iter().for_each(|tile| stand.click(0, tile));
    let (first, with, taste) = (stand.made().unwrap(), stand.whole(), stand.taste());
    stand.go(|model, cx| model.delete_collection(&first.id, cx));
    assert!(stand.undo());
    assert_eq!((stand.whole(), stand.taste(), stand.taken(0)), (with, taste, vec![0, 1]));
    stand.click(0, 2);
    assert_eq!((stand.made().unwrap().id, stand.made().unwrap().pictures.len()), (first.id, 3));
}

async fn a_deleted_picture_is_no_longer_taken(cx: AsyncApp) {
    let stand = open(cx);
    [0, 1].into_iter().for_each(|tile| stand.click(0, tile));
    let made = stand.made().unwrap();
    stand.go(|model, cx| model.delete_from_library(&made.pictures[..1], cx));
    assert_eq!(stand.taken(0), [1]);
    stand.click(0, 0);
    assert_eq!(stand.taken(0), [0, 1], "it can be taken once more");
    let there: Vec<_> = stand.made().unwrap().pictures.into_iter().filter(|id| stand.picture(id).is_some()).collect();
    assert_eq!(there.len(), 2);
}

async fn a_new_name_is_followed(cx: AsyncApp) {
    let stand = open(cx);
    stand.click(0, 0);
    let id = stand.made().unwrap().id;
    stand.go(|model, cx| model.rename_collection(&id, "Rainy days", cx));
    stand.click(0, 1);
    assert_eq!((stand.made().unwrap().id, stand.own(&id).name.as_str()), (id.clone(), "Rainy days"));
    assert!(stand.page(|page, _| page.own_names()).contains(&"Rainy days".to_owned()));
    stand.back();
    let said = stand.read(|model| model.notice().map(|notice| notice.text.to_string()));
    assert_eq!(said.as_deref(), Some("Rainy days is in your library"));
    // "More in this style": its strip has the name.
    stand.leave();
    stand.visit(Like::Collection(id.clone()), WINDOW);
    assert_eq!(stand.page(|page, _| page.styles()[0].clone()), "Rainy days");
    stand.go(|model, cx| model.rename_collection(&id, "Wet days", cx));
    assert_eq!(stand.page(|page, _| page.styles()[0].clone()), "Wet days");
}

async fn undo_leads_back_to_the_collection_from_before(cx: AsyncApp) {
    let stand = Stand::new(cx);
    let (mine, old) = stand.mine();
    stand.visit(Like::Collection(mine.clone()), WINDOW);
    stand.click(0, 0);
    let with = stand.whole();
    stand.go(|model, cx| model.delete_collection(&mine, cx));
    stand.click(0, 1);
    let second = stand.made().unwrap().id;
    assert_ne!(second, mine);
    stand.click(0, 1);
    stand.click(0, 2);
    assert_eq!(stand.taken(0), [2]);
    assert!(stand.undo());
    assert!(stand.made().is_none() && stand.taken(0).is_empty());
    assert!(stand.undo());
    assert_eq!((stand.made().unwrap().id, stand.taken(0)), (second, vec![1]));
    assert!(stand.undo() && stand.undo());
    assert_eq!((stand.whole(), stand.made().unwrap().id, stand.taken(0)), (with, mine.clone(), vec![0]));
    stand.click(0, 0);
    assert_eq!(stand.own(&mine).pictures, old, "and it is the old one again, which stays");
}

async fn it_comes_back_under_the_name_it_had_last(cx: AsyncApp) {
    let stand = open(cx);
    let name = || stand.made().map(|own| own.name);
    let turn = || [0, 0].into_iter().for_each(|tile| stand.click(0, tile));
    stand.click(0, 0);
    let id = stand.made().unwrap().id;
    stand.go(|model, cx| model.rename_collection(&id, "Rainy days", cx));
    for _ in 0..2 {
        turn();
        assert_eq!(name().as_deref(), Some("Rainy days"), "somebody called it that");
    }
    assert!((0..4).all(|_| stand.undo()));
    assert_eq!(name().as_deref(), Some("Rainy days"));
    assert!(stand.undo());
    assert_eq!(name().as_deref(), Some("Rain"));
    turn();
    assert_eq!(name().as_deref(), Some("Rain"), "and took it back");
}

async fn undo_after_the_way_back_forgets_it_too(cx: AsyncApp) {
    let stand = open(cx);
    let (before, taste) = (stand.whole(), stand.taste());
    stand.click(0, 0);
    stand.back();
    assert!(stand.undo());
    assert_eq!(stand.whole(), before);
    assert_eq!(stand.taste(), taste, "the picture is gone, and what Shuffle learned from it");
}
