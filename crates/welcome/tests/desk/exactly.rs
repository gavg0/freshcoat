//! Undo leaves what would be there without Set, on every display and in what is kept. Each case runs twice on a Mac with the
//! real engine, with Set and Undo and without, and has to end the same.

use freshcoat_kit::{DisplayInfo, PixelSize, Showing};
use gpui::AsyncApp;

use crate::{
    mac::{Seen, Whole, studio},
    stand::{COATS, GLASS, METAL, collection},
};

crate::tests![
    undo_ends_as_if_nothing_had_been_set,
    a_display_that_was_away_gets_its_wallpaper_when_it_is_back,
    a_display_that_was_away_all_the_time_keeps_what_it_shows,
    a_display_that_was_there_for_a_moment_doesnt_keep_what_was_set,
    an_undo_before_the_desktop_followed_leaves_it_alone,
    a_set_that_couldnt_be_saved_changes_nothing,
    an_undo_that_couldnt_be_saved_can_be_pressed_again,
    undo_belongs_to_the_display_it_was_set_on,
    a_picture_without_a_column_floods_the_window_all_the_same,
    stopping_is_undone_as_exactly,
    a_picture_macos_refuses_to_take_back_is_said,
];

/// What is set before.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Start {
    Nothing,
    Together,
    /// By display, the main one first.
    Separate([Option<&'static str>; 2]),
    /// Each has its own but for the main one, which shows what all did.
    Shared,
    /// What all showed is deleted.
    Gone,
    /// So is what each of them did.
    EachGone,
    /// It is stopped, and its last picture stays.
    Stopped,
}

const STARTS: [Start; 10] = [
    Start::Nothing,
    Start::Together,
    Start::Separate([None, None]),
    Start::Separate([None, Some(GLASS)]),
    Start::Separate([Some(COATS), None]),
    Start::Separate([Some(COATS), Some(GLASS)]),
    Start::Shared,
    Start::Gone,
    Start::EachGone,
    Start::Stopped,
];

/// What happens between Set and Undo.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Nothing,
    Unplugged,
    Plugged,
    Scaled,
    Renamed,
    AnotherIsMain,
    /// What was set before is deleted.
    Deleted,
}

const CHANGES: [Change; 7] =
    [Change::Nothing, Change::Unplugged, Change::Plugged, Change::Scaled, Change::Renamed, Change::AnotherIsMain, Change::Deleted];

fn delete(whole: &Whole) {
    whole.stand.go(|model, cx| {
        [COATS, GLASS].into_iter().for_each(|id| model.delete_collection(id, cx));
        model.dismiss_notice(cx);
    });
    whole.settle();
}

impl Start {
    async fn whole(self, cx: AsyncApp) -> Whole {
        let whole = Whole::new(cx).await;
        whole.stand.go(|model, cx| {
            let set = |id: &str| -> Showing { collection(id) };
            match self {
                Self::Nothing => {}
                Self::Together | Self::Gone | Self::Stopped => model.set(set(COATS), None, cx),
                Self::EachGone => {
                    model.set(set(COATS), None, cx);
                    model.set(set(GLASS), Some("38"), cx);
                }
                Self::Separate(each) => {
                    model.set_separate(true, cx);
                    for (display, id) in ["mbp", "38"].into_iter().zip(each) {
                        if let Some(id) = id {
                            model.set(set(id), Some(display), cx);
                        }
                    }
                }
                Self::Shared => {
                    model.set(set(COATS), None, cx);
                    let mut state = model.state().clone();
                    state.separate = true;
                    state.displays.get_mut("38").expect("the wide one").running = state.shared.clone();
                    model.folder.save_state(&state).expect("saved");
                }
            }
        });
        whole.settle();
        match self {
            Self::Gone | Self::EachGone => delete(&whole),
            Self::Stopped => whole.stand.go(|model, cx| model.stop(cx)),
            _ => {}
        }
        whole.settle();
        whole.stand.go(|model, cx| model.dismiss_notice(cx));
        whole
    }

    fn is_separate(self) -> bool {
        matches!(self, Self::Separate(_) | Self::Shared | Self::EachGone)
    }
}

impl Change {
    fn happens(self, whole: &Whole) {
        let mut displays: Vec<DisplayInfo> = whole.mac.displays.borrow().clone();
        match self {
            Self::Nothing => return,
            Self::Unplugged => _ = displays.pop(),
            Self::Plugged => displays.push(studio()),
            Self::Scaled => displays[0].size = PixelSize::new(3024, 1964),
            Self::Renamed => displays[1].name = "Another name".to_owned(),
            Self::Deleted => return delete(whole),
            Self::AnotherIsMain => (displays[0].is_main, displays[1].is_main) = (false, true),
        }
        whole.connect(displays);
    }

    /// Heard of by nobody yet when Undo is pressed.
    fn happens_unheard(self, whole: &Whole) {
        if self == Self::Scaled {
            whole.mac.displays.borrow_mut()[0].size = PixelSize::new(3024, 1964);
        }
    }
}

fn set(whole: &Whole) {
    whole.stand.choose(METAL);
}

fn undo(whole: &Whole) {
    whole.stand.undo();
}

/// Without Set.
async fn alone(start: Start, change: Change, cx: &AsyncApp) -> Seen {
    let whole = start.whole(cx.clone()).await;
    change.happens(&whole);
    whole.seen()
}

async fn undo_ends_as_if_nothing_had_been_set(cx: AsyncApp) {
    for start in STARTS {
        for change in CHANGES {
            // Undo isn't there then: see `undo_belongs_to_the_display_it_was_set_on`.
            if change == Change::AnotherIsMain && start.is_separate() {
                continue;
            }
            let whole = start.whole(cx.clone()).await;
            let before = whole.seen();
            set(&whole);
            whole.settle();
            assert_ne!(whole.seen(), before, "{start:?}: Set does something");
            change.happens(&whole);
            assert_eq!(whole.stand.says(), (true, true), "{start:?}, {change:?}");
            undo(&whole);
            // Read before anybody else had time to save something.
            whole.stand.state();
            whole.settle();
            assert_eq!(whole.seen(), alone(start, change, &cx).await, "{start:?}, {change:?}");
            assert_eq!((whole.stand.says().1, whole.stand.notice()), (false, None), "{start:?}, {change:?}");
        }
        let whole = start.whole(cx.clone()).await;
        set(&whole);
        whole.settle();
        Change::Scaled.happens_unheard(&whole);
        undo(&whole);
        whole.settle();
        assert_eq!(whole.seen(), alone(start, Change::Scaled, &cx).await, "{start:?}, scaled unheard");
    }
}

async fn a_display_that_was_away_gets_its_wallpaper_when_it_is_back(cx: AsyncApp) {
    for start in STARTS {
        let whole = start.whole(cx.clone()).await;
        let (before, displays) = (whole.seen(), whole.mac.displays.borrow().clone());
        set(&whole);
        whole.settle();
        whole.connect(displays[..1].to_vec());
        undo(&whole);
        whole.settle();
        whole.connect(displays);
        assert_eq!((whole.seen(), whole.stand.notice()), (before, None), "{start:?}");
    }
}

async fn a_display_that_was_away_all_the_time_keeps_what_it_shows(cx: AsyncApp) {
    for start in STARTS {
        let whole = start.whole(cx.clone()).await;
        let (before, displays) = (whole.seen(), whole.mac.displays.borrow().clone());
        whole.connect(displays[..1].to_vec());
        set(&whole);
        whole.settle();
        undo(&whole);
        whole.settle();
        whole.connect(displays);
        assert_eq!((whole.seen(), whole.stand.notice()), (before, None), "{start:?}");
    }
}

async fn a_display_that_was_there_for_a_moment_doesnt_keep_what_was_set(cx: AsyncApp) {
    for start in [Start::Nothing, Start::Gone, Start::Stopped] {
        let whole = start.whole(cx.clone()).await;
        let displays = whole.mac.displays.borrow().clone();
        let shown = |whole: &Whole| whole.seen().0[1].1.clone();
        whole.connect(displays[..1].to_vec());
        set(&whole);
        whole.connect(displays.clone());
        let set = shown(&whole);
        whole.connect(displays[..1].to_vec());
        undo(&whole);
        whole.settle();
        whole.connect(displays);
        // Nobody saw what was on it before, so it is your own.
        assert!(set.ends_with(".heic") && shown(&whole) == "Dock.app", "{start:?}: {set}, {}", shown(&whole));
    }
}

async fn an_undo_before_the_desktop_followed_leaves_it_alone(cx: AsyncApp) {
    for start in STARTS {
        let whole = start.whole(cx.clone()).await;
        let before = whole.seen();
        set(&whole);
        undo(&whole);
        whole.settle();
        assert_eq!((whole.seen(), whole.stand.notice()), (before, None), "{start:?}");
    }
}

async fn a_set_that_couldnt_be_saved_changes_nothing(cx: AsyncApp) {
    for start in STARTS {
        let whole = start.whole(cx.clone()).await;
        let before = whole.seen();
        whole.full(|stand| stand.choose(METAL));
        whole.settle();
        assert_eq!((whole.seen(), whole.stand.says()), (before.clone(), (false, false)), "{start:?}");
        assert!(whole.stand.notice().is_some_and(|(text, is_problem)| is_problem && text.contains("couldn't be saved")));
        // Once it can be, nothing says any more that it couldn't.
        set(&whole);
        whole.settle();
        assert_eq!((whole.stand.says(), whole.stand.notice()), ((true, true), None), "{start:?}");
        undo(&whole);
        whole.settle();
        assert_eq!(whole.seen(), before, "{start:?}");
    }
}

async fn an_undo_that_couldnt_be_saved_can_be_pressed_again(cx: AsyncApp) {
    for start in STARTS {
        let whole = start.whole(cx.clone()).await;
        let before = whole.seen();
        set(&whole);
        whole.settle();
        let set = whole.seen();
        for _ in 0..2 {
            whole.full(|stand| stand.undo());
            whole.settle();
            assert_eq!((whole.seen(), whole.stand.says()), (set.clone(), (true, true)), "{start:?}");
            assert!(whole.stand.notice().is_some_and(|(text, is_problem)| is_problem && text.contains("couldn't be saved")));
        }
        undo(&whole);
        whole.settle();
        assert_eq!((whole.seen(), whole.stand.notice()), (before, None), "{start:?}");
    }
}

async fn undo_belongs_to_the_display_it_was_set_on(cx: AsyncApp) {
    for start in STARTS.into_iter().filter(|start| start.is_separate()) {
        let whole = start.whole(cx.clone()).await;
        let (before, displays) = (whole.seen(), whole.mac.displays.borrow().clone());
        set(&whole);
        whole.settle();
        let shown = whole.seen();
        Change::AnotherIsMain.happens(&whole);
        assert_eq!(whole.stand.says(), (false, false), "{start:?}");
        // Its button is still on its way out.
        let there = whole.seen();
        undo(&whole);
        whole.settle();
        assert_eq!(whole.seen(), there, "{start:?}");
        whole.connect(displays);
        assert_eq!((whole.stand.says(), whole.seen()), ((true, true), shown), "{start:?}");
        undo(&whole);
        whole.settle();
        assert_eq!(whole.seen(), before, "{start:?}");
    }
}

async fn a_picture_without_a_column_floods_the_window_all_the_same(cx: AsyncApp) {
    let whole = Start::Separate([Some(COATS), Some(GLASS)]).whole(cx).await;
    let displays = whole.mac.displays.borrow().clone();
    set(&whole);
    Change::AnotherIsMain.happens(&whole);
    whole.stand.loses_photos(METAL);
    whole.connect(displays);
    assert_eq!(whole.stand.says(), (true, true));
    // Its photo is gone, and so is its place on the wall. What was set stays set.
    undo(&whole);
    assert_eq!(whole.stand.says(), (false, false));
}

/// From Settings, with your own wallpaper back in between or without.
async fn stopping_is_undone_as_exactly(cx: AsyncApp) {
    for start in STARTS.into_iter().filter(|start| !matches!(start, Start::Nothing | Start::Stopped | Start::Separate([None, None]))) {
        for puts_own_back in [false, true] {
            let whole = start.whole(cx.clone()).await;
            let before = whole.seen();
            whole.stand.go(|model, cx| if puts_own_back { model.put_own_back(cx) } else { model.stop(cx) });
            whole.settle();
            assert_ne!(whole.seen(), before, "{start:?}");
            whole.stand.go(|model, cx| model.perform_notice(cx));
            whole.settle();
            assert_eq!(whole.seen(), before, "{start:?}, {puts_own_back}");
        }
    }
}

async fn a_picture_macos_refuses_to_take_back_is_said(cx: AsyncApp) {
    let whole = Start::Nothing.whole(cx).await;
    set(&whole);
    whole.settle();
    whole.problem(Some("Not now."));
    undo(&whole);
    whole.settle();
    let notice = whole.stand.notice();
    assert!(notice.as_ref().is_some_and(|(text, is_problem)| *is_problem && text.contains("Not now.")), "{notice:?}");
    assert!(whole.stand.read(|model| model.has_own_wallpaper()), "it can still be put back later");
    assert!(whole.seen().0.iter().all(|(_, file)| file.ends_with(".heic")) && !whole.stand.state().has_something_set());
}
