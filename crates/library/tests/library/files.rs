//! New collections, photos from Finder and deleting: everything ends where it belongs, and comes back with Undo.

use std::path::Path;

use freshcoat_kit::{Showing, Size};
use freshcoat_library::What;
use freshcoat_wall::Filter;
use gpui::{AppContext, AsyncApp};

use crate::{stand::Stand, tests};

tests!(
    a_dropped_photo_is_kept_and_picked,
    several_photos_and_one_that_is_none,
    photos_on_a_display,
    photos_on_a_collection,
    a_page_that_is_gone_loses_nothing,
    a_new_collection_with_what_was_dropped_on_it,
    deleting_several_and_undo,
    deleting_what_is_up_and_undo,
);

fn clear(photo: &Path) {
    std::fs::remove_dir_all(photo.parent().unwrap()).ok();
}

async fn a_dropped_photo_is_kept_and_picked(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    let photo = stand.photo("Evening walk.jpg", "starter-golden-pour");
    stand.page(|page, cx| page.take(vec![photo.clone()], cx));
    stand.until(|| stand.what().0 == What::Picked).await;
    let (_, Some(Showing::Picture(id))) = stand.what() else { panic!("{:?}", stand.what()) };
    assert_eq!(stand.read(|model| model.picture(&id).unwrap().name.clone()), "Evening walk");
    assert_eq!(stand.whole().state, before.state, "the desktop stays as it is");
    assert_eq!(stand.whole().collections, before.collections);
    assert!(stand.read(|model| model.photo_in_hand.is_none()));
    assert!(photo.exists(), "the file itself stays");
    stand.undo();
    assert_eq!(stand.whole(), before);
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
    clear(&photo);
}

async fn several_photos_and_one_that_is_none(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    let photos = [stand.photo("One.jpg", "starter-golden-pour"), stand.photo("Two.jpg", "starter-slow-halo")];
    let broken = photos[0].with_file_name("Notes.jpg");
    std::fs::write(&broken, "no picture").unwrap();
    stand.page(|page, cx| {
        page.wall().clone().update(cx, |wall, cx| wall.set_filter(Filter { is_dark: Some(true), ..Filter::default() }, cx))
    });
    stand.page(|page, cx| page.take(vec![photos[0].clone(), broken.clone(), photos[1].clone()], cx));
    stand.until(|| stand.whole().pictures.len() == before.pictures.len() + 2).await;
    stand.settle().await;
    assert!(!stand.page(|page, cx| page.wall().read(cx).memory.filter.is_on()), "what came can be seen");
    stand.undo();
    assert_eq!(stand.whole(), before);
    // One of two: it is kept, and the other one isn't kept quiet about.
    stand.page(|page, cx| page.take(vec![photos[0].clone(), broken.clone()], cx));
    stand.until(|| stand.what().0 == What::Picked).await;
    let said = stand.notice().unwrap();
    assert!(said.contains("Added One") && said.contains("Notes"), "{said}");
    stand.undo();
    assert_eq!(stand.whole(), before);
    stand.page(|page, cx| page.take(vec![broken], cx));
    stand.settle().await;
    assert_eq!(stand.whole(), before);
    assert!(stand.read(|model| model.notice().is_some_and(|notice| notice.is_problem)));
    clear(&photos[0]);
}

async fn photos_on_a_display(cx: AsyncApp) {
    let stand = Stand::new(3, cx);
    stand.page(|page, cx| page.set_each(true, cx));
    let before = stand.whole();
    let photos = [stand.photo("One.jpg", "starter-golden-pour"), stand.photo("Two.jpg", "starter-slow-halo")];
    stand.page(|page, cx| page.take_on_display(photos.to_vec(), Some("38".into()), cx));
    stand.until(|| stand.on(Some("38")) != Some(stand.desk())).await;
    let Some(Showing::Picture(id)) = stand.on(Some("38")) else { panic!("no picture") };
    assert_eq!(stand.read(|model| model.picture(&id).unwrap().name.clone()), "One");
    assert_eq!((stand.on(Some("mbp")), stand.on(Some("studio"))), (Some(stand.desk()), Some(stand.desk())));
    assert_eq!(stand.whole().pictures.len(), before.pictures.len() + 2, "the other one is in the library");
    stand.undo();
    assert_eq!(stand.whole().state, before.state);
    clear(&photos[0]);
}

async fn photos_on_a_collection(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    let photo = stand.photo("One.jpg", "starter-golden-pour");
    stand.go(|model, cx| model.take_in(vec![photo.clone()], Some(&stand.desk), cx)).await;
    stand.until(|| stand.own(&stand.desk).pictures.len() == 5).await;
    assert_eq!(stand.own(&stand.desk).pictures[..4], stand.ids[..4]);
    stand.undo();
    assert_eq!(stand.whole(), before);
    clear(&photo);
}

async fn a_page_that_is_gone_loses_nothing(cx: AsyncApp) {
    let stand = Stand::new(1, cx.clone());
    let photo = stand.photo("One.jpg", "starter-golden-pour");
    let count = stand.whole().pictures.len();
    let page = cx.update(|cx| cx.new(|cx| freshcoat_library::LibraryPage::build(stand.model.clone(), stand.navigator.clone(), cx)));
    cx.clone().update_entity(&page, |page, cx| page.take(vec![photo.clone()], cx));
    drop(page);
    stand.until(|| stand.whole().pictures.len() == count + 1).await;
    clear(&photo);
}

async fn a_new_collection_with_what_was_dropped_on_it(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    let ids = stand.ids[4..7].to_vec();
    stand.page(|page, cx| page.wall().clone().update(cx, |wall, cx| wall.make_collection(ids.clone(), cx)));
    let after = stand.whole();
    let new: Vec<_> = after.collections.iter().filter(|(id, _)| !before.collections.contains_key(*id)).collect();
    let [(id, made)] = new[..] else { panic!("one new collection, not {}", new.len()) };
    assert_eq!(made.pictures, ids);
    assert_eq!((&after.pictures, &after.state), (&before.pictures, &before.state));
    let renaming = stand.page(|page, cx| page.wall().read(cx).memory.renaming.clone());
    assert_eq!(renaming, Some(Showing::Collection(id.clone())), "its name can be typed at once");
}

async fn deleting_several_and_undo(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    // Two of the collection that is on, and two that are in none.
    let chosen = [&stand.ids[1], &stand.ids[2], &stand.ids[5], &stand.ids[7]].map(Clone::clone);
    stand.page(|page, cx| {
        let hung = page.hang_for(Size::new(1728.0, 1080.0), cx).hung.clone();
        page.wall().clone().update(cx, |wall, cx| {
            wall.hang(hung);
            wall.choose(|selection| chosen.iter().for_each(|id| selection.toggle(id)), cx);
            wall.delete_chosen(cx);
        });
    });
    let after = stand.whole();
    assert_eq!(after.pictures.len(), before.pictures.len() - 4);
    assert!(chosen.iter().all(|id| !after.pictures.contains_key(id)));
    assert!(before.pictures.iter().all(|(id, one)| chosen.contains(id) || after.pictures.get(id) == Some(one)), "only the chosen ones go");
    assert_eq!(stand.on(None), Some(stand.desk()));
    assert_eq!(stand.what().0, What::On);
    stand.undo();
    assert_eq!(stand.whole(), before, "each is back at its place");
}

async fn deleting_what_is_up_and_undo(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    stand.go(|model, cx| model.set(stand.picture(6), None, cx));
    let before = stand.whole();
    stand.go(|model, cx| model.delete_from_library(&stand.ids[6..7], cx));
    let shown = stand.page(|page, _| (page.shown().what, page.shown().first.is_some(), page.shown().recipe.is_some()));
    assert_eq!(shown, (What::Left, true, true), "its last picture is still there, and there is something to put on");
    stand.undo();
    assert_eq!(stand.whole(), before);
    assert_eq!(stand.what(), (What::On, Some(stand.picture(6))));
}
