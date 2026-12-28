//! What a wall does when the disk is full: here a folder nothing can be written to.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use freshcoat_kit::{Recipe, Samples, Showing};
use gpui::AsyncApp;

use crate::{
    memory::{Desk, GLASS},
    tests,
};

tests![
    a_collection_that_wasnt_made_isnt_gone_to,
    a_copy_that_wasnt_made_isnt_scrolled_to,
    a_picture_that_couldnt_be_deleted_stays_open,
    pictures_that_couldnt_be_deleted_stay_chosen,
];

/// Until it is dropped.
struct Full(PathBuf);

impl Full {
    fn new(folder: PathBuf) -> Self {
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        Self(folder)
    }
}

impl Drop for Full {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755)).ok();
    }
}

impl Desk {
    fn full(&self, pictures: bool) -> Full {
        Full::new(self.go(|model, _| if pictures { model.folder.pictures() } else { model.folder.collections() }))
    }

    fn assert_problem(&self) {
        let notice = self.go(|model, _| model.notice().cloned()).expect("something is said");
        assert!(notice.is_problem && notice.text.contains("couldn't be saved"), "{}", notice.text);
    }

    fn collections(&self) -> usize {
        self.go(|model, _| model.collections().len())
    }
}

async fn a_collection_that_wasnt_made_isnt_gone_to(cx: AsyncApp) {
    for pictures in [true, false] {
        let mut desk = Desk::new(cx.clone());
        let count = desk.collections();
        let _full = desk.full(pictures);
        let fresh = Recipe { seed: 99.0, ..Samples::pictures()[0].recipe.clone() };
        let id = desk.go(|model, cx| model.keep(&fresh, None, None, cx).id);
        desk.page.selection.toggle(&id);
        desk.page(|page, model, cx| page.make_collection(vec![id], model, cx));
        desk.assert_problem();
        let page = &desk.page;
        assert!(page.renaming.is_none() && page.target.is_none() && !page.selection.is_empty());
        assert_eq!(desk.collections(), count);
    }
}

async fn a_copy_that_wasnt_made_isnt_scrolled_to(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    let full = desk.full(false);
    desk.page(|page, model, cx| page.duplicate(GLASS, model, cx));
    desk.assert_problem();
    assert_eq!(desk.page.target, None);
    drop(full);
    desk.page(|page, model, cx| page.duplicate(GLASS, model, cx));
    let made = desk.go(|model, _| model.collections().last().map(|made| Showing::Collection(made.id.clone())));
    assert!(made.is_some() && desk.page.target == made);
}

async fn a_picture_that_couldnt_be_deleted_stays_open(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    let order = desk.page.order().to_vec();
    desk.open(&order[1]);
    let full = desk.full(true);
    desk.page(|page, model, cx| page.delete_look(model, cx));
    desk.assert_problem();
    assert!(desk.look() == Some(&order[1]) && desk.page.is_look_open && desk.has(&order[1]));
    drop(full);
    desk.page(|page, model, cx| page.delete_look(model, cx));
    assert!(desk.look() == Some(&order[2]) && desk.page.is_look_open && !desk.has(&order[1]));
}

async fn pictures_that_couldnt_be_deleted_stay_chosen(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    let order = desk.page.order().to_vec();
    order[..3].iter().for_each(|id| desk.page.selection.toggle(id));
    let full = desk.full(true);
    desk.page(|page, model, cx| page.delete_selection(model, cx));
    desk.assert_problem();
    assert_eq!(desk.page.chosen(), order[..3]);
    drop(full);
    // A folder in its place: only this one can't be written.
    let file = desk.go(|model, _| model.folder.picture_file(&order[1]));
    fs::remove_file(&file).unwrap();
    fs::create_dir_all(&file).unwrap();
    desk.page(|page, model, cx| page.delete_selection(model, cx));
    assert_eq!(
        desk.go(|model, _| model.notice().map(|notice| notice.text.to_string())).as_deref(),
        Some("Deleted 2 pictures. 1 more couldn't be saved")
    );
    assert_eq!(desk.page.chosen(), order[1..2]);
}
