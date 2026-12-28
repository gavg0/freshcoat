//! Home on the fixture library. `FRESHCOAT_LAB_STARTERS=1` for the library a new Mac has.
//!
//! Commands besides the usual ones:
//! `scene <name>` starts over with another library or desktop: usual, own (26 pictures, 4 collections), many (300), nothing (no
//! wallpaper set), empty (no library at all), single, each (three displays), problem, long, light, photo
//! `tool studio|shuffle|library` opens one, `film` what the films did since it was asked last, `at` where the navigator is, `back`
//! `dice <seed>` other pictures to come from the next `scene` on
//! `waits <name>` leaves unfinished work in the Studio
//! `sample` puts a photo where "Your photo" finds it, `drop over|wall|out|here|two|broken|video|loop` files from
//! Finder (`video` and `loop`, on the wall, take target/lab/clip.mov, any short one), `newest` puts on what was kept last

#[path = "lab/scenes.rs"]
mod scenes;

use freshcoat_home::{HomePage, Tool};
use freshcoat_kit::{Mode, Showing};
use freshcoat_model::{Draft, Navigator, Unfinished, WallpaperModel, fixtures};
use freshcoat_ui::lab;
use gpui::{
    App, AppContext, Context, Entity, ExternalPaths, FileDropEvent, IntoElement, ParentElement, PlatformInput, Render, Styled, Window, div,
    point, px,
};

pub struct Lab {
    pub model: Entity<WallpaperModel>,
    pub navigator: Entity<Navigator>,
    pub page: Entity<HomePage>,
}

impl Render for Lab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Like the app: what is under another page isn't drawn.
        let is_home = self.navigator.read(cx).before().is_none();
        div().size_full().children(is_home.then(|| self.page.clone()))
    }
}

fn commands(lab: &Entity<Lab>, cx: &mut App) {
    let own = lab.clone();
    lab::command("scene", cx, move |scene, window, cx| {
        let next = scenes::start(scene, window, cx);
        own.update(cx, |own, cx| {
            *own = next;
            cx.notify();
        });
    });
    let own = lab.clone();
    lab::command("dice", cx, |seed, _, cx| cx.set_global(scenes::Seed(seed.trim().parse().unwrap_or(8))));
    lab::command("tool", cx, move |tool, _, cx| {
        let page = own.read(cx).page.clone();
        page.update(cx, |page, cx| Tool::from_key(tool).into_iter().for_each(|tool| page.open_tool(tool, cx)));
    });
    let own = lab.clone();
    lab::command("film", cx, move |_, _, cx| {
        let page = own.read(cx).page.clone();
        println!("{}", page.update(cx, |page, _| page.report()));
    });
    let own = lab.clone();
    lab::command("at", cx, move |_, _, cx| println!("at {}", own.read(cx).navigator.read(cx).current().key()));
    let own = lab.clone();
    lab::command("back", cx, move |_, _, cx| {
        let navigator = own.read(cx).navigator.clone();
        navigator.update(cx, |navigator, cx| navigator.back(cx));
        own.update(cx, |_, cx| cx.notify());
    });
    let own = lab.clone();
    lab::command("waits", cx, move |name, _, cx| {
        let model = own.read(cx).model.clone();
        let recipe = model.read(cx).pictures().values().next().map(|picture| picture.recipe.clone());
        let work = recipe.map(|recipe| Unfinished { draft: Draft::new(recipe, name), photo_name: None });
        model.update(cx, |model, cx| model.set_unfinished(work, cx));
    });
    let own = lab.clone();
    lab::command("desk", cx, move |what, _, cx| {
        let model = own.read(cx).model.clone();
        model.update(cx, |model, cx| {
            match what.trim() {
                "stay" => model.stay(None, cx),
                "go-on" => model.go_on(None, cx),
                "leave" => model.stop(cx),
                "skip" => model.skip(None, cx),
                "sun" => model.set_mode(Mode::Sun, None, cx),
                "delete" => {
                    let on = model.on_now().showing;
                    match on {
                        Some(Showing::Picture(id)) => model.delete_from_library(&[id], cx),
                        Some(Showing::Collection(id)) => model.delete_collection(&id, cx),
                        None => {}
                    }
                }
                id => _ = model.put_on(Showing::Picture(id.to_owned()), None, cx),
            }
            model.dismiss_notice(cx);
        });
    });
    let own = lab.clone();
    lab::command("sample", cx, move |_, _, cx| {
        let model = own.read(cx).model.read(cx);
        let file = model.folder.root.join("drop/Evening walk.jpg");
        println!("sample {:?}", fixtures::photo_file(model, "starter-golden-pour", &file));
    });
    let own = lab.clone();
    lab::command("newest", cx, move |_, _, cx| {
        let model = own.read(cx).model.clone();
        let newest = model.read(cx).pictures().values().max_by_key(|picture| picture.created_at).map(|picture| picture.id.clone());
        model.update(cx, |model, cx| _ = newest.map(|id| model.put_on(Showing::Picture(id), None, cx)));
    });
    let own = lab.clone();
    lab::command("drop", cx, move |what, window, cx| {
        let folder = own.read(cx).model.read(cx).folder.root.join("files");
        let (size, model) = (window.viewport_size(), own.read(cx).model.clone());
        let mut paths = ExternalPaths(Default::default());
        let names: &[(&str, &str)] = match what {
            "two" => &[("starter-golden-pour", "Evening walk.jpg"), ("starter-cobalt-pour", "Early.jpg")],
            "broken" => &[("", "Broken.jpg")],
            "video" | "loop" => &[("loop", "Loop.mov")],
            _ => &[("starter-golden-pour", "Evening walk.jpg")],
        };
        std::fs::create_dir_all(&folder).ok();
        for (id, name) in names {
            let file = folder.join(name);
            if *id == "loop" {
                std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/lab/clip.mov"), &file).ok();
            } else if id.is_empty() {
                std::fs::write(&file, "no picture").ok();
            } else {
                fixtures::photo_file(model.read(cx), id, &file).ok();
            }
            paths.0.push(file);
        }
        let y = if matches!(what, "wall" | "loop") { size.height - px(24.0) } else { size.height * 0.3 };
        let position = point(size.width * 0.4, y);
        if what != "here" {
            window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Entered { position, paths }), cx);
            window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Pending { position }), cx);
        }
        match what {
            "over" => {}
            "out" => _ = window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Exited), cx),
            _ => _ = window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Submit { position }), cx),
        }
    });
}

fn main() {
    lab::run("Home", (1728.0, 1080.0), |window, cx| {
        freshcoat_model::init(cx);
        let first = scenes::start("usual", window, cx);
        let lab = cx.new(|_| first);
        commands(&lab, cx);
        lab
    });
}
