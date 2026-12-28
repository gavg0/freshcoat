//! Pictures that move in the app: one that fills the window, and small ones on pages that fade over each other. Open it with
//! `FRESHCOAT_LAB_EXAMPLE=moving scripts/lab.sh model start`.
//!
//! Commands besides the usual ones: `scene window|pages`, `play 0|1`, `show <starter>` (without "starter-"), `next`, `page 0|1|2`,
//! `film <starter> [seconds]` (makes a film of it in 4K, takes it in as an own video and shows it; says when it is there),
//! `zoom <1 to 3>` (of a video's photo), `scroll 0|1` (the pages out of sight and back), `away 0|1` (as if another page was
//! open), `tell` (what the frames are like, and memory).

use freshcoat_kit::{PhotoBase, PixelSize, Recipe, Samples};
use freshcoat_model::{Images, LiveShape, LiveView, WallpaperModel, fixtures};
use freshcoat_render::{Cancel, PhotoSource, Quality, WallpaperRenderer};
use freshcoat_ui::{Motion, Presence, lab, page, panel, sans, text};
use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div, prelude::FluentBuilder, px};

struct Lab {
    model: Entity<WallpaperModel>,
    window: Entity<LiveView>,
    pages: Vec<(Entity<LiveView>, Presence)>,
    is_window: bool,
    is_away: bool,
    is_scrolled: bool,
    at: usize,
}

fn starter(name: &str) -> Option<Recipe> {
    let id = format!("starter-{name}");
    Samples::pictures().iter().find(|picture| picture.id == id).map(|picture| picture.recipe.clone())
}

impl Lab {
    fn new(model: Entity<WallpaperModel>, cx: &mut Context<Self>) -> Self {
        let window = cx.new(|cx| LiveView::for_library(&model, cx));
        let pages = ["first-light", "ember-pour", "slow-halo"].into_iter().enumerate().map(|(index, name)| {
            let view = cx.new(|cx| LiveView::for_library(&model, cx).radius(16.0));
            view.update(cx, |view, cx| view.set_shape(LiveShape::Display, cx));
            if let Some(recipe) = starter(name).or_else(|| Samples::pictures().get(index).map(|picture| picture.recipe.clone())) {
                view.update(cx, |view, cx| view.show(&recipe, true, cx));
            }
            (view, Presence::new(index == 0, Motion::Ease(0.6)))
        });
        let pages = pages.collect();
        window.update(cx, |live, cx| live.show(&Samples::pictures()[0].recipe, true, cx));
        Self { model, window, pages, is_window: true, is_away: false, is_scrolled: false, at: 0 }
    }

    fn views(&self) -> Vec<Entity<LiveView>> {
        if self.is_window { vec![self.window.clone()] } else { self.pages.iter().map(|(view, _)| view.clone()).collect() }
    }

    fn show(&self, recipe: &Recipe, cx: &mut Context<Self>) {
        self.window.update(cx, |live, cx| live.show(recipe, true, cx));
    }

    fn film(&self, name: &str, seconds: f64, cx: &mut Context<Self>) {
        let Some(recipe) = starter(name) else { return println!("there is no {name}") };
        let folder = self.model.read(cx).folder.clone();
        let made = cx.background_executor().spawn(async move {
            let (size, count) = (PixelSize::new(3840, 2160), (seconds * 30.0) as u32);
            let draft = folder.root.join("film.mov");
            std::fs::create_dir_all(folder.photos()).map_err(|error| error.to_string())?;
            let renderer = WallpaperRenderer::shared();
            let frame = &mut |index: u32| {
                let share = index as f32 / count as f32;
                freshcoat_motion::frame(&renderer, &recipe, share, size, Quality::Draft, &NoPhotos, &Cancel::new())
            };
            freshcoat_motion::write(&draft, size, count, &Cancel::new(), &|_| {}, frame).map_err(|error| error.to_string())?;
            let first = freshcoat_motion::Reel::open(&draft).and_then(|mut reel| {
                let all = freshcoat_kit::Rect::new(0.0, 0.0, 1.0, 1.0);
                reel.frame(0.0, size, all)
            });
            let first = first.map_err(|error| error.to_string())?.ok_or("no first frame")?;
            let bytes = heic(&first)?;
            let source = folder.store_photo(&bytes, "heic").map_err(|error| error.to_string())?;
            let place = folder.video_place(&source).ok_or("no place for it")?;
            std::fs::rename(&draft, place).map_err(|error| error.to_string())?;
            Ok::<_, String>(PhotoBase::new(source))
        });
        cx.spawn(async move |this, cx| {
            let made = made.await;
            this.update(cx, |this, cx| match made {
                Ok(photo) => {
                    this.show(&Recipe::plain(photo), cx);
                    println!("the film is there");
                }
                Err(problem) => println!("no film: {problem}"),
            })
            .ok();
        })
        .detach();
    }
}

/// The still a video gets.
fn heic(first: &freshcoat_render::Drawn) -> Result<Vec<u8>, String> {
    let blank = WallpaperRenderer::shared()
        .image(&Samples::pictures()[0].recipe, PixelSize::new(1, 1), Quality::Draft, &NoPhotos, &Cancel::new())
        .map_err(|error| error.to_string())?;
    let mut picture = blank;
    (picture.width, picture.height, picture.bgra) = (first.width, first.height, first.bgra.clone());
    picture.encoded(0.95).map_err(|error| error.to_string())
}

struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &freshcoat_kit::PhotoBaseSource) -> Option<std::path::PathBuf> {
        None
    }
}

impl Render for Lab {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let words =
            div().absolute().bottom(px(16.0)).left(px(16.0)).right(px(16.0)).child(
                panel().p(px(16.0)).child(sans(text::BODY).child("A panel over it, as on the Stage: what is behind it shows through")),
            );
        let (is_away, is_scrolled) = (self.is_away, self.is_scrolled);
        let pages = self.pages.iter_mut().map(|(view, shown)| (view.clone(), shown.now(window), shown.is_gone()));
        let pages: Vec<_> = pages.filter(|(.., is_gone)| !is_gone).collect();
        page().when(!is_away, |el| {
            if self.is_window {
                return el.child(div().absolute().inset_0().child(self.window.clone())).child(words);
            }
            el.children(pages.into_iter().map(|(view, shown, _)| {
                let place = div().absolute().left(px(120.0)).w(px(420.0)).h(px(260.0)).top(px(if is_scrolled { 4000.0 } else { 160.0 }));
                div().absolute().inset_0().opacity(shown).child(place.child(view))
            }))
        })
    }
}

/// What the kernel counts as this process's memory, graphics included, in MB.
fn memory() -> f64 {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    let mut info = [0_u64; 64];
    // SAFETY: more room than any version of the struct needs. ri_phys_footprint is the eighth number after 16 bytes of id.
    unsafe { proc_pid_rusage(std::process::id() as i32, 4, info.as_mut_ptr()) };
    info[2 + 7] as f64 / 1_048_576.0
}

fn main() {
    lab::run("freshcoat-model", (1440.0, 900.0), |_, cx| {
        freshcoat_model::init(cx);
        let model = fixtures::model(cx);
        let page = cx.new(|cx| Lab::new(model.clone(), cx));
        let command = |name: &'static str, cx: &mut gpui::App, f: fn(&mut Lab, &str, &mut Context<Lab>)| {
            let own = page.clone();
            lab::command(name, cx, move |words, _, cx| {
                own.update(cx, |own, cx| {
                    f(own, words, cx);
                    cx.notify();
                });
            });
        };
        command("scene", cx, |own, name, _| own.is_window = name == "window");
        command("away", cx, |own, is, _| own.is_away = is == "1");
        command("scroll", cx, |own, is, _| own.is_scrolled = is == "1");
        command("page", cx, |own, number, _| {
            let number: usize = number.parse().unwrap_or(0);
            own.pages.iter_mut().enumerate().for_each(|(index, (_, shown))| shown.show(index == number));
        });
        command("play", cx, |own, plays, cx| {
            own.views().iter().for_each(|view| view.update(cx, |view, cx| view.play(plays == "1", cx)));
        });
        command("show", cx, |own, name, cx| match starter(name) {
            Some(recipe) => own.show(&recipe, cx),
            None => println!("there is no {name}"),
        });
        command("next", cx, |own, _, cx| {
            own.at += 1;
            let all = Samples::pictures();
            own.show(&all[own.at % all.len()].recipe.clone(), cx);
        });
        command("zoom", cx, |own, zoom, cx| {
            let Some(mut recipe) = own.window.read(cx).recipe().cloned() else { return };
            if let Some(photo) = recipe.photo_mut() {
                photo.zoom = zoom.parse().unwrap_or(1.0);
            }
            own.show(&recipe, cx);
        });
        command("film", cx, |own, words, cx| {
            let mut words = words.split_whitespace();
            let name = words.next().unwrap_or("ember-pour").to_owned();
            own.film(&name, words.next().and_then(|seconds| seconds.parse().ok()).unwrap_or(4.0), cx);
        });
        command("tell", cx, |own, _, cx| {
            for view in own.views() {
                let view = view.read(cx);
                println!("plays {}, sharp {}, {}", view.is_playing(), view.is_sharp(), view.play_report().unwrap_or("no frames".into()));
            }
            let (count, bytes) = Images::held(cx);
            println!("memory {:.0} MB, {count} images held with {:.0} MB", memory(), bytes as f64 / 1e6);
        });
        page.clone()
    });
}
