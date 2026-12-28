//! What pages draw with, on the fixture library: pictures in every size and state, the page frame, notices, the live view
//! and the crop frame.
//!
//! Commands besides the usual ones: `scene frame|sizes|states|wall|live|crop|column`, `go <route key>`, `back`,
//! `say <text>`, `undo <text>`, `problem <text>`, `alone yes|lost|unknown` (leaves the desktop alone, and whether your
//! own wallpaper can come back), `next` (another picture in the live view), `tune <hue>` (a step of a
//! drag), `sweep <seconds>` (120 such steps a second, and how many were seen how fast), `waits 0|1`, `wash <light>`,
//! `held` (images in memory),
//! `tell` (whether the live view is sharp, where the crop is).

use std::time::Duration;

use freshcoat_desktop::DesktopProblem;
use freshcoat_kit::{Base, PhotoBase, PhotoBaseSource, Recipe, Samples};
use freshcoat_model::{
    Detail, Images, LiveView, Navigator, PageFrame, PhotoPeek, Route, WallpaperModel, crop_frame, fixtures, framed, page_frame, photo_part,
    picture, side,
};
use freshcoat_ui::{FADE, Follow, Icon, button, lab, page, panel, poster, sans, scroller, text};
use gpui::{AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div, px};

struct Lab {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    live: Entity<LiveView>,
    peek: Option<PhotoPeek>,
    photo: Option<PhotoBase>,
    scene: String,
    at: usize,
    waits: Follow,
    light: f32,
}

fn recipe(at: usize) -> Recipe {
    let all = Samples::pictures();
    all[at % all.len()].recipe.clone()
}

/// A recipe on a photo that isn't there.
fn lost() -> Recipe {
    Recipe { base: Base::Photo(PhotoBase::new(PhotoBaseSource::File("nowhere.heic".into()))), ..recipe(0) }
}

impl Lab {
    fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        cx.observe(&navigator, |_, _, cx| cx.notify()).detach();
        let live = cx.new(|cx| LiveView::for_library(&model, cx));
        live.update(cx, |live, cx| live.show(&recipe(0), true, cx));
        Self { model, navigator, live, peek: None, photo: None, scene: "frame".into(), at: 0, waits: Follow::new(0.0, FADE), light: 1.0 }
    }

    fn take_photo(&mut self, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let file = model.folder.root.join("camera/walk.heic");
        fixtures::photo_file(model, &Samples::pictures()[3].id, &file).expect("a photo");
        let stored = freshcoat_render::PhotoFile::import(&file, &model.folder).expect("taken in");
        let photo = PhotoBase { zoom: 1.4, ..PhotoBase::new(stored) };
        let peek = PhotoPeek::load(&self.model, &photo, 1100, cx);
        self.photo = Some(photo);
        cx.spawn(async move |this, cx| {
            let peek = peek.await;
            this.update(cx, |this, cx| {
                this.peek = peek;
                cx.notify();
            })
        })
        .detach();
    }

    fn sizes(&self) -> AnyElement {
        let tile = |at: usize, width: f32, detail: Detail| {
            let height = width / 1.547;
            let name = format!("{} · {width:.0}", Samples::pictures()[at].name);
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().w(px(width)).h(px(height)).child(framed(
                    picture(("size", at), &self.model, recipe(at), detail),
                    12.0,
                    f32::from(at == 2),
                )))
                .child(sans(text::META).child(name))
        };
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .gap(px(20.0))
            .child(tile(0, 96.0, Detail::Small))
            .child(tile(1, 170.0, Detail::Small))
            .child(tile(2, 260.0, Detail::Small))
            .child(tile(3, 420.0, Detail::Medium))
            .child(tile(4, 820.0, Detail::Large))
            .into_any_element()
    }

    fn states(&mut self, window: &Window) -> AnyElement {
        let waits = self.waits.now(window);
        let tile = |name: &'static str, width: f32, recipe: Option<Recipe>, waits: f32| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().w(px(width)).h(px(width / 1.547)).child(framed(
                    picture(name, &self.model, recipe, Detail::Medium).waits(waits),
                    12.0,
                    0.0,
                )))
                .child(sans(text::META).child(name))
        };
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .gap(px(20.0))
            .child(tile("there", 300.0, Some(recipe(self.at)), 0.0))
            .child(tile("waits for light mode", 300.0, Some(recipe(self.at)), waits))
            .child(tile("empty", 300.0, None, 0.0))
            .child(tile("photo missing", 300.0, Some(lost()), 0.0))
            .child(tile("missing, small", 150.0, Some(lost()), 0.0))
            .child(tile("missing, tiny", 80.0, Some(lost()), 0.0))
            .into_any_element()
    }

    fn wall(&self) -> AnyElement {
        let model = self.model.clone();
        let count = Samples::pictures().len();
        let rows = count.div_ceil(4);
        scroller("wall")
            .size_full()
            .gap(14.0)
            .items(rows, move |row| {
                let model = model.clone();
                div().flex().gap(px(14.0)).children((row * 4..(row * 4 + 4).min(count)).map(move |at| {
                    let tile = div().relative().w(px(320.0)).h(px(207.0));
                    tile.child(framed(picture(("wall", at), &model, recipe(at), Detail::Medium), 12.0, 0.0))
                }))
            })
            .into_any_element()
    }

    fn crop(&self, cx: &Context<Self>) -> AnyElement {
        let Some(photo) = &self.photo else { return div().into_any_element() };
        let model = self.model.read(cx);
        let (own, main) = (cx.weak_entity(), model.main_display());
        let frame = crop_frame("crop", &self.model, photo, self.peek.as_ref(), &main, (720.0, 520.0))
            .on_move(move |x, y, _, cx| {
                own.update(cx, |own, cx| {
                    if let Some(photo) = &mut own.photo {
                        (photo.focus_x, photo.focus_y) = (x, y);
                    }
                    cx.notify();
                })
                .ok();
            })
            .on_done(|_, _| println!("done"));
        let parts = self.peek.as_ref().map(|peek| {
            div().flex().flex_col().gap(px(14.0)).children(model.displays().iter().map(|display| {
                let part = photo.crop(peek.aspect(), display.size.aspect() as f32);
                div().w(px(216.0)).h(px(216.0 / display.size.aspect() as f32)).child(photo_part(peek, part, 8.0))
            }))
        });
        div().flex().gap(px(20.0)).child(frame).children(parts).into_any_element()
    }
}

impl Render for Lab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let route = self.navigator.read(cx).current().clone();
        let title = route.title(self.model.read(cx));
        let body = match self.scene.as_str() {
            "sizes" => self.sizes(),
            "states" => self.states(window),
            "wall" => self.wall(),
            "crop" => self.crop(cx),
            _ => div().into_any_element(),
        };
        let mut frame = page_frame(&self.model, &self.navigator, cx).light(self.light);
        if self.scene == "column" {
            frame = frame.notice_column(80.0, 48.0, 460.0);
            frame = frame.child(div().absolute().left(px(48.0)).bottom(px(20.0)).child(panel().w(px(460.0)).h(px(60.0))));
        }
        if self.scene == "live" {
            frame = frame.wash(None).child(self.live.clone());
        } else {
            let top = div().size_full().px(px(side(window))).pt(px(PageFrame::TOP)).pb(px(28.0)).flex().flex_col().gap(px(28.0));
            frame = frame.child(top.child(poster(title, 74.0, 118.0)).child(div().flex_1().min_h_0().child(body)));
        }
        page().child(
            frame
                .action(button("shuffle", "Shuffle").icon(Icon::Shuffle).on_click(|_, _, _| ()))
                .action(button("new", "New collection").main().icon(Icon::Plus).on_click(|_, _, _| ())),
        )
    }
}

fn main() {
    lab::run("freshcoat-model", (1440.0, 900.0), |_, cx| {
        freshcoat_model::init(cx);
        let fixture = fixtures::Fixture::default();
        let model = fixture.model(cx);
        let navigator = cx.new(Navigator::new);
        let page = cx.new(|cx| Lab::new(model.clone(), navigator.clone(), cx));
        let own = page.clone();
        lab::command("scene", cx, move |scene, _, cx| {
            own.update(cx, |own, cx| {
                own.scene = scene.into();
                if scene == "crop" && own.photo.is_none() {
                    own.take_photo(cx);
                }
                cx.notify();
            })
        });
        let to = navigator.clone();
        lab::command("go", cx, move |key, _, cx| {
            if let Some(route) = Route::from_key(key) {
                to.update(cx, |navigator, cx| navigator.open(route, cx));
            }
        });
        lab::command("back", cx, move |_, _, cx| navigator.update(cx, |navigator, cx| navigator.back(cx)));
        let own = model.clone();
        lab::command("say", cx, move |text, _, cx| own.update(cx, |model, cx| model.show(text.to_owned(), cx)));
        let own = model.clone();
        lab::command("undo", cx, move |text, _, cx| {
            own.update(cx, |model, cx| model.show_with(text.to_owned(), "Undo", cx, |model, cx| model.show("Undone.", cx)))
        });
        let own = model.clone();
        lab::command("problem", cx, move |text, _, cx| own.update(cx, |model, cx| model.show_problem(text.to_owned(), cx)));
        let (own, driver) = (model.clone(), fixture.driver.clone());
        lab::command("alone", cx, move |mine, _, cx| {
            let lost = Some(DesktopProblem::MovingLandscape);
            *driver.own_wallpapers.borrow_mut() = match mine {
                "yes" => vec![("mbp".into(), None), ("38".into(), lost)],
                "lost" => vec![("mbp".into(), lost)],
                _ => Vec::new(),
            };
            own.update(cx, |model, cx| model.stop(cx));
        });
        let own = page.clone();
        lab::command("next", cx, move |_, _, cx| {
            own.update(cx, |own, cx| {
                own.at += 1;
                let next = recipe(own.at);
                own.live.update(cx, |live, cx| live.show(&next, true, cx));
                cx.notify();
            })
        });
        let own = page.clone();
        lab::command("tune", cx, move |zoom, _, cx| {
            own.update(cx, |own, cx| {
                let mut next = recipe(own.at);
                next.grain = zoom.parse().unwrap_or(0.0);
                own.live.update(cx, |live, cx| live.show(&next, false, cx));
            })
        });
        let own = page.read(cx).live.clone();
        lab::command("sweep", cx, move |seconds, _, cx| {
            let (live, steps) = (own.clone(), (seconds.parse().unwrap_or(1.0) * 120.0) as usize);
            cx.spawn(async move |cx| {
                let base = cx.update(|cx| live.read(cx).recipe().cloned()).unwrap_or_else(|| recipe(0));
                for step in 0..steps {
                    let next = Recipe { grain: step as f32 / steps as f32, ..base.clone() };
                    live.update(cx, |live, cx| live.show(&next, false, cx));
                    cx.background_executor().timer(Duration::from_micros(8333)).await;
                }
                let mut took: Vec<f64> = live.update(cx, |live, _| live.take_delays()).iter().map(Duration::as_secs_f64).collect();
                took.sort_by(f64::total_cmp);
                let at = |share: f64| took.get((took.len() as f64 * share) as usize).map_or(0.0, |took| took * 1000.0);
                println!("sweep of {steps} steps: {} drafts seen, median {:.1} ms, 95 % {:.1} ms", took.len(), at(0.5), at(0.95));
            })
            .detach();
        });
        let own = page.clone();
        lab::command("waits", cx, move |much, _, cx| {
            own.update(cx, |own, cx| {
                own.waits.to(much.parse().unwrap_or(0.0));
                cx.notify();
            })
        });
        let own = page.clone();
        lab::command("wash", cx, move |light, _, cx| {
            own.update(cx, |own, cx| {
                own.light = light.parse().unwrap_or(1.0);
                cx.notify();
            })
        });
        let own = page.clone();
        lab::command("tell", cx, move |_, window, cx| {
            let own = own.read(cx);
            let live = own.live.read(cx);
            let focus = own.photo.as_ref().map(|photo| (photo.focus_x, photo.focus_y));
            println!("window {:?}, live sharp {} problem {:?}, crop {focus:?}", window.viewport_size(), live.is_sharp(), live.problem());
        });
        lab::command("held", cx, move |_, _, cx| {
            let (count, bytes) = Images::held(cx);
            println!("held {count} images, {:.1} MB", bytes as f64 / 1e6);
        });
        page
    });
}
