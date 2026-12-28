//! Shapes that come with somebody else's pictures.

use std::{cell::RefCell, fs, path::PathBuf, rc::Rc};

use freshcoat_kit::{Own, Picture, WaitingShape};
use freshcoat_model::{Arrived, WallpaperModel};
use gpui::AsyncApp;

use crate::{desk::*, files::*, tests};

tests![
    one_from_somebody_else_waits_for_a_yes,
    one_that_doesnt_work_here_is_never_used,
    a_file_of_that_name_is_never_written_over,
    who_asks_hears_of_those_that_wait,
];

/// Somebody else's picture with this shape, as a file. The shape is unknown again here.
async fn sent(id: &str, cx: &AsyncApp) -> (Desk, Picture, PathBuf, [u8; 3]) {
    let desk = desk(cx.clone());
    desk.until(WallpaperModel::knows_shapes).await;
    put(&desk.folder, id, &plain("Plain", 0.0));
    look(&desk).await;
    let picture = keep(&desk, id);
    let seen = middle(&desk, &picture.recipe);
    let file = desk.folder.root.join("Sent.freshcoat");
    // Right after it was made: how it looks is drawn on the way out.
    assert!(desk.go(|model, cx| model.export_to(file.clone(), vec![picture.id.clone()], Vec::new(), cx)).await);
    desk.until_measured().await;
    Own::checked(id).unwrap().take_away();
    (desk, picture, file, seen)
}

/// A library in which a picture waits for this shape since the last start.
async fn waiting(id: &str, text: &str, cx: AsyncApp) -> (Desk, Desk, Picture) {
    let before = desk(cx);
    before.folder.let_shape_wait(id, &WaitingShape { text: text.into(), came_with: String::new() }).unwrap();
    let picture = Picture::new("Mine", with(id));
    before.folder.save_picture(&picture).unwrap();
    let here = Desk::fresh(vec![laptop()], before.folder.clone(), before.cx.clone());
    here.go(|model, cx| model.start(cx));
    here.until(WallpaperModel::knows_shapes).await;
    (before, here, picture)
}

async fn one_from_somebody_else_waits_for_a_yes(cx: AsyncApp) {
    let (_from, picture, file, seen) = sent("travel-a", &cx).await;
    let own = Own::checked("travel-a").unwrap();
    let here = desk(cx);
    here.until(WallpaperModel::knows_shapes).await;
    let came = here.go(|model, cx| model.import(file, cx)).await.unwrap();
    assert_eq!((came.new_pictures.len(), &came.shapes[..]), (1, &[own][..]));
    assert_eq!(here.notice().as_deref(), Some("Added Mine"));
    look(&here).await;
    let waits = |desk: &Desk| {
        let lack = desk.read(|model| model.lack(&picture.recipe)).expect("nobody has said yes");
        assert!(lack.waits && lack.is_drawn && !own.is_here() && !desk.folder.shape_file("travel-a").exists());
        assert_eq!(lack.line(), "Its shape Plain waits for your yes. This is how it looked last");
        assert!(is_near(middle(desk, &picture.recipe), seen), "it doesn't look as it did there");
    };
    waits(&here);
    let next = Desk::fresh(vec![laptop()], here.folder.clone(), here.cx.clone());
    next.go(|model, cx| model.start(cx));
    next.until(WallpaperModel::knows_shapes).await;
    waits(&next);

    assert_eq!(here.go(|model, cx| model.use_shapes(&[own], cx)).await, Ok(()));
    assert_eq!(here.notice().as_deref(), Some("Plain is used now"));
    assert!(own.is_here() && here.read(|model| model.lack(&picture.recipe)).is_none());
    assert_eq!(fs::read_to_string(here.folder.shape_file("travel-a")).unwrap(), plain("Plain", 0.0));
    here.undo();
    waits(&here);
    here.go(|model, cx| model.redo(cx));
    assert!(own.is_here());
}

async fn one_that_doesnt_work_here_is_never_used(cx: AsyncApp) {
    let (_before, here, picture) = waiting("travel-b", BROKEN, cx).await;
    let own = Own::checked("travel-b").unwrap();
    let said = here.go(|model, cx| model.use_shapes(&[own], cx)).await.unwrap_err();
    assert!(said.contains("doesn't work on this Mac. Line 4: "), "{said}");
    assert!(!own.is_here() && !here.folder.shape_file("travel-b").exists());
    assert!(here.read(|model| model.lack(&picture.recipe)).is_some_and(|lack| lack.waits), "it can be tried again");
    assert_eq!(here.notice(), None, "whoever asked says it");
}

async fn a_file_of_that_name_is_never_written_over(cx: AsyncApp) {
    let (_before, here, _) = waiting("travel-c", &plain("Plain", 1.0), cx).await;
    // Put there a moment ago, and nobody has looked at it yet.
    put(&here.folder, "travel-c", "// my own notes");
    let own = Own::checked("travel-c").unwrap();
    let said = here.go(|model, cx| model.use_shapes(&[own], cx)).await.unwrap_err();
    assert!(said.contains("another travel-c.metal"), "{said}");
    assert_eq!(fs::read_to_string(here.folder.shape_file("travel-c")).unwrap(), "// my own notes");
}

async fn who_asks_hears_of_those_that_wait(cx: AsyncApp) {
    let (_before, here, _) = waiting("travel-d", &plain("Plain", 1.0), cx).await;
    let heard = Rc::new(RefCell::new(Vec::new()));
    let listens = here.cx.update(|cx| {
        let heard = heard.clone();
        cx.subscribe(&here.model, move |_, what: &Arrived, _| heard.borrow_mut().push(what.clone()))
    });
    let (own, unknown) = (Own::checked("travel-d").unwrap(), Own::checked("travel-unknown").unwrap());
    here.go(|model, cx| model.ask_about_shapes(vec![unknown], cx));
    here.go(|model, cx| model.ask_about_shapes(vec![unknown, own], cx));
    assert_eq!(*heard.borrow(), [Arrived::Shapes(vec![own])]);
    drop(listens);
}
