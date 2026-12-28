//! An open collection on the fixture library.
//!
//! Commands besides the usual ones: `open <collection id>`, `fill <count> [mode]` (a new collection with that many
//! starters, 0 is empty), `name <text>`, `mode single|interval|sun`, `every <minutes>`, `only 0|1` (only dark in dark mode), `dark 0|1`,
//! `set 0|1` (on the desktop or not), `separate 0|1`, `files x y [drop|away]`, `photos <count>` (puts photos where files
//! come from), `load <index>` (downloads one of macOS's from port 47811 of this Mac), `block moving|gone|full|no` (what is in the way
//! of a try-on), `hour <0-24>` (another time of the fixture's day), `focus`, `tell`.

use std::{cell::Cell, path::PathBuf, rc::Rc};

use freshcoat_desktop::{PlaceHit, PlaceSearch, TryOnProblem, WallpaperCatalogAsset};
use freshcoat_kit::{IntervalSetup, Mode, PictureID, Place, Samples, Showing, WallpaperCollection};
use freshcoat_model::{Navigator, RecordingDriver, Route, WallpaperModel, fixtures, fixtures::Fixture};
use freshcoat_stage::{Find, StagePage};
use freshcoat_ui::lab;
use gpui::{
    App, AppContext, Context, Entity, ExternalPaths, FileDropEvent, IntoElement, ParentElement, PlatformInput, Render, Styled, Window, div,
    point, px,
};

/// Nothing in the lab goes over the network: a click on a download asks this Mac, where nobody answers.
const NOWHERE: &str = "http://127.0.0.1:47811/wallpaper.zip";

struct Lab {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    page: Entity<StagePage>,
    id: String,
    is_dark: Rc<Cell<bool>>,
    driver: Rc<RecordingDriver>,
}

/// Three cities, a wrong one and a slow answer, without asking anybody.
fn cities() -> Find {
    Rc::new(|name| {
        let name = name.to_owned();
        Box::pin(async move {
            let hit = |name: &str, region: &str, latitude: f64, longitude: f64| PlaceHit {
                place: Place::new(name, latitude, longitude),
                region: region.into(),
            };
            match name.to_lowercase().as_str() {
                "nowhere" => PlaceSearch::Failed("No city is called nowhere.".into()),
                "wait" => std::future::pending().await,
                _ => PlaceSearch::Found(vec![
                    hit("Tromsø", "Troms, Norway", 69.65, 18.96),
                    hit("Lisbon", "Portugal", 38.72, -9.14),
                    hit("Lisbon", "Ohio, United States", 40.77, -80.77),
                ]),
            }
        })
    })
}

impl Lab {
    fn new(hour: Option<f64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut fixture = Fixture::default();
        if let Some(hour) = hour {
            fixture.now = fixture.now.map(|now| freshcoat_kit::adding(now, (hour - 16.45) * 3600.0));
        }
        let model = fixture.model(cx);
        model.update(cx, |model, cx| model.page_opened(cx));
        let navigator = cx.new(Navigator::new);
        cx.observe(&navigator, |_, _, cx| cx.notify()).detach();
        let id = "starter-slow-halo".to_owned();
        let page = Self::make(&model, &navigator, &id, window, cx);
        Self { model, navigator, page, id, is_dark: fixture.is_dark, driver: fixture.driver }
    }

    fn make(
        model: &Entity<WallpaperModel>,
        navigator: &Entity<Navigator>,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<StagePage> {
        navigator.update(cx, |navigator, cx| {
            navigator.turn_to(Route::LIBRARY, cx);
            navigator.open(Route::Collection(id.to_owned()), cx);
        });
        let page = cx.new(|cx| StagePage::new(model.clone(), navigator.clone(), id.to_owned(), window, cx));
        page.update(cx, |page, _| {
            page.find_with(cities());
            page.load_from(NOWHERE);
        });
        page
    }

    fn open(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.page = Self::make(&self.model, &self.navigator, &id, window, cx);
        self.id = id;
        cx.notify();
    }

    fn change(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut WallpaperCollection)) {
        let id = self.id.clone();
        self.model.update(cx, |model, cx| {
            let Some(mut stored) = model.collection(&id).cloned() else { return };
            f(&mut stored);
            model.save_collection(&stored, cx);
        });
    }

    fn drop_folder(&self, cx: &App) -> PathBuf {
        self.model.read(cx).folder.root.join("drop")
    }

    fn files(&self, rest: &str, window: &mut Window, cx: &mut Context<Self>) {
        let numbers: Vec<f32> = rest.split_whitespace().filter_map(|number| number.parse().ok()).collect();
        let position = point(px(numbers.first().copied().unwrap_or(0.0)), px(numbers.get(1).copied().unwrap_or(0.0)));
        let folder = std::fs::read_dir(self.drop_folder(cx)).into_iter().flatten().flatten();
        let paths: Vec<PathBuf> = folder.map(|file| file.path()).collect();
        let event = match rest.split_whitespace().last() {
            Some("drop") => FileDropEvent::Submit { position },
            Some("away") => FileDropEvent::Exited,
            Some("enter") => FileDropEvent::Entered { position, paths: ExternalPaths(paths.into()) },
            _ => FileDropEvent::Pending { position },
        };
        window.defer(cx, move |window, cx| _ = window.dispatch_event(PlatformInput::FileDrop(event), cx));
    }

    fn does(&mut self, name: &str, rest: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (first, more) = rest.split_once(' ').unwrap_or((rest, ""));
        let mode = |name: &str| match name {
            "single" => Mode::Single,
            "sun" => Mode::Sun,
            _ => Mode::Interval,
        };
        let is_on = first == "1";
        match name {
            "open" => self.open(rest.to_owned(), window, cx),
            "fill" => {
                let count = first.parse().unwrap_or(0);
                let ids: Vec<PictureID> = Samples::pictures().iter().take(count).map(|picture| picture.id.clone()).collect();
                let made = self.model.update(cx, |model, cx| model.new_collection("Evening walk", ids, mode(more), cx));
                self.open(made.id, window, cx);
            }
            "mode" => self.change(cx, |stored| stored.mode = mode(first)),
            "name" => self.change(cx, |stored| rest.clone_into(&mut stored.name)),
            "every" => {
                let minutes = first.parse().unwrap_or(120);
                self.change(cx, |stored| stored.interval = IntervalSetup { minutes, ..stored.interval });
            }
            "only" => self.change(cx, |stored| stored.dark_only = is_on),
            "dark" => {
                self.is_dark.set(is_on);
                self.model.update(cx, |model, cx| model.refresh(cx));
            }
            "set" => {
                let showing = Showing::Collection(self.id.clone());
                self.model.update(cx, |model, cx| if is_on { model.set(showing, None, cx) } else { model.stop(cx) });
            }
            "separate" => self.model.update(cx, |model, cx| model.set_separate(is_on, cx)),
            "files" => self.files(rest, window, cx),
            "photos" => {
                let folder = self.drop_folder(cx);
                for (index, picture) in Samples::pictures().iter().take(first.parse().unwrap_or(2)).enumerate() {
                    let file = folder.join(format!("Walk {}.heic", index + 1));
                    if let Err(error) = fixtures::photo_file(self.model.read(cx), &picture.id, &file) {
                        eprintln!("no photo: {error}");
                    }
                }
            }
            "load" => {
                let model = self.model.read(cx);
                let scan = model.mac.scan(false);
                let missing: Vec<_> = scan.items.iter().filter(|item| scan.file(item).is_none()).collect();
                let Some(item) = missing.get(first.parse::<usize>().unwrap_or(0)) else { return eprintln!("all of them are here") };
                let asset = WallpaperCatalogAsset { id: item.id.clone(), url: NOWHERE.into(), sha1: Vec::new(), download_size: 45_000_000 };
                model.downloads.start(&asset, &model.folder.root, |_| ());
                cx.notify();
            }
            "block" => self.driver.try_on_problem.set(match first {
                "moving" => Some(TryOnProblem::MovingLandscape),
                "gone" => Some(TryOnProblem::FileIsGone),
                "full" => Some(TryOnProblem::FullScreen),
                _ => None,
            }),
            "hour" => {
                *self = Self::new(first.parse().ok(), window, cx);
                cx.notify();
            }
            "tell" => {
                let model = self.model.read(cx);
                let stored = model.collection(&self.id);
                println!("route {:?}", self.navigator.read(cx).current());
                println!("{stored:#?}");
                println!("notice {:?}, running {:?}", model.notice().map(|notice| notice.text.clone()), model.running(None));
            }
            _ => {}
        }
    }
}

impl Render for Lab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let route = self.navigator.read(cx).current().clone();
        let is_here = matches!(&route, Route::Collection(id) if *id == self.id);
        let words = format!("Another page: {}", route.title(self.model.read(cx)));
        if is_here { self.page.clone().into_any_element() } else { div().p(px(80.0)).child(words).into_any_element() }
    }
}

fn main() {
    lab::run("freshcoat-stage", (1440.0, 900.0), |window, cx| {
        freshcoat_model::init(cx);
        // A try-on would hide windows. Here it only says so.
        freshcoat_model::set_try_on(cx, |_, model, _, cx| model.update(cx, |model, cx| model.show("Trying it on", cx)));
        let own = cx.new(|cx| Lab::new(None, window, cx));
        let names = [
            "open", "fill", "name", "mode", "every", "only", "dark", "set", "separate", "files", "photos", "load", "block", "hour", "tell",
        ];
        for name in names {
            let own = own.clone();
            lab::command(name, cx, move |rest, window, cx| own.update(cx, |own, cx| own.does(name, rest, window, cx)));
        }
        own
    });
}
