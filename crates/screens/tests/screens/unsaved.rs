//! Try on when the disk is full: here a folder nothing can be written to.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use freshcoat_screens::{TryOnSession, try_on::End};
use gpui::AsyncApp;

use crate::{
    desk::{Desk, POSTERS, fresh},
    tests,
};

tests!(a_picture_that_couldnt_be_set_leaves_the_old_one, a_picture_that_couldnt_be_added_isnt_said_to_be);

/// Until it is dropped, nothing can be written there.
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

fn assert_problem(desk: &Desk, what: &str) {
    let notice = desk.read(|model| model.notice().cloned()).unwrap_or_else(|| panic!("{what}: nothing was said"));
    assert!(notice.is_problem && notice.text.contains("couldn't be saved"), "{what}: {}", notice.text);
}

async fn a_picture_that_couldnt_be_set_leaves_the_old_one(cx: AsyncApp) {
    for is_picture in [true, false] {
        let desk = Desk::new(cx.clone());
        let before = desk.shows();
        let session = desk.session(fresh(), &[]);
        session.go(TryOnSession::begin);
        let full = Full::new(desk.read(|model| if is_picture { model.folder.pictures() } else { model.folder.root.clone() }));
        session.go(TryOnSession::leave_it_on);
        assert_problem(&desk, if is_picture { "the picture" } else { "what is set" });
        assert_eq!((session.end(), desk.shows()), (Some(End::PutBack), before));
        drop(full);
        // With the whole disk full the try-on itself can't be taken off either.
        assert!(!is_picture || desk.tried().is_none());
    }
}

async fn a_picture_that_couldnt_be_added_isnt_said_to_be(cx: AsyncApp) {
    for is_picture in [true, false] {
        for into in [Some(POSTERS), None] {
            let desk = Desk::new(cx.clone());
            let count = desk.read(|model| model.collections().len());
            let session = desk.session(fresh(), &[]);
            session.go(TryOnSession::begin);
            session.go(TryOnSession::choose);
            let full = Full::new(desk.read(|model| if is_picture { model.folder.pictures() } else { model.folder.collections() }));
            session.go(|session, cx| session.add(into, cx));
            assert_problem(&desk, "add");
            assert!(session.read(|session| session.added().is_none() && session.is_choosing()));
            let (has_failed, line) = session.go(|session, cx| session.line(session.model().read(cx)));
            assert!(has_failed && line.contains("couldn't be saved"), "{line}");
            assert_eq!(desk.read(|model| model.collections().len()), count);
            drop(full);
            session.go(|session, cx| session.add(into, cx));
            assert!(session.read(|session| session.added().is_some() && !session.is_choosing()));
        }
    }
}
