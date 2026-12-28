//! Photos from Finder, and what the Studio gets of them.

use std::path::PathBuf;

use freshcoat_home::Tool;
use freshcoat_kit::{Base, PhotoBase, PhotoBaseSource};
use freshcoat_model::{Route, fixtures};
use gpui::AsyncApp;

use crate::{stand::Stand, tests};

tests![
    the_studio_gets_the_picture_that_is_shown,
    one_photo_goes_under_the_glass,
    several_photos_are_kept,
    one_photo_among_other_files_is_kept,
    a_file_that_is_no_photo_changes_nothing,
];

fn files(stand: &Stand, starters: &[&str]) -> Vec<PathBuf> {
    stand.go(|model, _| {
        let folder = model.folder.root.join("files");
        starters
            .iter()
            .map(|id| {
                let file = folder.join(format!("{id}.jpg"));
                fixtures::photo_file(model, id, &file).expect("a photo");
                file
            })
            .collect()
    })
}

fn photo(stand: &Stand) -> Option<PhotoBase> {
    stand.page(|page, _| page.tools().studio.photo.as_ref().map(|photo| photo.photo.clone()))
}

async fn the_studio_gets_the_picture_that_is_shown(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    stand.page(|page, cx| page.open_studio(cx));
    let shown = stand.page(|page, _| page.tools().studio.recipe.clone());
    let draft = stand.go(|model, _| model.draft.clone()).expect("a draft");
    assert_eq!((draft.recipe, draft.picture, stand.route()), (shown, None, Route::Studio));
}

async fn one_photo_goes_under_the_glass(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let glass = stand.page(|page, _| page.tools().studio.recipe.layers.clone());
    let (before, files) = (stand.count(), files(&stand, &["starter-golden-pour"]));
    stand.page(|page, cx| page.take_photos(files, [0.5; 2], cx));
    assert!(stand.open() == Tool::Studio && stand.page(|page, _| page.tools().studio.is_copying));
    stand.until("the photo", |stand| photo(stand).is_some()).await;
    let recipe = stand.page(|page, _| page.tools().studio.recipe.clone());
    let photo = photo(&stand).expect("it is there");
    assert!(matches!(&recipe.base, Base::Photo(base) if *base == photo));
    assert_eq!((recipe.layers, stand.count()), (glass, before));
    // Its file is in the library folder and stays there while it is in hand.
    let PhotoBaseSource::File(name) = &photo.source else { panic!("{:?} is no file", photo.source) };
    assert!(stand.go(|model, _| model.folder.photo_file(name)).is_some());
}

async fn several_photos_are_kept(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let (before, files) = (stand.count(), files(&stand, &["starter-golden-pour", "starter-cobalt-pour"]));
    stand.page(|page, cx| page.take_photos(files, [0.5; 2], cx));
    stand.until("both", |stand| stand.count() == before + 2).await;
    assert!(photo(&stand).is_none());
}

async fn one_photo_among_other_files_is_kept(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let (before, mut files) = (stand.count(), files(&stand, &["starter-golden-pour"]));
    let letter = files[0].with_file_name("letter.txt");
    std::fs::write(&letter, "no picture").expect("a file");
    files.push(letter);
    stand.page(|page, cx| page.take_photos(files, [0.5; 2], cx));
    stand.until("the photo", |stand| stand.count() == before + 1).await;
    let says = stand.go(|model, _| model.notice().map(|notice| (notice.text.to_string(), notice.action.is_some())));
    assert!(says.is_some_and(|(text, has_undo)| text.starts_with("Added") && has_undo));
    stand.go(|model, cx| model.perform_notice(cx));
    assert_eq!(stand.count(), before);
}

async fn a_file_that_is_no_photo_changes_nothing(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let shown = stand.page(|page, _| page.tools().studio.recipe.clone());
    let file = stand.go(|model, _| model.folder.root.join("letter.txt"));
    std::fs::write(&file, "no picture").expect("a file");
    stand.page(|page, cx| page.take_photos(vec![file], [0.5; 2], cx));
    stand.until("a word about it", |stand| stand.go(|model, _| model.notice().is_some_and(|notice| notice.is_problem))).await;
    stand.until("the end", |stand| !stand.page(|page, _| page.tools().studio.is_copying)).await;
    assert_eq!(stand.page(|page, _| page.tools().studio.recipe.clone()), shown);
}
