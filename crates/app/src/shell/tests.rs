//! The hidden window goes after a while, and the one that comes instead of it. gpui's own windows, keys and clock.

use freshcoat_kit::{Rect, Showing};
use freshcoat_model::{Origin, Section, fixtures::Fixture};
use gpui::{Action, TestAppContext};

use super::*;

mod steps;

use crate::actions::{Back, GoLibrary, GoPictures, GoScreens, Introduce};

/// Longer than a page takes to fade in.
const FADED: Duration = Duration::from_millis(400);

struct Desk<'a> {
    cx: &'a mut TestAppContext,
}

impl<'a> Desk<'a> {
    fn new(routes: &[Route], cx: &'a mut TestAppContext) -> Self {
        let mut own = Self::start(false, cx);
        own.cx.update(open);
        own.settle();
        for route in routes {
            own.navigator().update(own.cx, |navigator, cx| navigator.open(route.clone(), cx));
            own.settle();
        }
        own
    }

    /// Without a window yet.
    fn start(is_first: bool, cx: &'a mut TestAppContext) -> Self {
        // Pictures are drawn on threads of their own, which gpui's clock for tests doesn't know.
        cx.executor().allow_parking();
        cx.update(|cx| {
            freshcoat_ui::init(cx);
            freshcoat_model::init(cx);
            let model = Fixture { has_mac_wallpapers: false, ..Fixture::default() }.model(cx);
            if !is_first {
                model.update(cx, |model, cx| model.end_introduction(cx));
            }
            let (asks, heard) = Asks::new();
            install(model, None, asks, heard, (None, None, None), cx);
        });
        Self { cx }
    }

    fn is_introducing(&mut self) -> bool {
        self.there().read_with(self.cx, |root, _| root.is_introducing()).unwrap()
    }

    fn knows_freshcoat(&mut self) -> bool {
        self.cx.update(|cx| cx.global::<Shell>().model.read(cx).knows_freshcoat())
    }

    fn press(&mut self, key: &str) {
        let window = self.there();
        self.cx.simulate_keystrokes(window.into(), key);
        self.settle();
    }

    fn navigator(&mut self) -> Entity<Navigator> {
        self.cx.update(|cx| cx.global::<Shell>().navigator.clone())
    }

    fn window(&mut self) -> Option<WindowHandle<Root>> {
        self.cx.update(|cx| cx.global::<Shell>().window)
    }

    fn there(&mut self) -> WindowHandle<Root> {
        self.window().expect("a window")
    }

    fn settle(&mut self) {
        self.cx.run_until_parked();
        self.frame_after(FADED);
    }

    fn frame_after(&mut self, long: Duration) {
        std::thread::sleep(long);
        if let Some(window) = self.window() {
            window.update(self.cx, |_, window, _| window.refresh()).ok();
        }
        self.cx.run_until_parked();
    }

    /// The introduction moves on from frame to frame, and here nobody asks for one.
    fn watch_to_the_end(&mut self) {
        for _ in 0..100 {
            if self.knows_freshcoat() {
                return;
            }
            self.frame_after(Duration::from_millis(80));
        }
    }

    fn act(&mut self, action: impl Action) {
        self.there().update(self.cx, |_, window, cx| window.dispatch_action(Box::new(action), cx)).unwrap();
    }

    fn go_back(&mut self) {
        self.act(Back);
        self.settle();
    }

    /// Opens the page out of its tile, as a click on the wall does.
    fn grow(&mut self, id: &str) {
        self.navigator().update(self.cx, |navigator, cx| {
            let recipe = cx.global::<Shell>().model.read(cx).pictures().values().next().expect("a picture").recipe.clone();
            let origin = Origin { place: Rect::new(40.0, 500.0, 400.0, 250.0), radius: 14.0, recipe };
            navigator.open_out_of(Route::Collection(id.into()), Some(origin), cx);
        });
        self.settle();
        self.settle();
    }

    /// Whether the page that is left on the way back goes into its tile.
    fn lands(&mut self) -> bool {
        self.act(Back);
        self.there().read_with(self.cx, |root, _| root.is_landing()).unwrap()
    }

    fn close_for(&mut self, long: Duration) {
        self.there().update(self.cx, |_, window, cx| close(window, cx)).unwrap();
        self.cx.executor().advance_clock(long);
        self.cx.run_until_parked();
    }

    fn reopen(&mut self) {
        self.cx.update(open);
        self.settle();
    }

    /// The shown page has the keys, and only it is on screen.
    fn assert_shows(&mut self, wanted: &Route) {
        assert_eq!(self.navigator().read_with(self.cx, |navigator, _| navigator.current().clone()), *wanted);
        let window = self.there();
        window.update(self.cx, |root, window, cx| root.assert_shows_the_top(window, cx)).unwrap();
    }
}

fn long_day() -> Route {
    Route::Collection("starter-long-day".into())
}

#[gpui::test]
fn only_the_app_itself_is_heard(cx: &mut TestAppContext) {
    let app = Desk::start(false, cx);
    assert!(app.cx.update(|cx| cx.global::<Shell>().model.read(cx).has_sounds() && !sound::play(sound::Sound::Die, cx)));
}

#[gpui::test]
fn a_window_made_anew_shows_the_same_page_and_goes_back_from_it(cx: &mut TestAppContext) {
    let mut app = Desk::new(&[Route::LIBRARY, long_day(), Route::Settings], cx);
    app.assert_shows(&Route::Settings);
    let first = app.there();
    app.close_for(KEPT / 2);
    assert_eq!(app.window(), Some(first), "it may be wanted again soon");
    app.cx.executor().advance_clock(KEPT);
    app.cx.run_until_parked();
    assert_eq!(app.window(), None);
    assert!(app.cx.windows().is_empty());

    app.reopen();
    assert_ne!(app.window(), Some(first));
    app.assert_shows(&Route::Settings);
    for before in [long_day(), Route::LIBRARY, Route::Home] {
        app.go_back();
        app.assert_shows(&before);
    }
}

#[gpui::test]
fn quitting_leaves_the_pictures_running(cx: &mut TestAppContext) {
    let mut app = Desk::new(&[Route::LIBRARY], cx);
    let first = app.there();
    let is_open = |app: &mut Desk| app.cx.update(|cx| cx.global::<Shell>().is_open);
    app.press("cmd-q");
    assert!(!is_open(&mut app) && app.window() == Some(first), "as if the window was closed");
    app.reopen();
    assert!(is_open(&mut app));
    app.assert_shows(&Route::LIBRARY);
    app.press("alt-cmd-q");
    assert!(is_open(&mut app), "it doesn't only leave");
}

#[gpui::test]
fn quit_before_the_window_is_there_it_goes_at_once(cx: &mut TestAppContext) {
    let mut app = Desk::start(false, cx);
    app.cx.update(|cx| {
        open(cx);
        assert!(cx.global::<Shell>().opening.is_some());
        answer(Ask::Leave, cx);
    });
    app.settle();
    let shell = app.cx.update(|cx| (cx.global::<Shell>().is_open, cx.global::<Shell>().letting_go.is_some()));
    assert_eq!((app.window().is_some(), shell), (true, (false, true)));
    app.reopen();
    app.assert_shows(&Route::Home);
}

#[gpui::test]
fn a_collection_grows_out_of_its_tile_and_goes_back_into_it(cx: &mut TestAppContext) {
    let mut app = Desk::new(&[], cx);
    let model = app.cx.update(|cx| cx.global::<Shell>().model.clone());
    app.grow("starter-long-day");
    app.assert_shows(&long_day());
    assert!(app.lands());
    app.settle();
    app.settle();
    app.assert_shows(&Route::Home);

    // What is on hangs somewhere else.
    let other = model.read_with(app.cx, |model, _| {
        let is_other = |one: &&freshcoat_kit::WallpaperCollection| !model.is_showing(&Showing::Collection(one.id.clone()));
        model.collections().iter().filter(|one| one.id != "starter-long-day").find(is_other).expect("one that isn't on").id.clone()
    });
    app.grow(&other);
    model.update(app.cx, |model, cx| model.set(Showing::Collection(other.clone()), None, cx));
    app.settle();
    assert!(!app.lands());
    app.settle();
    app.assert_shows(&Route::Home);

    // One that was deleted meanwhile has no tile either, and its page still hears the keys.
    app.grow(&other);
    model.update(app.cx, |model, cx| model.delete_collection(&other, cx));
    app.settle();
    assert!(!app.lands());
    app.settle();
    app.assert_shows(&Route::Home);

    // Opened by its name, there is no tile.
    app.navigator().update(app.cx, |navigator, cx| navigator.open(long_day(), cx));
    app.settle();
    assert!(!app.lands());
}

#[gpui::test]
fn the_menu_goes_to_every_part_of_the_library(cx: &mut TestAppContext) {
    let mut app = Desk::new(&[], cx);
    let ways: [(Box<dyn Action>, Route); 3] = [
        (Box::new(GoPictures), Route::Library(Section::Pictures)),
        (Box::new(GoScreens), Route::Library(Section::Screens)),
        (Box::new(GoLibrary), Route::LIBRARY),
    ];
    for (action, route) in ways {
        app.there().update(app.cx, |_, window, cx| window.dispatch_action(action, cx)).unwrap();
        app.settle();
        app.assert_shows(&route);
    }
    app.go_back();
    app.assert_shows(&Route::Home);
}

#[gpui::test]
fn a_page_with_something_in_hand_keeps_the_window(cx: &mut TestAppContext) {
    let mut app = Desk::new(&[], cx);
    for in_hand in [Route::Shuffle, Route::Photo, Route::Studio] {
        app.navigator().update(app.cx, |navigator, cx| {
            navigator.open(Route::Home, cx);
            navigator.open(in_hand, cx);
            navigator.open(Route::Settings, cx);
        });
        app.settle();
        let first = app.there();
        app.close_for(KEPT * 2);
        assert_eq!(app.window(), Some(first));
        app.reopen();
        assert_eq!(app.window(), Some(first));
        app.assert_shows(&Route::Settings);
    }
}

#[gpui::test]
fn a_sheet_that_asks_keeps_the_window(cx: &mut TestAppContext) {
    let mut app = Desk::new(&[Route::LIBRARY], cx);
    let first = app.there();
    first.update(app.cx, |root, _, cx| root.bring_in(vec![PathBuf::from("/nowhere/a.freshcoat")], cx)).unwrap();
    app.settle();
    app.close_for(KEPT * 2);
    assert_eq!(app.window(), Some(first));
    app.reopen();
    let has_keys = |root: &mut Root, window: &mut Window, cx: &mut gpui::Context<Root>| {
        root.asking(cx).is_some_and(|sheet| gpui::Focusable::focus_handle(sheet, cx).is_focused(window))
    };
    assert!(first.update(app.cx, has_keys).unwrap(), "it still asks, and has the keys");
}

#[gpui::test]
fn closing_the_window_in_the_last_chapter_ends_the_introduction(cx: &mut TestAppContext) {
    let mut app = Desk::start(true, cx);
    app.reopen();
    assert!(app.is_introducing());
    app.press("right");
    app.close_for(Duration::from_secs(3));
    app.reopen();
    assert!(app.is_introducing() && !app.knows_freshcoat(), "there is more to see");
    for _ in 0..4 {
        app.press("right");
    }
    app.watch_to_the_end();
    assert!(app.is_introducing() && app.knows_freshcoat(), "seen, and still there");
    app.close_for(Duration::from_secs(3));
    app.reopen();
    assert!(!app.is_introducing());
    app.assert_shows(&Route::Home);
}

#[gpui::test]
fn who_presses_on_at_the_end_stays_on_home(cx: &mut TestAppContext) {
    let mut app = Desk::start(true, cx);
    app.reopen();
    for _ in 0..5 {
        app.press("right");
    }
    app.watch_to_the_end();
    let window = app.there();
    // The first one leaves, the others come while it turns away.
    for _ in 0..3 {
        app.cx.simulate_keystrokes(window.into(), "enter");
        app.frame_after(Duration::from_millis(40));
    }
    assert!(!app.is_introducing());
    app.cx.executor().advance_clock(Duration::from_secs(3));
    app.settle();
    // Home has the keys only now.
    app.assert_shows(&Route::Home);
    app.press("enter");
    app.assert_shows(&Route::Shuffle);
}

/// Something comes over the introduction while that turns away over Home, and goes again.
fn come_and_go(cx: &mut TestAppContext, come: fn(&mut Desk), go: fn(&mut Desk)) {
    let mut app = Desk::start(true, cx);
    app.reopen();
    app.press("escape");
    assert!(!app.is_introducing() && app.there().read_with(app.cx, |root, _| root.introduction()).unwrap().is_some());
    come(&mut app);
    app.settle();
    app.cx.executor().advance_clock(Duration::from_secs(3));
    app.settle();
    go(&mut app);
    app.cx.executor().advance_clock(FADED);
    app.settle();
    app.assert_shows(&Route::Home);
    app.press("enter");
    app.assert_shows(&Route::Shuffle);
}

#[gpui::test]
fn home_has_the_keys_after_a_page_that_came_while_the_introduction_left(cx: &mut TestAppContext) {
    come_and_go(cx, |app| app.cx.update(|cx| answer(Ask::Go(Route::Settings), cx)), |app| app.go_back());
}

#[gpui::test]
fn home_has_the_keys_after_a_sheet_that_came_while_the_introduction_left(cx: &mut TestAppContext) {
    let files = |app: &mut Desk| app.cx.update(|cx| answer(Ask::Files(vec!["/nowhere/a.freshcoat".into()]), cx));
    come_and_go(cx, files, |app| app.press("escape"));
}

#[gpui::test]
fn asked_for_while_it_turns_away_the_introduction_begins_after_that(cx: &mut TestAppContext) {
    let mut app = Desk::start(true, cx);
    app.reopen();
    let window = app.there();
    let which = |app: &mut Desk| window.read_with(app.cx, |root, _| root.introduction()).unwrap();
    let first = which(&mut app);
    app.press("escape");
    window.update(app.cx, |_, window, cx| window.dispatch_action(Box::new(Introduce), cx)).unwrap();
    app.settle();
    assert!(!app.is_introducing() && which(&mut app) == first, "it isn't cut off");
    app.cx.executor().advance_clock(Duration::from_secs(3));
    app.settle();
    assert!(app.is_introducing() && which(&mut app) != first);
}

#[gpui::test]
fn a_page_asked_for_on_the_first_start_is_not_mixed_with_the_introduction(cx: &mut TestAppContext) {
    let mut app = Desk::start(true, cx);
    // No window yet, as after a login: the introduction comes first, and it ends on Home.
    app.cx.update(|cx| answer(Ask::Go(Route::Settings), cx));
    app.settle();
    assert!(app.is_introducing());
    assert_eq!(app.navigator().read_with(app.cx, |navigator, _| navigator.pages().len()), 1);
    // With the introduction on screen it is the page that comes.
    app.cx.update(|cx| answer(Ask::Go(Route::Settings), cx));
    app.settle();
    app.cx.executor().advance_clock(Duration::from_secs(3));
    app.settle();
    assert!(!app.is_introducing() && app.knows_freshcoat());
    app.assert_shows(&Route::Settings);
    app.go_back();
    app.assert_shows(&Route::Home);
}

#[gpui::test]
fn pages_hear_that_the_window_closed(cx: &mut TestAppContext) {
    let mut app = Desk::new(&[], cx);
    let model = app.cx.update(|cx| cx.global::<Shell>().model.clone());
    let heard = Rc::new(std::cell::Cell::new(false));
    let watch = app.cx.update(|cx| {
        let heard = heard.clone();
        cx.observe(&model, move |model, cx| heard.set(heard.get() || !model.read(cx).has_open_page()))
    });
    app.close_for(Duration::ZERO);
    assert!(heard.get(), "what plays there stops by that");
    drop(watch);
}
