//! Export, import and the photos nobody uses any more.

use std::time::Duration;

use freshcoat_kit::{Mode, Recipe};
use freshcoat_model::Draft;
use gpui::AsyncApp;

use crate::{desk::*, tests};

tests![
    a_collection_travels_with_its_photos_and_undo_takes_it_out_again,
    what_is_here_already_changes_nothing,
    what_the_page_saw_before_the_import_was_done_is_still_new,
    a_file_that_isnt_one_says_so,
    export_names,
    photos_nobody_uses_go_after_a_week,
];

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop()], false, cx)
}

async fn a_collection_travels_with_its_photos_and_undo_takes_it_out_again(cx: AsyncApp) {
    let (here, there) = (desk(cx.clone()), desk(cx));
    let photo = here.photo("beach.png");
    let photo = here.go(|model, cx| model.take_in(vec![photo], None, cx)).await.unwrap();
    let beach = here.go(|model, cx| model.keep_photo(&photo, cx));
    assert_eq!(beach.name, "beach");
    let mine = here.go(|model, cx| model.new_collection("Holiday", vec![beach.id.clone(), BLUE.into()], Mode::Interval, cx));
    let file = here.folder.root.join("Holiday.freshcoat");
    assert!(here.go(|model, cx| model.export_to(file.clone(), Vec::new(), vec![mine.id.clone()], cx)).await);
    assert_eq!(here.notice().as_deref(), Some("Exported Holiday.freshcoat"));

    let changes = there.driver.changes.get();
    let count = there.read(|model| model.pictures().len());
    assert!(there.go(|model, cx| model.import(file.clone(), cx)).await.is_some());
    assert!(there.notice().unwrap().starts_with("Added "), "{:?}", there.notice());
    assert_eq!(there.collection(&mine.id).pictures, mine.pictures);
    let recipe: Recipe = there.read(|model| model.picture(&beach.id).unwrap().recipe.clone());
    let source = &recipe.photo().unwrap().source;
    assert!(there.read(|model| freshcoat_render::PhotoSource::file(&*model.cache().shelf, source)).is_some());
    assert!(there.driver.changes.get() > changes);
    there.undo();
    assert!(there.read(|model| model.collection(&mine.id).is_none() && model.picture(&beach.id).is_none()));
    // Blue Sheets was there before.
    assert_eq!(there.read(|model| model.pictures().len()), count);
}

async fn what_is_here_already_changes_nothing(cx: AsyncApp) {
    let desk = desk(cx);
    let file = desk.folder.root.join("Posters.freshcoat");
    desk.go(|model, cx| model.export_to(file.clone(), Vec::new(), vec![POSTERS.into()], cx)).await;
    let before = desk.collection(POSTERS);
    desk.go(|model, cx| model.import(file, cx)).await;
    assert_eq!(desk.collection(POSTERS), before);
    assert_eq!(desk.notice().as_deref(), Some("Everything in this file is here already."));
}

/// The library is read again while the import still writes, as when its folder is watched.
async fn what_the_page_saw_before_the_import_was_done_is_still_new(cx: AsyncApp) {
    let (here, there) = (desk(cx.clone()), desk(cx));
    let mine = here.go(|model, cx| model.new_collection("Mine", vec![BLUE.into()], Mode::Interval, cx));
    let file = here.folder.root.join("Mine.freshcoat");
    here.go(|model, cx| model.export_to(file.clone(), Vec::new(), vec![mine.id.clone()], cx)).await;
    let task = there.go(|model, cx| model.import(file, cx));
    there.wait(0).await;
    // Nothing else runs on this thread meanwhile, so the model hears of the file on disk before it hears of the import.
    while !there.folder.collection_file(&mine.id).exists() {
        std::thread::sleep(Duration::from_millis(1));
    }
    there.go(|model, cx| model.refresh(cx));
    assert!(there.read(|model| model.collection(&mine.id).is_some()));
    task.await;
    assert_eq!(there.notice().as_deref(), Some("Added Mine"));
    there.undo();
    assert!(there.read(|model| model.collection(&mine.id).is_none()));
}

async fn a_file_that_isnt_one_says_so(cx: AsyncApp) {
    let desk = desk(cx);
    let file = desk.folder.root.join("words.freshcoat");
    std::fs::write(&file, "words").unwrap();
    assert!(desk.go(|model, cx| model.import(file, cx)).await.is_none());
    assert!(
        desk.read(|model| model.notice().is_some_and(|notice| notice.is_problem && notice.text.starts_with("That couldn't be imported")))
    );
}

async fn export_names(cx: AsyncApp) {
    let desk = desk(cx);
    let name = |pictures: &[&str], collections: &[&str]| {
        let own = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        desk.read(|model| model.export_name(&own(pictures), &own(collections)))
    };
    assert_eq!(name(&[BLUE], &[]), "Blue Sheets");
    assert_eq!(name(&[], &[GLASS]), "Glass Works");
    assert_eq!(name(&[BLUE, EMBER], &[]), "2 pictures");
    assert_eq!(name(&[], &[GLASS, HALO]), "2 collections");
    desk.go(|model, cx| model.rename_picture(BLUE, "../a/b: c", cx));
    assert_eq!(name(&[BLUE], &[]), "-a-b- c");
}

async fn photos_nobody_uses_go_after_a_week(cx: AsyncApp) {
    let first = desk(cx.clone());
    let mut brought = Vec::new();
    for name in ["kept.png", "drafted one.png", "dropped into it.png"] {
        let file = first.photo(name);
        brought.append(&mut first.go(|model, cx| model.bring_in(vec![file], cx)).await);
    }
    let photos = || std::fs::read_dir(first.folder.photos()).unwrap().flatten().filter(|file| file.file_name() != ".DS_Store").count();
    first.go(|model, cx| model.keep_photo(&brought[0], cx));
    let draft = Draft::new(Recipe::plain(brought[1].photo.clone()), "Beach");
    first.go(|model, _| model.draft = Some(draft.clone()));
    let before = photos();
    // Just dropped: it may still be used.
    assert!(first.go(|model, cx| model.tidy(cx)).await.is_empty());
    let later = |days: u64| now() + Duration::from_secs(days * 86_400);
    for (days, gone) in [(6, 0), (8, 1)] {
        let next = Desk::at(later(days), vec![laptop()], false, Some(first.folder.clone()), cx.clone());
        next.go(|model, _| model.draft = Some(draft.clone()));
        assert_eq!(next.go(|model, cx| model.tidy(cx)).await.len(), gone);
        assert_eq!(photos(), before - gone);
    }
}
