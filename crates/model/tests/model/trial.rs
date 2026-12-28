//! A new version starts for the first time, and the one before may come back: until it is up it writes nothing new.

use std::fs;

use freshcoat_kit::Starters;
use gpui::AsyncApp;

use crate::{desk::*, tests};

tests![nothing_new_is_written_before_it_is_up, a_new_collection_comes_once, a_library_that_is_whole_stays_as_it_is];

/// Every file of the library and what is in it.
fn library(desk: &Desk) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let folders = [desk.folder.pictures(), desk.folder.collections()];
    let mut files: Vec<_> = folders
        .iter()
        .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| (entry.path(), fs::read(entry.path()).unwrap_or_default()))
        .collect();
    files.sort();
    files
}

fn next_version(old: &Desk) -> Desk {
    let new = Desk::fresh(vec![laptop()], old.folder.clone(), old.cx.clone());
    new.go(|model, cx| {
        model.begin_trial();
        model.start(cx);
    });
    new
}

async fn nothing_new_is_written_before_it_is_up(cx: AsyncApp) {
    let old = Desk::new(vec![laptop()], false, cx);
    let (picture, collection) = (&Starters::pictures()[0].id, &Starters::collections()[0].id);
    fs::remove_file(old.folder.picture_file(picture)).unwrap();
    fs::remove_file(old.folder.collection_file(collection)).unwrap();
    let before = library(&old);

    let new = next_version(&old);
    assert!(new.read(|model| model.is_loaded() && model.collection(collection).is_none()));
    assert!(library(&new) == before, "nothing was written");

    new.go(|model, cx| model.end_trial(cx));
    assert!(new.read(|model| model.collection(collection).is_some() && model.picture(picture).is_some()));
    assert_eq!(library(&new).len(), before.len() + 2);
}

/// As After Closing comes into a library of 0.4.0.
async fn a_new_collection_comes_once(cx: AsyncApp) {
    let old = Desk::new(vec![laptop()], false, cx);
    let closing = Starters::collections().iter().find(|collection| collection.name == "After Closing").unwrap();
    for picture in &closing.pictures {
        fs::remove_file(old.folder.picture_file(picture)).unwrap();
    }
    fs::remove_file(old.folder.collection_file(&closing.id)).unwrap();
    let before = library(&old);

    let new = next_version(&old);
    assert!(library(&new) == before && new.read(|model| model.collection(&closing.id).is_none()));
    new.go(|model, cx| model.end_trial(cx));
    let after = library(&new);
    assert_eq!(after.len(), before.len() + 10);
    assert!(before.iter().all(|file| after.contains(file)), "what was there changed");
    let there = new.read(|model| model.collection(&closing.id).cloned()).unwrap();
    assert_eq!((&there.pictures, there.interval.minutes), (&closing.pictures, 90));
    assert!(there.pictures.iter().all(|id| new.read(|model| model.picture(id).is_some())));

    new.go(|model, cx| model.delete_collection(&closing.id, cx));
    let next = next_version(&new);
    next.go(|model, cx| model.end_trial(cx));
    assert!(next.read(|model| model.collection(&closing.id).is_none()), "it came again");
}

async fn a_library_that_is_whole_stays_as_it_is(cx: AsyncApp) {
    let old = Desk::new(vec![laptop()], false, cx);
    let new = next_version(&old);
    new.go(|model, cx| model.end_trial(cx));
    let after = library(&new);
    new.go(|model, cx| model.end_trial(cx));
    assert!(library(&new) == after);
}
