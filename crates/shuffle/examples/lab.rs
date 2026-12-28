//! Shuffle and the photo wall on the fixture library.
//!
//! Commands besides the usual ones: `open shuffle|photo` (a new visit; without a photo it asks for one), `photo tree|gone|own|none`
//! (what is in hand), `dice <n>` (start over with these dice), `keep <tile>`, `select <tile>`, `words <text>`, `shape`, `options`,
//! `into <collection id>`, `displays <count> [own]` (how many there are, and whether each has its own), `hold x y [/path]` (a file from Finder over the window), `leave` (away from it), `let-go x y`, `drop` (a photo for the button
//! that asks for one), `tell`. In Shuffle: `swipe <dx> <dy> <seconds> [still|flick]` are two fingers on the
//! trackpad, `film` says how evenly the pictures came since it was asked last.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use freshcoat_kit::{Dice, Palette, PhotoBase, PhotoBaseSource, Samples, ShapeKind, ShuffleText};
use freshcoat_model::{Images, Navigator, PhotoInHand, Route, WallpaperModel, fixtures, fixtures::Fixture, page_frame};
use freshcoat_shuffle::{PhotoPage, ShufflePage, ShuffleWall, Verdict};
use freshcoat_ui::{lab, page, poster};
use gpui::{
    App, AppContext, Context, Entity, ExternalPaths, FileDropEvent, IntoElement, ParentElement, PlatformInput, Render, ScrollDelta,
    ScrollEvent, Styled, TouchPhase, Window, div, point, px,
};

/// Shows the page the navigator is at, as the app does.
struct Lab {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    open: Vec<(u64, Open)>,
}

#[derive(Clone)]
enum Open {
    Shuffle(Entity<ShufflePage>),
    Photo(Entity<PhotoPage>),
}

impl Render for Lab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pages = self.navigator.read(cx).pages().to_vec();
        self.open.retain(|(id, _)| pages.iter().any(|page| page.id == *id));
        let now = pages.last().expect("there is always a page").clone();
        if !matches!(now.route, Route::Shuffle | Route::Photo) {
            let title = now.route.title(self.model.read(cx));
            let title = div().absolute().inset_0().flex().items_center().justify_center().child(poster(title, 74.0, 118.0));
            return page().child(page_frame(&self.model, &self.navigator, cx).child(title));
        }
        let there = self.open.iter().find(|(id, _)| *id == now.id).map(|(_, page)| page.clone());
        let shown = there.unwrap_or_else(|| {
            let (model, navigator) = (self.model.clone(), self.navigator.clone());
            let made = match now.route {
                Route::Photo => Open::Photo(cx.new(|cx| PhotoPage::new(model, navigator, window, cx))),
                _ => Open::Shuffle(cx.new(|cx| ShufflePage::new(model, navigator, window, cx))),
            };
            self.open.push((now.id, made.clone()));
            made
        });
        let whole = div().size_full();
        match shown {
            Open::Shuffle(page) => whole.child(page),
            Open::Photo(page) => whole.child(page),
        }
    }
}

/// Fingers go `dx` and `dy` points in so many seconds.
fn swipe(words: &str, window: &mut Window, cx: &mut App) {
    const EVERY: Duration = Duration::from_millis(8);
    let numbers: Vec<f32> = words.split_whitespace().filter_map(|word| word.parse().ok()).collect();
    let [dx, dy, seconds] = numbers[..] else { return eprintln!("swipe <dx> <dy> <seconds> [still|flick|hold]") };
    let is = |how: &str| words.ends_with(how);
    let (is_still, has_momentum, is_held) = (is("still"), is("flick"), is("hold"));
    let count = (seconds / EVERY.as_secs_f32()).ceil().max(1.0);
    let send = move |touch_phase, part: f32, cx: &mut gpui::AsyncWindowContext| {
        let delta = ScrollDelta::Pixels(point(px(dx * part / count), px(dy * part / count)));
        let event = ScrollEvent { position: point(px(500.0), px(300.0)), delta, touch_phase, ..Default::default() };
        cx.update(|window, cx| _ = window.dispatch_event(PlatformInput::Scroll(event), cx)).ok();
    };
    let steps = async move |cx: &mut gpui::AsyncWindowContext| {
        send(TouchPhase::Started, 0.0, cx);
        for _ in 0..count as usize {
            cx.background_executor().timer(EVERY).await;
            send(TouchPhase::Moved, 1.0, cx);
        }
        // Until they are taken for gone.
        if is_held {
            return;
        }
        if is_still {
            cx.background_executor().timer(Duration::from_millis(200)).await;
        }
        send(TouchPhase::Ended, 0.0, cx);
        for step in 0..if has_momentum { 90 } else { 0 } {
            cx.background_executor().timer(EVERY).await;
            send(TouchPhase::Moved, 0.96_f32.powi(step), cx);
        }
    };
    window.spawn(cx, async move |cx| steps(cx).await).detach();
}

fn photo(which: &str, model: &WallpaperModel) -> Option<PhotoInHand> {
    let of = |source: PhotoBaseSource, name: &str| Some(PhotoInHand::new(PhotoBase { focus_y: 0.6, ..PhotoBase::new(source) }, name));
    match which {
        "tree" => of(PhotoBaseSource::Mac("Tree".into()), "Tree"),
        "gone" => of(PhotoBaseSource::File("0000.heic".into()), "Lone Tree"),
        "own" => {
            let stored = freshcoat_render::PhotoFile::import(&own_photo(model, "walk"), &model.folder).expect("taken in");
            of(PhotoBaseSource::clone(&stored), "A walk along the coast in December")
        }
        _ => None,
    }
}

fn own_photo(model: &WallpaperModel, name: &str) -> PathBuf {
    let file = model.folder.root.join(format!("camera/{name}.heic"));
    if !file.exists() {
        fixtures::photo_file(model, &Samples::pictures()[3].id, &file).expect("a photo");
    }
    file
}

fn two(text: &str) -> (f32, f32) {
    let mut numbers = text.split_whitespace().filter_map(|part| part.parse().ok());
    (numbers.next().unwrap_or(0.0), numbers.next().unwrap_or(0.0))
}

fn main() {
    if freshcoat_render::answer_try() {
        return;
    }
    lab::run("freshcoat-shuffle", (1440.0, 900.0), |_, cx| {
        freshcoat_model::init(cx);
        let count = Rc::new(Cell::new(3));
        let shown = count.clone();
        let displays = move || fixtures::displays().into_iter().take(shown.get()).collect();
        let model = Fixture { displays: Rc::new(displays), ..Fixture::default() }.model(cx);
        let navigator = cx.new(Navigator::new);
        navigator.update(cx, |navigator, cx| navigator.open(Route::Shuffle, cx));
        for is_photo in [false, true] {
            ShuffleWall::of(&model, is_photo, cx).update(cx, |wall, _| wall.dice = Dice::new(11));
        }
        let page = cx.new(|cx| {
            cx.observe(&navigator, |_, _, cx| cx.notify()).detach();
            Lab { model: model.clone(), navigator: navigator.clone(), open: Vec::new() }
        });
        let wall = {
            let (model, navigator) = (model.clone(), navigator.clone());
            Rc::new(move |cx: &mut App| ShuffleWall::of(&model, *navigator.read(cx).current() == Route::Photo, cx))
        };
        type Change = fn(&str, &mut ShuffleWall, &Entity<WallpaperModel>, &mut App);
        let changes: [(&'static str, Change); 7] = [
            ("dice", |seed, wall, model, cx| {
                wall.dice = Dice::new(seed.parse().unwrap_or(11));
                let photo = model.read(cx).photo_in_hand.clone();
                wall.arrive(photo);
            }),
            ("keep", |at, wall, model, cx| {
                for at in at.split_whitespace().filter_map(|at| at.parse::<usize>().ok()) {
                    let tile = wall.tiles()[at].clone();
                    wall.keep(&tile, model, cx);
                }
            }),
            ("select", |at, wall, _, _| wall.select(at.parse().ok(), true)),
            ("words", |words, wall, _, _| wall.change(|options| options.text = ShuffleText::Words(words.into()))),
            ("teach", |_, wall, model, cx| {
                let is_liked = |wall: &ShuffleWall| {
                    let recipe = &wall.one().expect("a picture").recipe;
                    matches!(recipe.shape(), Some(ShapeKind::Pour | ShapeKind::Flame))
                };
                for _ in 0..14 {
                    let verdict = if is_liked(wall) { Verdict::Keep } else { Verdict::NotThis };
                    wall.answer(verdict, model, cx);
                }
            }),
            ("shape", |_, wall, _, _| wall.change(|options| options.shape = Some(ShapeKind::Bubbles))),
            ("options", |_, wall, _, _| {
                wall.change(|options| {
                    (options.shape, options.colors, options.wild) = (Some(ShapeKind::Bubbles), Some(Palette::SPECTRAL.colors), 0.8);
                    options.effects = Some(vec![freshcoat_kit::EffectKind::Reeded]);
                });
            }),
        ];
        for (name, change) in changes {
            let (wall, model) = (wall.clone(), model.clone());
            lab::command(name, cx, move |rest, _, cx| {
                wall(cx).update(cx, |wall, cx| {
                    change(rest, wall, &model, cx);
                    cx.notify();
                })
            });
        }
        let own = model.clone();
        lab::command("into", cx, move |id, _, cx| {
            let id = Some(id.to_owned()).filter(|id| !id.is_empty());
            ShuffleWall::keep_into(&wall(cx), id, &own, cx);
        });
        let own = model.clone();
        lab::command("displays", cx, move |how, _, cx| {
            count.set(how.split_whitespace().next().and_then(|count| count.parse().ok()).unwrap_or(3));
            own.update(cx, |model, cx| {
                model.refresh(cx);
                if model.state().separate != how.ends_with("own") {
                    model.set_separate(how.ends_with("own"), cx);
                }
                model.dismiss_notice(cx);
            });
        });
        let (own, to) = (model.clone(), navigator.clone());
        lab::command("open", cx, move |key, _, cx| {
            let route = Route::from_key(key).unwrap_or(Route::Home);
            to.update(cx, |navigator, cx| {
                navigator.open(Route::Home, cx);
                navigator.open(route, cx);
            });
            own.update(cx, |_, cx| cx.notify());
        });
        let own = model.clone();
        lab::command("photo", cx, move |which, _, cx| {
            own.update(cx, |model, cx| {
                model.photo_in_hand = photo(which, model);
                cx.notify();
            })
        });
        let own = model.clone();
        lab::command("photos", cx, move |count, _, cx| {
            let names = ["Beach", "A walk along the coast in December", "Fog", "Harbour", "Roof", "Tree"];
            let count: usize = count.trim().parse().unwrap_or(6);
            own.update(cx, |model, cx| {
                for at in 0..count {
                    let file = model.folder.root.join(format!("camera/many-{at}.heic"));
                    let samples = Samples::pictures();
                    fixtures::photo_file(model, &samples[(at * 7 + 1) % samples.len()].id, &file).expect("a photo");
                    let stored = freshcoat_render::PhotoFile::import(&file, &model.folder).expect("taken in");
                    model.keep_photo(&PhotoInHand::new(PhotoBase::new(stored), names[at % names.len()]), cx);
                }
                model.dismiss_notice(cx);
            })
        });
        let own = model.clone();
        lab::command("drop", cx, move |_, _, cx| {
            let model = own.read(cx);
            let file = own_photo(model, "walk");
            let folder = model.folder.root.join("drop");
            std::fs::create_dir_all(&folder).expect("a folder");
            std::fs::copy(file, folder.join("walk.heic")).expect("a copy");
        });
        let is_held = Rc::new(RefCell::new(false));
        let (own, held) = (model.clone(), is_held.clone());
        lab::command("hold", cx, move |at, window, cx| {
            let (x, y) = two(at);
            let position = point(px(x), px(y));
            let file = at.find('/').map_or_else(|| own_photo(own.read(cx), "walk"), |from| PathBuf::from(&at[from..]));
            let paths = ExternalPaths(vec![file].into());
            let event = if held.replace(true) { FileDropEvent::Pending { position } } else { FileDropEvent::Entered { position, paths } };
            window.dispatch_event(PlatformInput::FileDrop(event), cx);
        });
        let held = is_held.clone();
        lab::command("leave", cx, move |_, window, cx| {
            held.replace(false);
            window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Exited), cx);
        });
        let held = is_held.clone();
        lab::command("let-go", cx, move |at, window, cx| {
            held.replace(false);
            let (x, y) = two(at);
            window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Submit { position: point(px(x), px(y)) }), cx);
        });
        lab::command("swipe", cx, swipe);
        let lab = page.clone();
        lab::command("film", cx, move |_, _, cx| {
            let open = lab.read(cx).open.last().map(|(_, open)| open.clone());
            if let Some(Open::Shuffle(page)) = open {
                eprintln!("{}", page.update(cx, |page, _| page.report()));
            }
        });
        let own = model.clone();
        lab::command("tell", cx, move |_, _, cx| {
            let (count, bytes) = Images::held(cx);
            let notice = own.read(cx).notice().map(|notice| notice.text.clone());
            println!("held {count} images, {:.1} MB, route {:?}, notice {notice:?}", bytes as f64 / 1e6, navigator.read(cx).current());
        });
        page
    });
}
