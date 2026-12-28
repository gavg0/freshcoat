use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use freshcoat_kit::FocusRule;
use gpui::AsyncApp;

use crate::{
    desk::{Desk, GLASS, POSTERS},
    tests,
};

tests!(
    kept_pictures_can_be_taken_out_and_brought_back,
    what_the_library_has_is_not_kept_twice,
    what_a_collection_had_stays_in_it,
    trying_on_brings_the_rest_of_the_wall,
    what_couldnt_be_taken_out_stays_in_the_tray,
    what_couldnt_be_kept_isnt_in_the_tray,
);

/// Until it is dropped, nothing can be written there.
pub struct Full(PathBuf);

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
    pub fn full(&self, pictures: bool) -> Full {
        Full::new(self.model(|model, _| if pictures { model.folder.pictures() } else { model.folder.collections() }))
    }

    pub fn assert_problem(&self) {
        let notice = self.model(|model, _| model.notice().cloned()).expect("something is said");
        assert!(notice.is_problem && notice.text.contains("couldn't be saved"), "{}", notice.text);
    }
}

async fn kept_pictures_can_be_taken_out_and_brought_back(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    let tile = desk.keep(7);
    let kept = desk.kept().remove(0);
    assert_eq!(kept.recipe, tile.recipe);
    desk.take_out(&kept.id);
    assert!(desk.kept().is_empty() && desk.picture(&tile).is_none() && !desk.has_picture(&kept.id));
    desk.model(|model, cx| model.perform_notice(cx));
    assert!(desk.kept().len() == 1 && desk.picture(&tile).is_some_and(|there| there.id == kept.id));
}

async fn what_the_library_has_is_not_kept_twice(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    let there = desk.has_already(&desk.tile(3));
    let count = desk.model(|model, _| model.pictures().len());
    desk.keep_into(POSTERS);
    desk.keep(3);
    assert_eq!(desk.model(|model, _| model.pictures().len()), count);
    assert_eq!(desk.kept_ids(), std::slice::from_ref(&there));
    assert_eq!(desk.members(POSTERS).last(), Some(&there));
    // It was there before, so taking it out of the tray doesn't delete it.
    desk.take_out(&there);
    assert!(desk.kept().is_empty() && desk.has_picture(&there));
    // Keeping it put it into the collection, so that is taken back.
    assert!(!desk.members(POSTERS).contains(&there));
}

async fn what_a_collection_had_stays_in_it(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    let there = desk.has_already(&desk.tile(3));
    desk.model(|model, cx| model.add(std::slice::from_ref(&there), POSTERS, None, cx));
    let mut focused = desk.collection(GLASS);
    focused.focus = vec![FocusRule { focus: "sleep".into(), name: "Sleep".into(), picture: there.clone() }];
    desk.model(|model, cx| model.save_collection(&focused, cx));
    desk.keep_into(POSTERS);
    desk.keep(3);
    desk.keep_into(GLASS);
    desk.press_notice();
    assert!(desk.members(POSTERS).contains(&there) && desk.members(GLASS).last() == Some(&there));
    desk.take_out(&there);
    assert!(desk.members(POSTERS).contains(&there) && !desk.members(GLASS).contains(&there));
    assert_eq!(desk.collection(GLASS).focus, focused.focus);
}

async fn trying_on_brings_the_rest_of_the_wall(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    let tile = desk.tile(4);
    let tried = || desk.model(|model, cx| desk.wall.read(cx).to_try(&tile, model));
    let this = tried();
    assert_eq!((&this.recipe, this.name.as_str(), &this.picture, this.others.len()), (&tile.recipe, tile.name.as_ref(), &None, 11));
    assert_eq!((&this.others[3].1, &this.others[4].1), (&desk.tile(3).recipe, &desk.tile(5).recipe));
    desk.keep(4);
    let kept = desk.kept().remove(0);
    let this = tried();
    assert_eq!((this.name, this.picture), (kept.name, Some(kept.id)));
}

async fn what_couldnt_be_taken_out_stays_in_the_tray(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    let (there, tile) = (desk.has_already(&desk.tile(3)), desk.tile(3));
    desk.keep_into(POSTERS);
    desk.keep(3);
    desk.keep(4);
    let ids = desk.kept_ids();
    let full = [true, false].map(|pictures| desk.full(pictures));
    for id in &ids {
        desk.take_out(id);
        desk.assert_problem();
    }
    assert_eq!(desk.kept_ids(), ids);
    assert!(desk.picture(&tile).is_some() && desk.members(POSTERS).ends_with(&ids));
    drop(full);
    ids.iter().for_each(|id| desk.take_out(id));
    assert!(desk.kept().is_empty() && !desk.members(POSTERS).contains(&there));
}

async fn what_couldnt_be_kept_isnt_in_the_tray(cx: AsyncApp) {
    let desk = Desk::new(cx);
    desk.arrive(None);
    let there = desk.has_already(&desk.tile(3));
    desk.keep_into(POSTERS);
    let full = [true, false].map(|pictures| desk.full(pictures));
    for tile in [3, 4] {
        let tile = desk.keep(tile);
        desk.assert_problem();
        assert!(desk.picture(&tile).is_none(), "its check would say that it is in Posters");
    }
    assert!(desk.kept().is_empty());
    drop(full);
    desk.keep(3);
    assert!(desk.kept_ids() == [there.clone()] && desk.members(POSTERS).contains(&there));
}
