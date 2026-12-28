//! The Library on a made-up library. Its desktop only writes down what it was asked.
//!
//! Commands besides the usual ones:
//! `scene <name>` starts over: usual, new (nothing is on), empty, one (picture of your own), many (300), sixty (in a collection),
//! missing (a photo that isn't on this Mac), alone (Freshcoat left the desktop), deleted (what was on), sun, picture, long (names), problem, first (what came with Freshcoat, one is on)
//! `displays 1|2|3|unplugged|none`, `each 0|1`, `dark 0|1`, `accent <raw value|none>`
//! `pick <name|index>` or nothing, `on <name>`, `section top|collections|pictures|screens`
//! `moves off|waits|<0 to 1>|ready|failed|taken [<app>]|trouble` how the picture gets to move on the lock screen
//! `takes <display>|all` macOS took another wallpaper there, `stay` with the one that is up
//! `bring video|several|lost [on|picked|in]` files that come in, the lost one is deleted afterwards
//! `files over|out|drop [x y]` a photo from Finder, `sample` puts one where Add photos finds it, `tell`

#[path = "lab/brings.rs"]
mod brings;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use freshcoat_kit::{
    DesktopState, DesktopStatus, DesktopStatusDisplay, Dice, DisplayInfo, DisplayMemory, Mode, PhotoBase, PictureID, Recipe, Running,
    Showing, ShuffleOptions, Shuffler,
};
use freshcoat_library::LibraryPage;
use freshcoat_model::{
    LockScreenNow, LockScreenPicture, LockScreenRefusal, LockScreenState, LoopState, Navigator, PhotoInHand, RecordingDriver, Route,
    Section, WallpaperModel, fixtures, fixtures::Fixture,
};
use freshcoat_render::MacAccent;
use freshcoat_ui::lab;
use gpui::{
    App, AppContext, Context, Entity, ExternalPaths, FileDropEvent, IntoElement, ParentElement, PlatformInput, Render, Styled, Window, div,
    point, px,
};

struct Lab {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    page: Entity<LibraryPage>,
    is_dark: Rc<Cell<bool>>,
    accent: Rc<Cell<Option<MacAccent>>>,
    driver: Rc<RecordingDriver>,
    displays: Rc<RefCell<Vec<DisplayInfo>>>,
}

fn some_displays(how: &str) -> Vec<DisplayInfo> {
    let mut all = fixtures::displays();
    match how {
        "none" => all.clear(),
        "3" => {}
        "unplugged" => all.truncate(2),
        "2" => _ = all.remove(1),
        _ => all.truncate(1),
    }
    all
}

fn fresh(count: usize, seed: u64) -> Vec<Recipe> {
    Shuffler::recipes(count, &ShuffleOptions::default(), &mut Dice::new(seed))
}

fn unset(model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
    let state = DesktopState { place: model.state().place.clone(), ..DesktopState::default() };
    model.folder.save_state(&state).ok();
    model.refresh(cx);
}

fn keep(count: usize, seed: u64, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) -> Vec<PictureID> {
    fresh(count, seed).iter().map(|recipe| model.keep(recipe, None, None, cx).id).collect()
}

/// A few of your own beside what Freshcoat brought. The collection with a random order is on.
fn usual(model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) -> Vec<PictureID> {
    let ids = keep(22, 7, model, cx);
    model.new_collection("Evenings", ids[12..17].to_vec(), Mode::Sun, cx);
    model.new_collection("Two of a kind", ids[9..11].to_vec(), Mode::Single, cx);
    let blues = model.new_collection("Desk blues", ids[..9].to_vec(), Mode::Interval, cx);
    model.set(Showing::Collection(blues.id), None, cx);
    ids
}

fn set_scene(scene: &str, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
    match scene {
        "new" => unset(model, cx),
        "first" => {}
        "empty" => {
            unset(model, cx);
            let all: Vec<_> = model.collections().iter().map(|one| one.id.clone()).collect();
            all.iter().for_each(|id| model.delete_collection(id, cx));
            let all: Vec<_> = model.pictures().keys().cloned().collect();
            model.delete_from_library(&all, cx);
        }
        "one" => {
            unset(model, cx);
            let id = keep(1, 7, model, cx).remove(0);
            model.set(Showing::Picture(id), None, cx);
        }
        "many" => {
            usual(model, cx);
            keep(280, 11, model, cx);
        }
        "sixty" => {
            let ids = keep(60, 5, model, cx);
            let all = model.new_collection("Sixty of them", ids, Mode::Interval, cx);
            model.set(Showing::Collection(all.id), None, cx);
        }
        "missing" => {
            usual(model, cx);
            let hand = PhotoInHand::new(PhotoBase::mac("Not on this Mac"), "Lone tree");
            let picture = model.keep_photo(&hand, cx);
            let others: Vec<_> = model.pictures().keys().filter(|id| **id != picture.id).take(2).cloned().collect();
            let ids = [picture.id.clone()].into_iter().chain(others).collect();
            let made = model.new_collection("Around the lake", ids, Mode::Single, cx);
            model.set(Showing::Collection(made.id), None, cx);
        }
        "sun" => {
            usual(model, cx);
            let id = model.collections().iter().find(|one| one.name == "Evenings").map(|one| one.id.clone()).expect("it was made");
            model.set(Showing::Collection(id), None, cx);
        }
        "picture" => {
            let ids = usual(model, cx);
            model.set(Showing::Picture(ids[20].clone()), None, cx);
        }
        "long" => {
            let ids = usual(model, cx);
            model.rename_picture(&ids[0], "The arch over the bay on the last warm evening of the year", cx);
            let long = "Everything I liked in the winter of 2026, sorted by light";
            let made = model.new_collection(long, vec![ids[0].clone(), ids[3].clone()], Mode::Interval, cx);
            model.rename_picture(&ids[5], "Donaudampfschifffahrtsgesellschaft", cx);
            model.set(Showing::Collection(made.id), None, cx);
        }
        "alone" => {
            usual(model, cx);
            model.stop(cx);
        }
        "deleted" => {
            let ids = usual(model, cx);
            let last = model.new_collection("Slow mornings", ids[17..20].to_vec(), Mode::Interval, cx);
            model.put_on(Showing::Collection(last.id.clone()), None, cx);
            model.delete_collection(&last.id, cx);
        }
        "problem" => {
            usual(model, cx);
            let shown = DesktopStatusDisplay { problem: Some("macOS didn't take the picture".into()), ..Default::default() };
            let status = DesktopStatus::new([("mbp".to_owned(), shown)].into(), model.now());
            model.folder.save_status(&status).ok();
            model.refresh(cx);
        }
        _ => {
            usual(model, cx);
            model.new_collection("Still empty", Vec::new(), Mode::Interval, cx);
        }
    }
    model.dismiss_notice(cx);
}

impl Lab {
    fn new(scene: &str, displays: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let all = Rc::new(RefCell::new(some_displays(displays)));
        let shown = all.clone();
        let fixture = Fixture { displays: Rc::new(move || shown.borrow().clone()), ..Fixture::default() };
        let model = fixture.model(cx);
        model.update(cx, |model, cx| set_scene(scene, model, cx));
        let navigator = cx.new(Navigator::new);
        navigator.update(cx, |navigator, cx| navigator.open(Route::LIBRARY, cx));
        cx.observe(&navigator, |_, navigator, cx| println!("at {}", navigator.read(cx).current().key())).detach();
        let page = cx.new(|cx| LibraryPage::new(model.clone(), navigator.clone(), window, cx));
        page.update(cx, |page, cx| page.wall().update(cx, |wall, _| wall.seed(7)));
        Self { model, navigator, page, is_dark: fixture.is_dark, accent: fixture.accent, driver: fixture.driver, displays: all }
    }

    fn displays(&mut self, how: &str, cx: &mut Context<Self>) {
        *self.displays.borrow_mut() = some_displays(how);
        self.model.update(cx, |model, cx| {
            model.refresh(cx);
            if how != "unplugged" {
                return;
            }
            // The Studio Display had one of its own before it was unplugged.
            let studio = fixtures::displays().remove(2);
            let running = Running::new(Showing::Collection(model.collections().first().expect("a collection").id.clone()), model.now());
            let mut state = model.state().clone();
            state.displays.insert(studio.id, DisplayMemory { name: studio.name, size: studio.size, running: Some(running) });
            state.separate = true;
            model.folder.save_state(&state).ok();
            model.refresh(cx);
        });
    }

    fn find(&self, name: &str, cx: &App) -> Option<Showing> {
        if let Ok(at) = name.parse::<usize>() {
            return self.page.read(cx).hung().get(at).cloned();
        }
        let model = self.model.read(cx);
        let collection = model.collections().iter().find(|one| one.name.starts_with(name)).map(|one| Showing::Collection(one.id.clone()));
        let picture = || model.pictures().values().find(|one| one.name.starts_with(name)).map(|one| Showing::Picture(one.id.clone()));
        if name.is_empty() { None } else { collection.or_else(picture) }
    }

    fn moves(&mut self, how: &str, cx: &mut Context<Self>) {
        let (how, app) = how.split_once(' ').unwrap_or((how, ""));
        let state = match how {
            "off" => LockScreenState::Off,
            "missing" => LockScreenState::NotInstalled,
            "taken" => LockScreenState::Refused(LockScreenRefusal::Picked((!app.is_empty()).then(|| app.to_owned()))),
            "trouble" => LockScreenState::NotStarted,
            _ => LockScreenState::On { playing: false },
        };
        let movement = match how {
            "ready" => LoopState::Ready("/film.mov".into()),
            "failed" => LoopState::Failed("macOS can't play it.".into()),
            share => share.parse().map_or(LoopState::Waiting, LoopState::Making),
        };
        let driver = self.driver.clone();
        self.model.update(cx, |model, cx| {
            let recipe = model.on_now().now.and_then(|now| model.recipe(&now.slot));
            let display = model.main_display().id;
            let up = LockScreenPicture { display, still: "/up.heic".into(), recipe, movement, is_declined: false, other_app: None };
            driver.say_lock_screen(LockScreenNow { state, pictures: vec![up], ..Default::default() });
            model.set_moves_on_lock_screen(how != "off", cx);
            model.refresh(cx);
        });
    }
}

impl Render for Lab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.page.clone())
    }
}

fn files(own: &Entity<Lab>, what: &str, window: &mut Window, cx: &mut App) {
    let folder = own.read(cx).model.read(cx).folder.root.join("drop");
    let paths = ExternalPaths(vec![folder.join("Evening walk.jpg")].into());
    let at: Vec<f32> = what.split_whitespace().filter_map(|word| word.parse().ok()).collect();
    let size = window.viewport_size();
    let position = if let [x, y] = at[..] { point(px(x), px(y)) } else { point(size.width * 0.6, size.height * 0.7) };
    let events = match what.split_whitespace().next() {
        Some("over") => vec![FileDropEvent::Entered { position, paths }, FileDropEvent::Pending { position }],
        Some("out") => vec![FileDropEvent::Exited],
        _ => vec![FileDropEvent::Submit { position }],
    };
    for event in events {
        window.dispatch_event(PlatformInput::FileDrop(event), cx);
    }
}

fn main() {
    lab::run("Library", (1728.0, 1080.0), |window, cx| {
        freshcoat_model::init(cx);
        let lab = cx.new(|cx| Lab::new("usual", "1", window, cx));
        let on = |name: &'static str, cx: &mut App, f: fn(&mut Lab, &str, &mut Window, &mut Context<Lab>)| {
            let own = lab.clone();
            lab::command(name, cx, move |text, window, cx| {
                own.update(cx, |own, cx| {
                    f(own, text, window, cx);
                    cx.notify();
                })
            });
        };
        on("scene", cx, |own, scene, window, cx| *own = Lab::new(scene, "1", window, cx));
        on("displays", cx, |own, how, _, cx| own.displays(how, cx));
        on("each", cx, |own, on, _, cx| own.model.update(cx, |model, cx| model.set_separate(on == "1", cx)));
        on("dark", cx, |own, on, _, cx| {
            own.is_dark.set(on == "1");
            own.model.update(cx, |model, cx| model.refresh(cx));
        });
        on("accent", cx, |own, raw, _, cx| {
            own.accent.set(raw.parse().ok().and_then(MacAccent::from_raw_value));
            own.model.update(cx, |model, cx| model.refresh(cx));
        });
        on("pick", cx, |own, name, _, cx| {
            let picked = own.find(name, cx);
            own.page.update(cx, |page, cx| page.pick(picked, cx));
        });
        on("on", cx, |own, name, _, cx| {
            if let Some(showing) = own.find(name, cx) {
                own.model.update(cx, |model, cx| model.put_on(showing, None, cx));
            }
        });
        on("section", cx, |own, name, _, cx| {
            let section = match name {
                "collections" => Section::Collections,
                "pictures" => Section::Pictures,
                "screens" => Section::Screens,
                _ => Section::Top,
            };
            own.navigator.update(cx, |navigator, cx| navigator.open(Route::Library(section), cx));
        });
        on("moves", cx, |own, how, _, cx| own.moves(how, cx));
        on("stay", cx, |own, _, _, cx| own.model.update(cx, |model, cx| model.stay(None, cx)));
        on("takes", cx, |own, which, _, cx| {
            let driver = own.driver.clone();
            own.model.update(cx, |model, cx| {
                let all = model.displays().iter().map(|display| LockScreenPicture {
                    display: display.id.clone(),
                    still: "/up.heic".into(),
                    recipe: model.showing(Some(&display.id)).and_then(|now| model.recipe(&now.slot)),
                    movement: LoopState::Still,
                    is_declined: which == "all" || which == display.id,
                    other_app: None,
                });
                let pictures = all.collect();
                driver.say_lock_screen(LockScreenNow { state: LockScreenState::On { playing: false }, pictures, ..Default::default() });
                model.set_moves_on_lock_screen(true, cx);
                model.refresh(cx);
            });
        });
        on("bring", cx, |own, what, _, cx| {
            let page = own.page.clone();
            brings::bring(what, own.model.clone(), move |one, cx| page.update(cx, |page, cx| page.pick(Some(one.clone()), cx)), cx);
        });
        on("sample", cx, |own, _, _, cx| {
            let model = own.model.read(cx);
            let to = model.folder.root.join("drop/Evening walk.jpg");
            println!("sample {:?}", fixtures::photo_file(model, "starter-golden-pour", &to));
        });
        on("tell", cx, |own, _, _, cx| {
            let model = own.model.read(cx);
            let (collections, pictures) = (model.collections().len(), model.pictures().len());
            let on = model.running(None).map(|running| model.title_of(&running.showing));
            println!("{collections} collections, {pictures} pictures, on: {on:?}, asked {} times", own.driver.changes.get());
        });
        let own = lab.clone();
        lab::command("files", cx, move |what, window, cx| files(&own, what, window, cx));
        lab
    });
}
