//! Try on against a backstage that only writes down what it would do: this window plays the desktop. Nothing of this Mac is
//! hidden or changed. While nothing is tried on it shows the displays as they are drawn elsewhere.
//!
//! Commands besides the usual ones: `unplug <display>`, `plug <display>`, `try <others> [name]` (a new picture among that many of
//! the library),
//! `reach up|failed|never` (whether the desktop takes it), `blocked no|landscape|unnamed|deleted|full`,
//! `full 0|1` (whether this window plays full screen), `moment sleeps|displays|back`, `carry <file>` / `drop` (over the
//! mouse), `panel <png>` (the panel's own window, never on screen, as a picture), `tell` (what the backstage was asked).

use std::{cell::RefCell, collections::BTreeMap, path::PathBuf, rc::Rc, time::Duration};

use freshcoat_desktop::TryOnProblem;
use freshcoat_kit::{DesktopStatus, DisplayInfo, Palette, PictureKind, PixelSize, Rect, Showing, state::DesktopStatusDisplay};
use freshcoat_model::{Detail, RecordingDriver, TryThis, WallpaperModel, fixtures, picture};
use freshcoat_render::PictureCache;
use freshcoat_screens::{
    DisplayTile, Moment, RecordingBackstage, TryOnSession, TryOnView, beside, init_with,
    try_on::{PanelRoot, current},
};
use freshcoat_ui::{FADE, Presence, fg, lab, page, sans};
use gpui::{
    App, AppContext, Context, Entity, ExternalPaths, FileDropEvent, Focusable, FontWeight, IntoElement, ParentElement, PlatformInput,
    Render, SharedString, Styled, Window, div, px,
};

type Displays = Rc<RefCell<Vec<DisplayInfo>>>;

struct Lab {
    model: Entity<WallpaperModel>,
    driver: Rc<RecordingDriver>,
    displays: Displays,
    backstage: Rc<RecordingBackstage>,
    panel: Option<(Entity<TryOnSession>, Entity<TryOnView>, Presence)>,
    reach: &'static str,
}

fn wide() -> DisplayInfo {
    DisplayInfo::new("38", "38-inch display", PixelSize::new(3840, 1600), Rect::new(0.0, 0.0, 3840.0, 1600.0))
}

fn laptop(x: f64, y: f64) -> DisplayInfo {
    let frame = Rect::new(x, y, 1728.0, 1117.0);
    DisplayInfo {
        is_built_in: true,
        has_notch: true,
        is_main: true,
        ..DisplayInfo::new("mbp", "MacBook Pro", PixelSize::new(3456, 2234), frame)
    }
}

fn studio() -> DisplayInfo {
    DisplayInfo::new("27", "Studio Display", PixelSize::new(5120, 2880), Rect::new(-2560.0, 100.0, 2560.0, 1440.0))
}

fn collection(id: &str) -> Showing {
    Showing::Collection(format!("starter-{id}"))
}

fn status(model: &WallpaperModel, id: &str, file: Option<String>, problem: Option<&str>) {
    let shown = DesktopStatusDisplay { file, problem: problem.map(str::to_owned), ..Default::default() };
    model.folder.save_status(&DesktopStatus::new(BTreeMap::from([(id.to_owned(), shown)]), model.now())).ok();
}

fn library(cx: &mut App) -> (Entity<WallpaperModel>, Rc<RecordingDriver>, Displays) {
    let displays: Displays = Rc::new(RefCell::new(vec![wide(), laptop(3840.0, 0.0)]));
    let shown = displays.clone();
    let fixture = fixtures::Fixture {
        displays: Rc::new(move || shown.borrow().clone()),
        showing: Some(collection("slow-halo")),
        ..Default::default()
    };
    (fixture.model(cx), fixture.driver, displays)
}

impl Lab {
    fn new(cx: &mut Context<Self>) -> Self {
        let backstage = Rc::new(RecordingBackstage::default());
        init_with(backstage.clone(), cx);
        let (model, driver, displays) = library(cx);
        // The engine's part: a picture is up a moment after it was asked for.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(600)).await;
                let done = this.update(cx, |this, cx| {
                    let reach = this.reach;
                    let tried = this.model.read(cx).state().try_on.as_ref().map(|try_on| try_on.recipe.clone());
                    if let Some(recipe) = tried.filter(|_| reach != "never") {
                        this.model.update(cx, |model, cx| {
                            let display = model.main_display();
                            let file = format!("/x/{}.heic", PictureCache::key(&recipe, display.size));
                            status(model, &display.id, Some(file), (reach == "failed").then_some("The photo isn't on this Mac."));
                            model.refresh(cx);
                        });
                    }
                    cx.notify();
                });
                if done.is_err() {
                    return;
                }
            }
        })
        .detach();
        Self { model, driver, displays, backstage, panel: None, reach: "up" }
    }

    fn try_on(&mut self, rest: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (count, name) = rest.split_once(' ').unwrap_or((rest, "Lagoon Petals"));
        let count: usize = count.parse().unwrap_or(8);
        let model = self.model.read(cx);
        let mut recipe = model.picture("starter-ember-petals").expect("a starter").recipe.clone();
        recipe.colors = Palette::LAGOON.colors;
        let library = model.pictures_of(PictureKind::Drawn).into_iter().cycle().take(count);
        let mut others: Vec<_> = library.enumerate().map(|(i, one)| (one.name.clone(), varied(&one.recipe, i))).collect();
        if count > 0 {
            others.insert(count / 2, (name.to_owned(), recipe.clone()));
        }
        let this = TryThis { others, ..TryThis::new(recipe, name) };
        freshcoat_model::try_on(this, &self.model.clone(), window, cx);
    }

    fn unplug(&mut self, id: &str, is_there: bool, cx: &mut Context<Self>) {
        let known = [studio(), wide(), laptop(3840.0, 0.0)];
        let mut displays = self.displays.borrow_mut();
        displays.retain(|display| display.id != id);
        if is_there {
            displays.extend(known.into_iter().find(|display| display.id == id));
        }
        drop(displays);
        self.backstage.say(Moment::DisplaysChanged);
        self.model.update(cx, |model, cx| model.refresh(cx));
    }
}

/// More pictures than the library has.
fn varied(recipe: &freshcoat_kit::Recipe, i: usize) -> freshcoat_kit::Recipe {
    freshcoat_kit::Recipe { seed: recipe.seed + (i / 20) as f32, ..recipe.clone() }
}

impl Render for Lab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = current(cx);
        match (&session, &self.panel) {
            (Some(session), known) if known.as_ref().is_none_or(|(shown, ..)| shown != session) => {
                let view = cx.new(|cx| TryOnView::new(session.clone(), cx));
                window.focus(&view.focus_handle(cx), cx);
                let there = known.as_ref().map_or(Presence::entering(FADE), |(_, _, there)| *there);
                self.panel = Some((session.clone(), view, there));
            }
            _ => {}
        }
        let desktop = self.panel.as_mut().map(|(session, view, there)| {
            there.show(session.read(cx).end().is_none());
            let model = self.model.read(cx);
            let recipe = match &model.state().try_on {
                Some(try_on) => Some(try_on.recipe.clone()),
                None => model.showing(None).and_then(|now| model.recipe(&now.slot)),
            };
            let bar = div().absolute().top_0().left_0().right_0().px(px(18.0)).py(px(7.0)).flex().gap(px(20.0));
            let words = ["Freshcoat", "File", "Edit", "View", "Window"].map(|word| sans(13.0).font_weight(FontWeight::MEDIUM).child(word));
            div()
                .absolute()
                .inset_0()
                .opacity(there.now(window))
                .child(picture("desktop", &self.model, recipe, Detail::Window))
                .child(bar.text_color(fg()).children(words))
                .child(div().absolute().inset_0().pb(px(34.0)).flex().flex_col().justify_end().items_center().child(view.clone()))
        });
        if self.panel.as_ref().is_some_and(|(.., there)| there.is_gone()) {
            self.panel = None;
        }
        let model = self.model.read(cx);
        let recipe = model.showing(None).and_then(|now| model.recipe(&now.slot));
        let shown = self.displays.borrow().clone();
        let row = beside(&shown, (1100.0, 420.0, 60.0), 48.0).into_iter().filter_map(|(id, shape)| {
            let display = shown.iter().find(|display| display.id == id)?;
            let tile = DisplayTile::new(SharedString::from(id), display, recipe.clone(), shape, &self.model);
            Some(div().w(px(shape.width)).h(px(shape.height)).child(tile))
        });
        page().child(div().size_full().flex().items_center().justify_center().gap(px(48.0)).children(row)).children(desktop)
    }
}

fn main() {
    lab::run("Freshcoat screens", (1440.0, 900.0), |_, cx| {
        freshcoat_model::init(cx);
        let lab = cx.new(Lab::new);
        type Act = fn(&mut Lab, &str, &mut Window, &mut Context<Lab>);
        let acts: [(&'static str, Act); 10] = [
            ("unplug", |lab, id, _, cx| lab.unplug(id, false, cx)),
            ("plug", |lab, id, _, cx| lab.unplug(id, true, cx)),
            ("try", Lab::try_on),
            ("reach", |lab, how, _, _| lab.reach = String::leak(how.to_owned())),
            ("blocked", |lab, how, _, _| {
                lab.driver.try_on_problem.set(match how {
                    "landscape" => Some(TryOnProblem::MovingLandscape),
                    "unnamed" => Some(TryOnProblem::Unnamed),
                    "deleted" => Some(TryOnProblem::FileIsGone),
                    "full" => Some(TryOnProblem::FullScreen),
                    _ => None,
                });
            }),
            ("full", |lab, on, _, _| lab.backstage.full_screen.set(on == "1")),
            ("moment", |lab, moment, _, _| {
                lab.backstage.say(match moment {
                    "sleeps" => Moment::Sleeps,
                    "displays" => Moment::DisplaysChanged,
                    _ => Moment::WindowIsBack,
                });
            }),
            ("carry", |_, file, window, cx| {
                let paths = ExternalPaths([PathBuf::from(file)].into_iter().collect());
                let (window, position) = (window.window_handle(), window.mouse_position());
                cx.defer(move |cx| {
                    let events = [FileDropEvent::Entered { position, paths }, FileDropEvent::Pending { position }];
                    for event in events {
                        window.update(cx, |_, window, cx| _ = window.dispatch_event(PlatformInput::FileDrop(event), cx)).ok();
                    }
                });
            }),
            ("drop", |_, _, window, cx| {
                let (window, position) = (window.window_handle(), window.mouse_position());
                cx.defer(move |cx| {
                    let event = PlatformInput::FileDrop(FileDropEvent::Submit { position });
                    window.update(cx, |_, window, cx| _ = window.dispatch_event(event, cx)).ok();
                });
            }),
            ("tell", |lab, _, _, cx| {
                let session = current(cx).map(|session| session.read(cx).end());
                println!("{:?}, up: {session:?}", lab.backstage.acts.borrow());
            }),
        ];
        for (name, act) in acts {
            let lab = lab.clone();
            lab::command(name, cx, move |rest, window, cx| {
                lab.update(cx, |lab, cx| {
                    act(lab, rest, window, cx);
                    cx.notify();
                });
            });
        }
        lab::command("panel", cx, |file, _, cx| {
            let Some(session) = current(cx) else { return println!("nothing is tried on") };
            let (file, opened) = (PathBuf::from(file), PanelRoot::open(&session, cx));
            cx.spawn(async move |cx| {
                let Ok(panel) = opened.await else { return println!("the panel didn't open") };
                let panel = gpui::AnyWindowHandle::from(panel);
                cx.background_executor().timer(Duration::from_millis(900)).await;
                let drawn = panel.update(cx, |_, window, cx| {
                    window.refresh();
                    _ = window.draw(cx);
                    window.render_to_image()
                });
                match drawn {
                    Ok(Ok(image)) => println!("{:?}", image.save(&file)),
                    other => println!("no picture: {:?}", other.map(|drawn| drawn.map(|_| ()))),
                }
                panel.update(cx, |_, window, _| window.remove_window()).ok();
            })
            .detach();
        });
        lab
    });
}
