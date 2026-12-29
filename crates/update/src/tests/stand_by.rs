use std::{cell::RefCell, fs::Permissions, os::unix::fs::PermissionsExt, time::Duration};

use super::*;
use crate::{
    own::About,
    proof::{Failure, Ready},
    stage::Stage,
    stand_by::{Came, End, Ended, Mac, Started, came, is_alive, watch},
    swap::{Handover, exchange},
};

/// What the new version does once it is opened.
#[derive(Clone, Copy, PartialEq)]
enum Does {
    ComeUp,
    Close,
    /// It is quit at once, by somebody who is quick.
    ComeUpAndClose,
    Nothing,
    /// It says that it is up while it is being ended.
    ComeUpTooLate,
    /// macOS can't open it.
    NotOpen,
    /// Only the first time.
    NotOpenAtFirst,
    /// And its place can't be taken again either.
    CloseAndStay,
}

struct Desk {
    folder: Folder,
    does: Does,
    /// The version that was opened, and what was ended.
    log: RefCell<Vec<String>>,
}

struct Pretend(Option<Ended>);

impl Started for Pretend {
    fn ended(&mut self) -> Option<Ended> {
        self.0
    }
}

impl Mac for Desk {
    fn try_out(&self, app: &Path) -> Box<dyn Started> {
        let is_first = self.log.borrow().is_empty();
        self.open(app);
        let comes_up = matches!(self.does, Does::ComeUp | Does::ComeUpAndClose) || (self.does == Does::NotOpenAtFirst && !is_first);
        if comes_up {
            assert_eq!(self.came(NEW), Some(Came::Newer { from: OLD }));
            self.is_alive();
        }
        Box::new(Pretend(match self.does {
            Does::Close | Does::ComeUpAndClose | Does::CloseAndStay => Some(Ended::Closed),
            Does::NotOpen | Does::NotOpenAtFirst => Some(Ended::NotOpened),
            _ => None,
        }))
    }

    fn open(&self, app: &Path) {
        self.log.borrow_mut().push(format!("open {}", About::of(app).unwrap().version));
    }

    fn end(&self, app: &Path) {
        self.log.borrow_mut().push(format!("end {}", About::of(app).unwrap().version));
        match self.does {
            Does::ComeUpTooLate => self.is_alive(),
            // Nothing can be moved out of it any more.
            Does::CloseAndStay => lock(app.parent().unwrap(), true),
            _ => {}
        }
    }
}

impl Desk {
    /// The two have just changed places.
    fn new(does: Does) -> Self {
        let desk = Self::before(does);
        let handover = desk.note().unwrap();
        exchange(&handover.app, &handover.beside).unwrap();
        desk
    }

    fn before(does: Does) -> Self {
        let folder = Folder::new();
        let app = App::default().version(OLD).make(&folder.at("Applications"));
        let stage = Stage::at(&folder.at("temporary"));
        let beside = App::default().make(&stage.unpacked());
        stage.stay();
        Handover::new(OLD.into(), NEW.into(), app, beside).write(&Handover::file(&folder.0)).unwrap();
        Self { folder, does, log: RefCell::default() }
    }

    fn note(&self) -> Option<Handover> {
        Handover::read(&Handover::file(&self.folder.0))
    }

    fn watch(&self) -> End {
        watch(&Handover::file(&self.folder.0), self, Duration::from_millis(150))
    }

    fn app(&self) -> PathBuf {
        self.folder.at("Applications/Freshcoat.app")
    }

    /// As the version in Applications, which has just been started.
    fn came(&self, own: Version) -> Option<Came> {
        came(&self.folder.0, &own.into(), &self.app())
    }

    fn is_alive(&self) {
        is_alive(&self.folder.0, &NEW.into(), &self.app());
    }

    fn installed(&self) -> Version {
        About::of(&self.app()).unwrap().version
    }

    fn is_tidy(&self) -> bool {
        self.note().is_none() && !self.folder.at("temporary").exists()
    }

    fn log(&self) -> String {
        self.log.borrow().join(", ")
    }
}

/// A folder nothing gets out of or into.
fn lock(folder: &Path, is_locked: bool) {
    fs::set_permissions(folder, Permissions::from_mode(if is_locked { 0o555 } else { 0o755 })).unwrap();
}

#[test]
fn a_new_version_that_comes_up_stays() {
    for does in [Does::ComeUp, Does::ComeUpAndClose] {
        let desk = Desk::new(does);
        assert_eq!(desk.watch(), End::Up);
        assert_eq!((desk.installed(), desk.log().as_str()), (NEW, "open 0.5.1"));
        assert!(desk.is_tidy(), "the old one is thrown away");
        assert_eq!(desk.came(NEW), None, "it says so once");
    }
}

#[test]
fn one_that_does_not_makes_room_for_the_old_one() {
    for (does, why) in [(Does::Close, "It closed again right away"), (Does::Nothing, "It didn’t open")] {
        let desk = Desk::new(does);
        assert_eq!(desk.watch(), End::Back);
        assert_eq!((desk.installed(), desk.log().as_str()), (OLD, "open 0.5.1, end 0.5.1, open 0.5.0"));
        assert_eq!(desk.came(OLD), Some(Came::Back { to: NEW.into(), why: why.into() }));
        assert!(desk.is_tidy(), "the new one is thrown away once the old one has read why");
        assert_eq!(desk.came(OLD), None);
    }
}

#[test]
fn one_that_comes_up_late_is_opened_again() {
    let desk = Desk::new(Does::ComeUpTooLate);
    assert_eq!(desk.watch(), End::Up);
    assert_eq!((desk.installed(), desk.log().as_str()), (NEW, "open 0.5.1, end 0.5.1, open 0.5.1"));
    assert!(desk.is_tidy());
}

#[test]
fn one_that_macos_does_not_open_gets_more_than_one_chance() {
    let desk = Desk::new(Does::NotOpenAtFirst);
    assert_eq!(desk.watch(), End::Up);
    assert_eq!((desk.installed(), desk.log().as_str()), (NEW, "open 0.5.1, open 0.5.1"));
    let desk = Desk::new(Does::NotOpen);
    assert_eq!(desk.watch(), End::Back);
    assert_eq!((desk.installed(), desk.log().as_str()), (OLD, "open 0.5.1, open 0.5.1, open 0.5.1, end 0.5.1, open 0.5.0"));
}

/// Then the old one is opened where it lies, and it must not throw itself away there.
#[test]
fn an_old_one_that_can_not_go_back_goes_on_working() {
    let desk = Desk::new(Does::CloseAndStay);
    let beside = desk.note().unwrap().beside;
    assert_eq!(desk.watch(), End::Back);
    lock(&desk.folder.at("Applications"), false);
    assert_eq!((desk.installed(), desk.log().as_str()), (NEW, "open 0.5.1, end 0.5.1, open 0.5.0"));
    assert!(matches!(came(&desk.folder.0, &OLD.into(), &beside), Some(Came::Back { .. })));
    assert_eq!(About::of(&beside).unwrap().version, OLD);
    assert!(desk.note().is_none());
}

/// The power went, or Freshcoat was ended by force, before they changed places.
#[test]
fn half_an_update_is_no_update() {
    let desk = Desk::before(Does::ComeUp);
    assert_eq!(desk.watch(), End::Nothing);
    assert_eq!((desk.installed(), desk.log().as_str()), (OLD, ""));
    assert_eq!(desk.came(OLD), None);
    assert!(desk.is_tidy());
}

/// The power went after they changed places, and nobody stands by any more.
#[test]
fn a_new_version_tidies_up_alone() {
    let desk = Desk::new(Does::ComeUp);
    assert_eq!(desk.came(NEW), Some(Came::Newer { from: OLD }));
    assert!(desk.note().is_some(), "not before it is up");
    desk.is_alive();
    assert!(desk.is_tidy());
    assert_eq!(desk.installed(), NEW);
}

#[test]
fn a_note_never_throws_away_anything_else() {
    let desk = Desk::before(Does::ComeUp);
    let note = desk.note().unwrap();
    for name in ["Pictures/new/Freshcoat.app", "Pictures/freshcoat-update/new/Freshcoat.app"] {
        let precious = desk.folder.at(name);
        fs::create_dir_all(&precious).unwrap();
        let around = desk.folder.at("temporary/../").join(name);
        for beside in [&precious, &around] {
            let odd = Handover { beside: beside.clone(), ..note.clone() };
            odd.write(&Handover::file(&desk.folder.0)).unwrap();
            assert_eq!(desk.came(OLD), None);
            assert!(precious.exists() && desk.note().is_none(), "{}", beside.display());
        }
    }

    fs::write(Handover::file(&desk.folder.0), "{ half a").unwrap();
    assert_eq!(desk.came(OLD), None);
    assert!(!Handover::file(&desk.folder.0).exists());
}

#[test]
fn places_change_whole_or_not_at_all() {
    let folder = Folder::new();
    let (one, other) = (folder.at("one"), folder.at("other"));
    for name in [&one, &other] {
        fs::create_dir(name).unwrap();
        fs::write(name.join("name"), name.file_name().unwrap().as_encoded_bytes()).unwrap();
    }
    exchange(&one, &other).unwrap();
    assert_eq!(fs::read_to_string(one.join("name")).unwrap(), "other");
    assert_eq!(fs::read_to_string(other.join("name")).unwrap(), "one");
    assert!(exchange(&one, &folder.at("nothing")).is_err());
    assert_eq!(fs::read_to_string(one.join("name")).unwrap(), "other");
}

/// A test program doesn't know how to stand by, so nothing may move.
#[test]
fn without_somebody_standing_by_nothing_moves() {
    let folder = Folder::new();
    let copy = folder.copy("");
    let stage = Stage::at(&folder.at("temporary"));
    let app = App::default().make(&stage.unpacked());
    let installed = copy.app.clone();
    let done = Ready { copy: copy.clone(), stage, app, to: NEW.into() }.change_places(&folder.0);
    assert!(matches!(done, Err(Failure::Refused(_))));
    assert_eq!(About::of(&installed).unwrap().version, OLD);
    assert!(!folder.at("temporary").exists() && !Handover::file(&folder.0).exists());

    // Somebody put another version there while this one ran.
    fs::remove_dir_all(&installed).unwrap();
    App::default().version(Version(0, 6, 0)).make(&folder.at("Applications"));
    let stage = Stage::at(&folder.at("temporary"));
    let app = App::default().make(&stage.unpacked());
    assert!(matches!(Ready { copy, stage, app, to: NEW.into() }.change_places(&folder.0), Err(Failure::Refused(_))));
    assert_eq!(About::of(&installed).unwrap().version, Version(0, 6, 0));
}
