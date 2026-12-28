//! Recently deleted: thirty days to change one's mind, over a restart, with the photo and with the place in every collection.

use std::{fs, time::Duration};

use freshcoat_kit::{Date, PhotoBaseSource, Picture};
use freshcoat_model::{Gone, WallpaperModel};
use gpui::AsyncApp;

use crate::{desk::*, tests, unsaved::Full};

tests![
    it_comes_back_after_a_restart_to_where_it_was,
    a_collection_comes_back,
    after_thirty_days_it_is_no_longer_offered,
    its_photo_waits_with_it,
    for_good_takes_the_photo_along,
    for_good_leaves_a_photo_another_picture_shows,
    putting_back_can_be_undone,
    a_full_disk_is_said,
    empty_collections_are_said,
];

fn deleted(desk: &Desk) -> Vec<String> {
    desk.read(|model| model.recently_deleted().iter().map(|gone| gone.name().to_owned()).collect())
}

fn later(desk: &Desk, days: u64) -> Desk {
    let at: Date = freshcoat_kit::now() + Duration::from_secs(days * 86_400);
    Desk::at(at, vec![laptop()], false, Some(desk.folder.clone()), desk.cx.clone())
}

fn put_back(desk: &Desk, id: &str) {
    desk.go(|model, cx| model.put_back_deleted(&[id.to_owned()], cx));
}

/// A photo in the library: its picture and where the file is.
async fn photo(desk: &Desk, name: &str) -> (Picture, std::path::PathBuf) {
    let file = desk.photo(name);
    let known: Vec<String> = desk.read(|model| model.pictures().keys().cloned().collect());
    desk.go(|model, cx| model.take_in(vec![file], Some(GLASS), cx)).await;
    let new = move |model: &WallpaperModel| model.pictures().values().find(|own| !known.contains(&own.id)).cloned();
    let picture = desk.read(new).expect("it was kept");
    let PhotoBaseSource::File(name) = &picture.recipe.photo().unwrap().source else { panic!() };
    let file = desk.folder.photo_file(name).expect("its file");
    (picture, file)
}

async fn it_comes_back_after_a_restart_to_where_it_was(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let before = desk.collection(GLASS);
    let whole = desk.read(|model| model.picture(EMBER).cloned()).unwrap();
    desk.delete(EMBER);
    desk.go(|model, _| model.quit());

    let next = later(&desk, 3);
    assert_eq!(deleted(&next), std::slice::from_ref(&whole.name));
    assert_eq!(next.read(|model| model.recently_deleted()[0].days_left(model.now())), 27);
    put_back(&next, EMBER);
    assert_eq!(next.notice(), Some(format!("{} is back", whole.name)));
    let back = next.read(|model| model.picture(EMBER).cloned()).unwrap();
    assert_eq!(Picture { updated_at: whole.updated_at, ..back }, whole);
    assert_eq!((next.collection(GLASS).pictures, deleted(&next)), (before.pictures, vec![]));
}

async fn a_collection_comes_back(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let whole = desk.collection(HALO);
    desk.go(|model, cx| model.delete_collection(HALO, cx));
    let next = later(&desk, 1);
    assert_eq!(deleted(&next), std::slice::from_ref(&whole.name));
    put_back(&next, HALO);
    let back = next.collection(HALO);
    assert_eq!(freshcoat_kit::WallpaperCollection { updated_at: whole.updated_at, ..back }, whole);
}

async fn after_thirty_days_it_is_no_longer_offered(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    desk.delete(BLUE);
    assert_eq!(later(&desk, 29).read(|model| model.recently_deleted()[0].days_left(model.now())), 1);
    let late = later(&desk, 31);
    assert!(deleted(&late).is_empty());
    put_back(&late, BLUE);
    assert!(late.read(|model| model.picture(BLUE).is_none()));
    assert!(desk.folder.picture_file(BLUE).exists(), "a starter that was deleted doesn't come again");
}

async fn its_photo_waits_with_it(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let (picture, file) = photo(&desk, "beach.png").await;
    desk.delete(&picture.id);
    desk.go(|model, _| model.quit());
    for days in [1, 9, 20, 29] {
        let next = later(&desk, days);
        assert!(next.go(|model, cx| model.tidy(cx)).await.is_empty() && file.exists(), "after {days} days");
    }
    let next = later(&desk, 29);
    put_back(&next, &picture.id);
    for days in [30, 45] {
        assert!(later(&desk, days).go(|model, cx| model.tidy(cx)).await.is_empty() && file.exists());
    }
}

async fn for_good_takes_the_photo_along(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let (picture, file) = photo(&desk, "beach.png").await;
    desk.delete(&picture.id);
    desk.delete(BLUE);
    assert!(desk.go(|model, cx| model.delete_for_good(std::slice::from_ref(&picture.id), cx)));
    for _ in 0..200 {
        if !file.exists() {
            break;
        }
        desk.wait(5).await;
    }
    assert!(!file.exists());
    assert_eq!(deleted(&desk).len(), 1);
    // No step brings back a picture without its photo.
    while desk.go(|model, cx| model.undo(cx)) {}
    assert!(desk.read(|model| model.picture(BLUE).is_some() && model.picture(&picture.id).is_none()));
    assert!(later(&desk, 0).read(|model| model.picture(&picture.id).is_none()));
}

async fn for_good_leaves_a_photo_another_picture_shows(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let (picture, file) = photo(&desk, "beach.png").await;
    let other = desk.go(|model, cx| model.keep(&picture.recipe.clone(), Some("The same"), None, cx));
    desk.delete(&picture.id);
    desk.delete(&other.id);
    desk.go(|model, cx| model.delete_for_good(std::slice::from_ref(&picture.id), cx));
    desk.wait(200).await;
    assert!(file.exists(), "the other one can still come back");
    put_back(&desk, &other.id);
    assert!(desk.read(|model| model.picture(&other.id).is_some()));
}

async fn putting_back_can_be_undone(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    desk.go(|model, cx| model.delete_from_library(&[BLUE.into(), EMBER.into()], cx));
    let before: Vec<Gone> = desk.read(WallpaperModel::recently_deleted);
    desk.go(|model, cx| model.put_back_deleted(&[BLUE.into(), EMBER.into()], cx));
    assert_eq!(desk.notice().as_deref(), Some("2 pictures are back"));
    desk.undo();
    assert!(desk.read(|model| model.picture(BLUE).is_none() && model.picture(EMBER).is_none()));
    let dates = |all: &[Gone]| all.iter().map(|gone| (gone.id().to_owned(), gone.deleted_at())).collect::<Vec<_>>();
    assert_eq!(dates(&desk.read(WallpaperModel::recently_deleted)), dates(&before), "their month goes on");
}

async fn a_full_disk_is_said(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let (picture, file) = photo(&desk, "beach.png").await;
    desk.delete(&picture.id);
    {
        let _full = Full::new(desk.folder.pictures());
        put_back(&desk, &picture.id);
        assert!(desk.read(|model| model.notice().unwrap().is_problem && model.recently_deleted().len() == 1));
        assert!(!desk.go(|model, cx| model.delete_for_good(std::slice::from_ref(&picture.id), cx)));
        assert!(desk.read(|model| model.notice().unwrap().is_problem));
        desk.wait(100).await;
        assert!(file.exists() && fs::read(&file).is_ok());
    }
    put_back(&desk, &picture.id);
    assert!(desk.read(|model| model.picture(&picture.id).is_some()));
}

async fn empty_collections_are_said(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let all: Vec<String> = desk.read(|model| model.pictures().keys().cloned().collect());
    desk.go(|model, cx| model.delete_from_library(&all, cx));
    let filled = desk.read(|model| model.collections().len());
    let said = desk.notice().unwrap();
    assert_eq!(said, format!("Deleted {} pictures. {filled} collections are empty now", all.len()));
    desk.undo();
    let one = desk.go(|model, cx| model.new_collection("Mine", vec![BLUE.into()], freshcoat_kit::Mode::Single, cx));
    desk.delete(BLUE);
    assert!(desk.notice().unwrap().ends_with("Mine is empty now"), "{:?}", desk.notice());
    desk.undo();
    assert_eq!(desk.collection(&one.id).pictures, [BLUE]);
}
