//! A wall as Home hangs it, in gpui's own windows and clock.

use std::{path::PathBuf, rc::Rc, thread::sleep, time::Duration};

use freshcoat_kit::{Mode, PictureID, Rect, Showing, Size};
use freshcoat_model::{Navigator, RecordingDriver, WallpaperModel, fixtures::Fixture};
use gpui::{
    AppContext, Context, Entity, IntoElement, Modifiers, MouseButton, ParentElement, Pixels, Point, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, point, px, size,
};

use crate::{Bands, Face, Sight, Wall};

const WIDE: f32 = 1440.0;
const HIGH: f32 = 3000.0;

struct Page(Entity<Wall>);

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = Size::new(WIDE.into(), HIGH.into());
        self.0.update(cx, |wall, cx| {
            let (covers, items) = (wall.shelf.covers(&wall.memory.filter), wall.shelf.items(&wall.memory.filter));
            wall.hang(Rc::new(Bands::new(WIDE.into()).hang(covers, items)));
            let pieces = wall.pieces(Sight { at: (0.0, 0.0), window: room, covered: 0.0 }, window, cx);
            div().relative().size_full().children(pieces).children(wall.large(room, window, cx)).children(wall.bar(room, window, cx))
        })
    }
}

pub struct Desk<'a> {
    pub model: Entity<WallpaperModel>,
    pub wall: Entity<Wall>,
    pub driver: Rc<RecordingDriver>,
    pub cx: &'a mut VisualTestContext,
}

impl<'a> Desk<'a> {
    pub fn new(cx: &'a mut TestAppContext) -> Self {
        // Pictures are drawn on threads of their own, which gpui's clock for tests doesn't know.
        cx.executor().allow_parking();
        let fixture = Fixture { has_mac_wallpapers: false, showing: None, ..Default::default() };
        let driver = fixture.driver.clone();
        let (model, navigator) = cx.update(|cx| {
            freshcoat_ui::init(cx);
            freshcoat_model::init(cx);
            (fixture.model(cx), cx.new(Navigator::new))
        });
        let own = model.clone();
        let (page, cx) = cx.add_window_view(move |_, cx| {
            let wall = cx.new(|cx| Wall::new(Face::Home, &own, &navigator, &cx.focus_handle(), cx));
            cx.observe(&wall, |_, _, cx| cx.notify()).detach();
            Page(wall)
        });
        let wall = page.read_with(cx, |page, _| page.0.clone());
        cx.simulate_resize(size(px(WIDE), px(HIGH)));
        let mut desk = Self { model, wall, driver, cx };
        desk.passes(400);
        desk
    }

    pub fn passes(&mut self, millis: u64) {
        for _ in 0..millis.div_ceil(16) {
            self.cx.update(|window, _| window.refresh());
            self.cx.executor().advance_clock(Duration::from_millis(16));
            self.cx.run_until_parked();
            // The springs go by the clock on the wall.
            sleep(Duration::from_millis(16));
        }
    }

    pub fn go<T>(&mut self, f: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> T) -> T {
        let did = self.model.update(self.cx, f);
        self.cx.run_until_parked();
        did
    }

    pub fn wall<T>(&mut self, f: impl FnOnce(&mut Wall, &mut Context<Wall>) -> T) -> T {
        let did = self.wall.update(self.cx, f);
        self.cx.run_until_parked();
        did
    }

    /// Three collections of its own, first on the wall and in this order.
    pub fn collections(&mut self) -> [String; 3] {
        let made = self.go(|model, cx| {
            let all: Vec<PictureID> = model.pictures().keys().take(9).cloned().collect();
            let make = |at: usize| model.new_collection(["A", "B", "C"][at], all[at * 3..][..3].to_vec(), Mode::Interval, cx).id;
            let made: Vec<String> = (0..3).map(make).collect();
            for one in made.iter().rev() {
                let first = model.collections_in_order()[0].id.clone();
                if first != *one {
                    model.arrange_collection(one, Some(&first), cx);
                }
            }
            model.dismiss_notice(cx);
            made.try_into().expect("three")
        });
        self.passes(900);
        made
    }

    pub fn names(&mut self) -> Vec<String> {
        self.go(|model, _| model.collections_in_order().iter().take(3).map(|one| one.name.clone()).collect())
    }

    pub fn place(&mut self, of: &Showing) -> Rect {
        self.wall(|wall, _| wall.place_in_window(of)).expect("it hangs there")
    }

    fn spot(&mut self, of: &Showing, (x, y): (f64, f64)) -> Point<Pixels> {
        let place = self.place(of);
        point(px((place.x + place.width * x) as f32), px((place.y + place.height * y) as f32))
    }

    /// Takes hold of it and holds it over a part of the other, where it rests.
    pub fn holds(&mut self, one: &Showing, over: &Showing, part: (f64, f64)) {
        let (from, to) = (self.spot(one, (0.5, 0.5)), self.spot(over, part));
        self.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        for step in 1..=5 {
            let at = from + (to - from) * (step as f32 / 5.0);
            self.cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        }
        self.passes(250);
        self.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        self.passes(250);
    }

    pub fn lets_go(&mut self, over: &Showing, part: (f64, f64)) {
        let at = self.spot(over, part);
        self.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        self.passes(400);
    }

    pub fn is_dragging(&mut self) -> bool {
        self.cx.update(|_, cx| cx.has_active_drag())
    }

    /// A photo from this Mac as a picture of the library, and the file that is its photo there.
    pub fn photo(&mut self, starter: &str) -> (PictureID, PathBuf) {
        let file = self.file(starter);
        let brought = self.go(|model, cx| model.bring_in(vec![file], cx));
        let photos = self.waits(brought);
        self.go(|model, cx| {
            let picture = model.keep_photo(&photos[0], cx);
            let source = &picture.recipe.photo().expect("a photo").source;
            let file = freshcoat_render::PhotoSource::file(&*model.cache().shelf, source).expect("its file");
            (picture.id, file)
        })
    }

    pub fn file(&mut self, starter: &str) -> PathBuf {
        self.go(|model, _| {
            let file = model.folder.root.join("drop").join(format!("{starter}.jpg"));
            freshcoat_model::fixtures::photo_file(model, starter, &file).expect("a photo");
            file
        })
    }

    pub fn waits<T: 'static>(&mut self, task: gpui::Task<T>) -> T {
        let done = Rc::new(std::cell::RefCell::new(None));
        let own = done.clone();
        self.cx.update(|_, cx| cx.spawn(async move |_| *own.borrow_mut() = Some(task.await)).detach());
        for _ in 0..1500 {
            self.cx.run_until_parked();
            if let Some(done) = done.borrow_mut().take() {
                return done;
            }
            sleep(Duration::from_millis(4));
        }
        panic!("it never came");
    }
}

impl Drop for Desk<'_> {
    fn drop(&mut self) {
        let root = self.model.read_with(self.cx, |model, _| model.folder.root.clone());
        std::fs::remove_dir_all(root).ok();
    }
}
