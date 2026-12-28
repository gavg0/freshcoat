//! What is said and done when the disk is full: here a folder nothing can be written to.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use freshcoat_kit::{Bundle, Mode, Picture, Samples, Showing, SunLight, WallpaperCollection, new_id};
use freshcoat_model::RingItem;
use gpui::AsyncApp;

use crate::{desk::*, tests};

tests![
    a_delete_that_failed_isnt_said_to_have_worked,
    a_change_to_a_collection_that_failed_isnt_said_to_have_worked,
    an_unsaved_picture_goes_nowhere,
    an_unsaved_collection_isnt_set,
    a_picture_that_couldnt_be_set_isnt_on_the_desktop,
    photos_that_couldnt_be_kept_arent_kept,
    some_of_several_say_how_many,
    an_undo_that_failed_says_so,
    half_an_import_can_be_undone,
    a_collection_that_stays_keeps_its_imported_pictures,
    pictures_that_stay_are_said_to,
    photos_stay_with_the_collection_that_keeps_them,
    photos_that_stay_are_said_to,
    photos_their_collection_couldnt_take_go_again,
    some_photos_their_collection_could_take_say_how_many,
];

/// Until it is dropped.
pub struct Full(PathBuf);

impl Full {
    pub fn new(folder: PathBuf) -> Self {
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        Self(folder)
    }
}

impl Drop for Full {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755)).ok();
    }
}

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop()], false, cx)
}

fn assert_problem(desk: &Desk, what: &str) {
    let notice = desk.read(|model| model.notice().cloned()).unwrap_or_else(|| panic!("{what}: nothing was said"));
    assert!(notice.is_problem && notice.action.is_none() && notice.text.contains("couldn't be saved"), "{what}: {}", notice.text);
    desk.go(|model, cx| model.dismiss_notice(cx));
}

async fn a_delete_that_failed_isnt_said_to_have_worked(cx: AsyncApp) {
    let desk = desk(cx);
    let _full = [desk.folder.pictures(), desk.folder.collections()].map(Full::new);
    desk.delete(BLUE);
    assert_problem(&desk, "a picture");
    desk.go(|model, cx| model.delete_from_library(&[BLUE.into(), EMBER.into()], cx));
    assert_problem(&desk, "two pictures");
    assert!(desk.read(|model| model.picture(BLUE).is_some() && model.picture(EMBER).is_some()));
    desk.go(|model, cx| model.delete_collection(GLASS, cx));
    assert_problem(&desk, "a collection");
    desk.collection(GLASS);
}

async fn a_change_to_a_collection_that_failed_isnt_said_to_have_worked(cx: AsyncApp) {
    let desk = desk(cx);
    let mut covered = desk.collection(HALO);
    covered.sun.swaps = SunLight::ALL.map(|light| (light, DROPS.to_owned())).into();
    desk.save(&covered);
    let before = [GLASS, HALO].map(|id| desk.collection(id));
    let new = desk.read(|model| model.loose_pictures()[0].id.clone());
    let _full = Full::new(desk.folder.collections());
    desk.go(|model, cx| model.take_out(EMBER, GLASS, cx));
    assert_problem(&desk, "take out");
    desk.go(|model, cx| model.put_back(SunLight::Dawn, HALO, cx));
    assert_problem(&desk, "put back");
    desk.go(|model, cx| model.use_in_six_lights(&new, HALO, cx));
    assert_problem(&desk, "six lights");
    desk.go(|model, cx| model.add_from_library(std::slice::from_ref(&new), GLASS, cx));
    assert_problem(&desk, "add");
    let file = desk.photo("beach.png");
    desk.go(|model, cx| model.bring_photos(vec![file], GLASS, cx, |model, ids, cx| model.place_picture(&ids[0], GLASS, 0, cx)));
    desk.until(|model| model.notice().is_some()).await;
    assert_problem(&desk, "photos");
    assert_eq!([GLASS, HALO].map(|id| desk.collection(id)), before);
}

async fn an_unsaved_picture_goes_nowhere(cx: AsyncApp) {
    let desk = desk(cx);
    let before = desk.collection(GLASS);
    let _full = Full::new(desk.folder.pictures());
    let recipe = Samples::pictures()[0].recipe.clone().with_seed(77.0);
    let kept = desk.go(|model, cx| model.keep(&recipe, None, Some(GLASS), cx));
    assert_problem(&desk, "keep");
    let mac = desk.go(|model, cx| model.kept(&RingItem::Mac("Big Sur".into()), cx));
    assert_problem(&desk, "kept");
    let state = desk.read(|model| model.state().clone());
    for id in [kept.id, mac] {
        assert!(!desk.go(|model, cx| model.add(std::slice::from_ref(&id), GLASS, None, cx)));
        assert!(!desk.go(|model, cx| model.set_it(Showing::Picture(id.clone()), None, cx)));
        assert!(desk.go(|model, cx| model.new_collection("New", vec![id], Mode::Interval, cx)).pictures.is_empty());
    }
    assert_eq!(desk.read(|model| model.state().clone()), state);
    assert_eq!(desk.collection(GLASS), before);
}

async fn an_unsaved_collection_isnt_set(cx: AsyncApp) {
    let desk = desk(cx);
    desk.set(Showing::Picture(BLUE.into()), None);
    let (before, count) = (desk.read(|model| model.state().clone()), desk.read(|model| model.collections().len()));
    let _full = Full::new(desk.folder.collections());
    desk.go(|model, cx| model.set_mode(Mode::Sun, None, cx));
    assert_problem(&desk, "mode");
    assert_eq!(desk.read(|model| model.state().clone()), before);
    let glass = desk.collection(GLASS);
    desk.go(|model, cx| model.duplicate(&glass, cx));
    assert_problem(&desk, "duplicate");
    assert_eq!(desk.read(|model| model.collections().len()), count);
}

async fn a_picture_that_couldnt_be_set_isnt_on_the_desktop(cx: AsyncApp) {
    let desk = desk(cx);
    let _full = Full::new(desk.folder.root.clone());
    desk.go(|model, cx| _ = model.put_on(Showing::Picture(BLUE.into()), None, cx));
    assert_problem(&desk, "set");
    assert!(!desk.read(|model| model.state().has_something_set()));
}

async fn photos_that_couldnt_be_kept_arent_kept(cx: AsyncApp) {
    let desk = desk(cx);
    let files = ["beach.png", "forest.png"].map(|name| desk.photo(name)).to_vec();
    let before = desk.collection(GLASS);
    {
        let _full = Full::new(desk.folder.pictures());
        for into in [None, Some(GLASS)] {
            desk.go(|model, cx| model.take_in(files.clone(), into, cx)).await;
            assert_problem(&desk, "photos");
        }
    }
    let full = Full::new(desk.folder.collections());
    desk.go(|model, cx| model.take_in(files.clone(), Some(GLASS), cx)).await;
    assert_problem(&desk, "into a collection");
    drop(full);
    assert_eq!(desk.collection(GLASS), before);
    // The photos themselves don't fit any more: not the same as not being photos.
    let _full = Full::new(desk.folder.photos());
    let file = desk.photo("a new one.png");
    assert!(desk.go(|model, cx| model.bring_in(vec![file], cx)).await.is_empty());
    assert!(desk.notice().unwrap().starts_with("a new one.png couldn't be copied"), "{:?}", desk.notice());
}

async fn some_of_several_say_how_many(cx: AsyncApp) {
    let desk = desk(cx);
    // A folder in its place: this one can't be written.
    fs::remove_file(desk.folder.picture_file(EMBER)).unwrap();
    fs::create_dir_all(desk.folder.picture_file(EMBER)).unwrap();
    desk.go(|model, cx| model.delete_from_library(&[BLUE.into(), EMBER.into(), HALO.into()], cx));
    assert_eq!(desk.notice().as_deref(), Some("Deleted 2 pictures. 1 more couldn't be saved"));
    assert!(desk.read(|model| model.picture(BLUE).is_none() && model.picture(EMBER).is_some()));
    desk.undo();
    assert!(desk.read(|model| model.picture(BLUE).is_some() && model.picture(HALO).is_some()));
}

async fn an_undo_that_failed_says_so(cx: AsyncApp) {
    let (here, there) = (desk(cx.clone()), desk(cx));
    let recipe = Samples::pictures()[0].recipe.clone().with_seed(77.0);
    let mine = here.go(|model, cx| model.keep(&recipe, Some("Mine"), None, cx));
    let file = here.folder.root.join("Mine.freshcoat");
    here.go(|model, cx| model.export_to(file.clone(), vec![mine.id.clone()], Vec::new(), cx)).await;
    there.go(|model, cx| model.import(file, cx)).await;
    assert_eq!(there.notice().as_deref(), Some("Added Mine"));
    let full = Full::new(there.folder.pictures());
    there.undo();
    assert_problem(&there, "import");
    drop(full);
    let files = ["beach.png", "forest.png"].map(|name| there.photo(name)).to_vec();
    there.go(|model, cx| model.take_in(files, None, cx)).await;
    let _full = Full::new(there.folder.pictures());
    there.undo();
    assert_problem(&there, "photos");
}

/// A file with three pictures nobody has, in collections of these names.
fn bundle(desk: &Desk, names: &[&str]) -> PathBuf {
    let mut bundle = Bundle::default();
    for starter in Samples::pictures().iter().take(3) {
        bundle.pictures.push(Picture { id: new_id(), recipe: starter.recipe.clone().with_seed(77.0), ..starter.clone() });
    }
    let ids: Vec<_> = bundle.pictures.iter().map(|picture| picture.id.clone()).collect();
    bundle.collections.extend(names.iter().map(|name| WallpaperCollection::new(*name, ids.clone())));
    let file = desk.folder.root.join("Tides.freshcoat");
    bundle.write(&file).unwrap();
    file
}

fn count(desk: &Desk) -> (usize, usize) {
    desk.read(|model| (model.collections().len(), model.pictures().len()))
}

/// A folder in its place: only this one can't be written.
fn block(file: PathBuf) {
    fs::remove_file(&file).unwrap();
    fs::create_dir_all(&file).unwrap();
}

/// It got stuck on the way: that is said, and there is no Undo for half of it.
fn assert_half(desk: &Desk, what: &str) {
    assert!(desk.notice().is_some_and(|text| text.starts_with("Only a part of it is undone. ")), "{what}: {:?}", desk.notice());
    assert_problem(desk, what);
}

async fn half_an_import_can_be_undone(cx: AsyncApp) {
    let desk = desk(cx);
    let file = bundle(&desk, &["Tides"]);
    let import = || desk.go(|model, cx| model.import(file.clone(), cx));
    let before = count(&desk);
    let _full = Full::new(desk.folder.collections());
    // The second time under new ids: theirs are taken by the deleted ones.
    for _ in 0..2 {
        assert!(import().await.is_none());
        let notice = desk.read(|model| model.notice().cloned()).unwrap();
        assert!(notice.text.starts_with("Added 3 pictures. The rest couldn't be imported: "), "{}", notice.text);
        assert!(notice.is_problem && notice.action.is_some());
        assert_eq!(count(&desk), (before.0, before.1 + 3));
        desk.undo();
        assert_eq!((count(&desk), desk.notice().as_deref()), (before, Some("Took it out again")));
    }
    import().await;
    import().await;
    let notice = desk.read(|model| model.notice().cloned()).unwrap();
    assert!(notice.action.is_none() && notice.text.starts_with("That couldn't be imported"), "{}", notice.text);
}

async fn a_collection_that_stays_keeps_its_imported_pictures(cx: AsyncApp) {
    let desk = desk(cx);
    let before = count(&desk);
    let file = bundle(&desk, &["Tides", "Embers"]);
    let came = desk.go(|model, cx| model.import(file, cx)).await.unwrap();
    let there = (before.0 + 2, before.1 + 3);
    let undo = || desk.go(|model, cx| model.take_out_again(&came.new_pictures, &came.new_collections, &[], cx));
    {
        let _full = Full::new(desk.folder.collections());
        desk.undo();
        assert!(!desk.notice().unwrap().starts_with("Only a part"));
        assert_problem(&desk, "neither");
        assert_eq!(count(&desk), there);
    }
    block(desk.folder.collection_file(&came.new_collections[1]));
    undo();
    assert_half(&desk, "one of two");
    assert_eq!(count(&desk), (there.0 - 1, there.1));
    assert_eq!(desk.collection(&came.new_collections[1]).pictures, came.new_pictures);
    fs::remove_dir(desk.folder.collection_file(&came.new_collections[1])).unwrap();
    undo();
    assert_eq!((count(&desk), desk.notice().as_deref()), (before, Some("Took it out again")));
}

async fn pictures_that_stay_are_said_to(cx: AsyncApp) {
    let desk = desk(cx);
    let before = count(&desk);
    let file = bundle(&desk, &["Tides"]);
    let came = desk.go(|model, cx| model.import(file, cx)).await.unwrap();
    block(desk.folder.picture_file(&came.new_pictures[0]));
    desk.undo();
    assert_half(&desk, "one of three");
    assert_eq!(count(&desk), (before.0, before.1 + 1));
}

/// Drops photos at the start of Glass Works.
async fn drop_on_glass(desk: &Desk, files: &[PathBuf]) {
    desk.go(|model, cx| {
        model.dismiss_notice(cx);
        model.bring_photos(files.to_vec(), GLASS, cx, |model, ids, cx| {
            ids.iter().enumerate().all(|(index, id)| model.place_picture(id, GLASS, index, cx))
        });
    });
    desk.until(|model| model.notice().is_some()).await;
}

async fn photos_stay_with_the_collection_that_keeps_them(cx: AsyncApp) {
    for is_drop in [true, false] {
        let desk = desk(cx.clone());
        let (files, before) = (["beach.png", "forest.png"].map(|name| desk.photo(name)), (desk.collection(GLASS), count(&desk)));
        if is_drop {
            drop_on_glass(&desk, &files).await;
        } else {
            desk.go(|model, cx| model.take_in(files.to_vec(), Some(GLASS), cx)).await;
        }
        let there = (desk.collection(GLASS), count(&desk));
        assert_eq!(there.1.1, before.1.1 + 2);
        let _full = Full::new(desk.folder.collections());
        desk.undo();
        assert_problem(&desk, "undo");
        assert_eq!((desk.collection(GLASS), count(&desk)), there);
        let usable = desk.read(|model| model.usable(&there.0).pictures.len());
        assert_eq!(usable, there.0.pictures.len(), "all of them can still be shown");
    }
}

async fn photos_that_stay_are_said_to(cx: AsyncApp) {
    for is_drop in [true, false] {
        let desk = desk(cx.clone());
        let (files, before) = (["beach.png", "forest.png"].map(|name| desk.photo(name)), desk.collection(GLASS).pictures);
        if is_drop {
            drop_on_glass(&desk, &files).await;
        } else {
            desk.go(|model, cx| model.take_in(files.to_vec(), Some(GLASS), cx)).await;
        }
        let _full = Full::new(desk.folder.pictures());
        desk.undo();
        assert_half(&desk, "undo");
        assert_eq!(desk.collection(GLASS).pictures, before);
    }
}

async fn photos_their_collection_couldnt_take_go_again(cx: AsyncApp) {
    let desk = desk(cx);
    let (files, before) = (["beach.png", "forest.png"].map(|name| desk.photo(name)), (desk.collection(GLASS), count(&desk)));
    let _full = Full::new(desk.folder.collections());
    drop_on_glass(&desk, &files).await;
    assert_problem(&desk, "dropped");
    assert_eq!((desk.collection(GLASS), count(&desk)), before);
    desk.go(|model, cx| model.take_in(files.to_vec(), Some(GLASS), cx)).await;
    assert_problem(&desk, "taken in");
    assert_eq!((desk.collection(GLASS), count(&desk)), before);
}

async fn some_photos_their_collection_could_take_say_how_many(cx: AsyncApp) {
    let desk = desk(cx);
    let (files, before) = (["beach.png", "forest.png"].map(|name| desk.photo(name)), (desk.collection(GLASS).pictures, count(&desk)));
    desk.go(|model, cx| {
        let folder = model.folder.clone();
        model.bring_photos(files.to_vec(), GLASS, cx, move |model, ids, cx| {
            let first = model.place_picture(&ids[0], GLASS, 0, cx);
            let _full = Full::new(folder.collections());
            first && model.place_picture(&ids[1], GLASS, 1, cx)
        });
    });
    desk.until(|model| model.notice().is_some()).await;
    let notice = desk.read(|model| model.notice().cloned()).unwrap();
    assert_eq!((notice.text.as_ref(), notice.is_problem), ("Added beach. 1 more couldn't be saved", true));
    assert_eq!((desk.collection(GLASS).pictures.len(), count(&desk).1), (before.0.len() + 1, before.1.1 + 1));
    desk.undo();
    assert_eq!((desk.collection(GLASS).pictures, count(&desk)), before);
}
