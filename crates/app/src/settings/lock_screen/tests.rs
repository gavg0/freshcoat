//! The panel over a model whose driver only says what it is told, in gpui's own windows and clock.

use std::{cell::Cell, cell::RefCell, fs, time::Duration};

use freshcoat_kit::{IncomingNote, PhotoBase, PhotoBaseSource, Picture, Showing, WallpaperFolder};
use freshcoat_model::{LockScreenNow, LockScreenPicture, RecordingDriver, fixtures::Fixture};
use gpui::{TestAppContext, VisualTestContext};

use super::*;

const HALO: &str = "starter-slow-halo";
const POUR: &str = "starter-golden-pour";
const ON: LockScreenState = LockScreenState::On { playing: false };

struct Desk<'a> {
    panel: Entity<LockScreenPanel>,
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    driver: Rc<RecordingDriver>,
    asked: Rc<Cell<usize>>,
    opened: Rc<RefCell<Vec<Goes>>>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Desk<'a> {
    /// Settings is open, the switch is on, and the same picture is on all three displays.
    fn new(cx: &'a mut TestAppContext) -> Self {
        // Pictures are drawn on threads of their own, which gpui's clock for tests doesn't know.
        cx.executor().allow_parking();
        let fixture = Fixture { has_mac_wallpapers: false, showing: Some(Showing::Picture(HALO.into())), ..Fixture::default() };
        let driver = fixture.driver.clone();
        let (model, navigator) = cx.update(|cx| {
            freshcoat_ui::init(cx);
            freshcoat_model::init(cx);
            let model = fixture.model(cx);
            model.update(cx, |model, cx| {
                model.set_moves_on_lock_screen(true, cx);
                model.page_opened(cx);
            });
            let navigator = cx.new(Navigator::new);
            navigator.update(cx, |navigator, cx| navigator.open(Route::Settings, cx));
            (model, navigator)
        });
        let (asked, opened) = (Rc::<Cell<usize>>::default(), Rc::<RefCell<Vec<Goes>>>::default());
        let outside: (AskRest, Open) = (
            Rc::new({
                let asked = asked.clone();
                move || {
                    asked.set(asked.get() + 1);
                    None
                }
            }),
            Rc::new({
                let opened = opened.clone();
                move |to, _| opened.borrow_mut().push(to)
            }),
        );
        let (own, to) = (model.clone(), navigator.clone());
        let (panel, cx) = cx.add_window_view(move |window, cx| LockScreenPanel::new(own, to, outside, window, cx));
        cx.run_until_parked();
        Self { panel, model, navigator, driver, asked, opened, cx }
    }

    fn recipe(&mut self, picture: &str) -> Recipe {
        self.model.read_with(self.cx, |model, _| model.picture(picture).unwrap().recipe.clone())
    }

    /// `picture` is on every display, and this is how far each display's film is.
    fn says(&mut self, state: LockScreenState, picture: &str, films: [LoopState; 3]) {
        self.says_of(state, picture, films, None);
    }

    fn says_of(&mut self, state: LockScreenState, picture: &str, films: [LoopState; 3], declined: Option<&str>) {
        let recipe = self.recipe(picture);
        let up = |(display, movement): (&str, LoopState)| LockScreenPicture {
            display: display.into(),
            still: "/library/desktop/up.heic".into(),
            recipe: Some(recipe.clone()),
            movement,
            is_declined: declined == Some(display),
            other_app: None,
        };
        let pictures = ["mbp", "38", "studio"].into_iter().zip(films).map(up).collect();
        self.driver.say_lock_screen(LockScreenNow { state, pictures, ..Default::default() });
        self.cx.run_until_parked();
    }

    fn acts(&mut self, act: Act) {
        self.panel.update(self.cx, |panel, cx| panel.act(act, cx));
        self.cx.run_until_parked();
    }

    fn picks(&mut self, display: &str) {
        self.panel.update(self.cx, |panel, cx| {
            panel.picked = Some(display.into());
            panel.look(cx);
        });
    }

    fn line(&mut self) -> String {
        self.panel.read_with(self.cx, |panel, _| panel.said.line.clone())
    }

    fn screens(&mut self) -> Vec<Screen> {
        self.panel.read_with(self.cx, |panel, _| panel.screens.clone())
    }

    fn passes(&mut self, seconds: u64) {
        self.cx.executor().advance_clock(Duration::from_secs(seconds));
        self.cx.run_until_parked();
    }
}

fn ready() -> LoopState {
    LoopState::Ready("/a.mov".into())
}

#[gpui::test]
fn a_failed_film_is_only_filmed_again(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let failed = || LoopState::Failed("There is less than 3 GB of free space on this Mac.".into());
    desk.says(ON, HALO, [failed(), ready(), ready()]);
    desk.acts(Act::FilmAgain);
    assert_eq!((desk.driver.lock_screen_films.get(), desk.driver.lock_screen_tries.get()), (1, 0));
}

#[gpui::test]
fn trying_again_says_when_it_helped(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let films = || [ready(), ready(), ready()];
    desk.says(LockScreenState::NotStarted, HALO, films());
    let stuck = |desk: &mut Desk| desk.panel.read_with(desk.cx, |panel, _| panel.said.is_stuck);
    assert!(stuck(&mut desk));
    desk.acts(Act::TryAgain);
    desk.says(LockScreenState::Starting, HALO, films());
    assert!(!desk.line().starts_with("It works now"), "{}", desk.line());
    desk.says(ON, HALO, films());
    assert_eq!((desk.line(), stuck(&mut desk)), ("It works now. Slow Halo moves when you lock your Mac.".into(), false));
    desk.passes(13);
    assert_eq!(desk.line(), "Slow Halo moves when you lock your Mac.");
    // By itself nobody helped.
    desk.says(LockScreenState::NotStarted, HALO, films());
    desk.says(ON, HALO, films());
    assert_eq!(desk.line(), "Slow Halo moves when you lock your Mac.");
}

#[gpui::test]
fn a_second_press_does_nothing(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.says(LockScreenState::NotStarted, HALO, [ready(), ready(), ready()]);
    desk.acts(Act::TryAgain);
    desk.says(LockScreenState::Starting, HALO, [ready(), ready(), ready()]);
    desk.acts(Act::TryAgain);
    assert_eq!(desk.driver.lock_screen_tries.get(), 1);
}

#[gpui::test]
fn freshcoat_comes_back_to_the_display_that_is_shown(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    // Freshcoat's own drawing is on the desktop there, and still the lock screen isn't Freshcoat's.
    desk.says_of(ON, HALO, [ready(), LoopState::Waiting, ready()], Some("38"));
    assert_eq!((desk.screens().len(), desk.line()), (3, "Slow Halo moves when you lock your Mac.".into()));
    desk.picks("38");
    assert!(desk.line().starts_with("Another wallpaper was set on this display"), "{}", desk.line());
    desk.acts(Act::UseAgain);
    assert_eq!(*desk.driver.lock_screen_uses.borrow(), [Some("38".to_owned())]);

    desk.says(LockScreenState::Refused(LockScreenRefusal::Picked(None)), HALO, [ready(), ready(), ready()]);
    desk.acts(Act::UseAgain);
    assert_eq!((desk.driver.lock_screen_uses.borrow().last().cloned(), desk.driver.lock_screen_tries.get()), (Some(None), 0));
}

#[gpui::test]
fn what_isnt_drawn_yet_is_no_other_wallpaper(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let picture = LockScreenPicture {
        display: "mbp".into(),
        still: "/System/Library/Desktop Pictures/Other.heic".into(),
        recipe: None,
        movement: LoopState::Still,
        is_declined: false,
        other_app: None,
    };
    desk.driver.say_lock_screen(LockScreenNow { state: ON, pictures: vec![picture], ..Default::default() });
    desk.cx.run_until_parked();
    assert_eq!(desk.line(), "Slow Halo moves soon: Freshcoat makes its video first, which takes a few minutes.");
}

#[gpui::test]
fn films_of_several_sizes_fill_one_bar_once(cx: &mut TestAppContext) {
    use LoopState::{Making, Waiting};
    let mut desk = Desk::new(cx);
    let steps = [
        [Making(0.1), Waiting, Waiting],
        [Making(0.99), Waiting, Waiting],
        [ready(), Waiting, Waiting],
        [ready(), Making(0.0), Waiting],
        [ready(), Making(0.99), Waiting],
        [ready(), ready(), Making(0.0)],
        [ready(), ready(), Making(0.99)],
    ];
    let mut last = 0.0;
    for step in steps {
        desk.says(ON, HALO, step.clone());
        assert_eq!(desk.screens().len(), 1);
        let film = desk.panel.read_with(desk.cx, |panel, _| panel.said.film).expect("a bar");
        assert!(film >= last, "{step:?}: {film} after {last}");
        last = film;
    }
    assert!(last > 0.99);
}

#[gpui::test]
fn a_display_with_nothing_set_doesnt_hide_the_others(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.driver.say_lock_screen(LockScreenNow { state: ON, pictures: Vec::new(), ..Default::default() });
    let first = desk.model.update(desk.cx, |model, cx| {
        model.stop(cx);
        let first = model.on_now().showing.unwrap();
        model.set(first.clone(), Some("38"), cx);
        first
    });
    desk.cx.run_until_parked();
    // The same picture: here it would come first, there it is set.
    let screens = desk.screens();
    assert!(screens.len() == 3 && screens[0].recipe == screens[1].recipe, "{first:?}");
    assert!(desk.line().starts_with("Nothing is set on this display yet."), "{}", desk.line());
    desk.picks("38");
    assert!(desk.line().contains("moves soon"), "{}", desk.line());

    desk.model.update(desk.cx, |model, cx| model.stop(cx));
    desk.cx.run_until_parked();
    assert_eq!(desk.screens().len(), 1);
    assert!(desk.line().starts_with("Nothing is set yet."));
}

#[gpui::test]
fn the_name_belongs_to_the_picture_that_is_up(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let name = desk.model.read_with(desk.cx, |model, _| model.picture(POUR).unwrap().name.clone());
    desk.says(ON, POUR, [ready(), ready(), ready()]);
    assert_eq!(desk.line(), format!("{name} moves when you lock your Mac."));
    assert_eq!(desk.screens()[0].recipe, Some(desk.recipe(POUR)));

    // Something from before that isn't in the library any more.
    let recipe = desk.recipe(POUR).with_seed(77.0);
    let mut now = desk.driver.lock_screen.borrow().clone();
    now.pictures.iter_mut().for_each(|picture| picture.recipe = Some(recipe.clone()));
    desk.driver.say_lock_screen(now);
    desk.cx.run_until_parked();
    assert_eq!(desk.line(), "This picture moves when you lock your Mac.");
}

#[gpui::test]
fn a_recipe_from_a_file_is_known_again(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    // Between two of the 256 steps a file has for a colour.
    let mut fine = desk.recipe(HALO);
    fine.colors[0].r = 0.3017;
    let read: Recipe = serde_json::from_str(&serde_json::to_string(&fine).unwrap()).unwrap();
    assert!(fine != read && looks_same((&fine, &read)));
    assert!(!looks_same((&desk.recipe(HALO), &desk.recipe(POUR))));
}

#[gpui::test]
fn the_other_copy_is_shown_in_finder(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let app = PathBuf::from("/Users/you/Downloads/Freshcoat.app");
    desk.says(LockScreenState::Refused(LockScreenRefusal::OtherCopy(app.clone())), HALO, [ready(), ready(), ready()]);
    desk.acts(Act::ShowCopy);
    assert_eq!(*desk.opened.borrow(), [Goes::Copy(app)]);
}

#[gpui::test]
fn under_another_page_and_in_a_closed_window_nothing_is_asked(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.passes(6);
    let before = desk.asked.replace(0);
    assert!(before > 0);

    desk.navigator.update(desk.cx, |navigator, cx| navigator.open(Route::LIBRARY, cx));
    desk.passes(20);
    desk.says(LockScreenState::NotStarted, HALO, [ready(), ready(), ready()]);
    assert_eq!(desk.asked.get(), 0);
    assert!(desk.panel.read_with(desk.cx, |panel, _| panel.said.acts.is_empty() && panel.told.as_ref().is_some_and(|told| !told.1)));

    // Back on top it knows at once.
    desk.navigator.update(desk.cx, |navigator, cx| navigator.back(cx));
    desk.cx.run_until_parked();
    assert_eq!(desk.asked.replace(0), 1);
    assert!(desk.line().starts_with("macOS didn't start"));

    desk.model.update(desk.cx, |model, cx| model.page_closed(cx));
    desk.passes(20);
    assert_eq!(desk.asked.get(), 0);
}

/// A library where Freshcoat ended before it had made a video's loop.
fn with_a_video() -> (WallpaperFolder, Recipe) {
    let folder = WallpaperFolder::new(std::env::temp_dir().join(format!("freshcoat-panel-{}", freshcoat_kit::new_id())));
    let hash = "0123456789abcdef".repeat(4);
    for place in [folder.photos(), folder.incoming()] {
        fs::create_dir_all(place).unwrap();
    }
    fs::write(folder.photos().join(format!("{hash}.heic")), "a photo").unwrap();
    fs::write(folder.incoming().join(format!("{hash}.mov")), "a video").unwrap();
    folder.note_incoming(&hash, &IncomingNote { name: "Beach".into(), tries: 0 }).unwrap();
    (folder, Recipe::plain(PhotoBase::new(PhotoBaseSource::File(format!("{hash}.heic")))))
}

#[gpui::test]
fn a_video_that_is_being_prepared_moves_soon(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (folder, recipe) = with_a_video();
    let root = folder.root.clone();
    let id = "beach".to_owned();
    let picture = Picture { id: id.clone(), name: "Beach".into(), recipe: recipe.clone(), ..freshcoat_kit::Samples::pictures()[0].clone() };
    folder.save_picture(&picture).unwrap();
    let fixture = Fixture { has_mac_wallpapers: false, folder: Some(folder), showing: Some(Showing::Picture(id)), ..Fixture::default() };
    cx.update(|cx| {
        freshcoat_model::init(cx);
        let model = fixture.model(cx);
        let model = model.read(cx);
        // Nothing got a turn since the start, so the video still waits.
        assert!(model.is_preparing(&recipe));
        assert_eq!(why(model, &recipe), Why::Preparing);
        assert_eq!(why(model, &Recipe { grain: 0.5, ..recipe.clone() }), Why::Covered);
        assert_eq!(screens(model)[0].up.as_ref().unwrap().why, Why::Preparing);
    });
    fs::remove_dir_all(root).ok();
}
