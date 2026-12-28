//! Pictures let go on a page in a window, with a disk that takes nothing.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, time::Duration};

use freshcoat_kit::{Mode, PictureSlot, Samples, Showing, WallpaperCollection};
use freshcoat_model::{Navigator, Route, WallpaperModel, fixtures::Fixture};
use gpui::{AppContext, Entity, MouseDownEvent, TestAppContext, VisualTestContext, px, size};

use super::*;

pub(crate) const GLASS: &str = "starter-glass-works";
pub(crate) const HALO: &str = "starter-slow-halo";

/// Until it is dropped, nothing can be written there.
struct Full(PathBuf);

impl Full {
    fn new(folder: PathBuf) -> Self {
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        Self(folder)
    }
}

impl Drop for Full {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755)).ok();
    }
}

pub(crate) struct Visit<'a> {
    pub page: Entity<StagePage>,
    pub model: Entity<WallpaperModel>,
    pub navigator: Entity<Navigator>,
    id: String,
    pub cx: &'a mut VisualTestContext,
}

impl<'a> Visit<'a> {
    pub fn new(id: &str, cx: &'a mut TestAppContext) -> Self {
        Self::made(|_, _| id.to_owned(), cx)
    }

    /// A new collection with so many of the pictures that come with the app.
    pub fn filled(count: usize, mode: Mode, cx: &'a mut TestAppContext) -> Self {
        let ids: Vec<PictureID> = Samples::pictures().iter().take(count).map(|picture| picture.id.clone()).collect();
        assert_eq!(ids.len(), count);
        Self::made(move |model, cx| model.new_collection("Evening walk", ids, mode, cx).id, cx)
    }

    fn made(id: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> String, cx: &'a mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(freshcoat_ui::init);
        freshcoat_render::set_up();
        let (page, cx) = cx.add_window_view(|window, cx| {
            let model = Fixture { has_mac_wallpapers: false, ..Default::default() }.model(cx);
            let id = model.update(cx, |model, cx| {
                model.page_opened(cx);
                id(model, cx)
            });
            let navigator = cx.new(Navigator::new);
            navigator.update(cx, |navigator, cx| navigator.open(Route::Collection(id.clone()), cx));
            StagePage::new(model, navigator, id, window, cx)
        });
        cx.simulate_resize(size(px(1440.0), px(900.0)));
        let (model, navigator, id) = page.read_with(cx, |page, _| (page.model.clone(), page.navigator.clone(), page.id.clone()));
        let mut own = Self { page, model, navigator, id, cx };
        own.draw();
        own
    }

    pub fn draw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }

    pub fn stored(&mut self) -> WallpaperCollection {
        self.model.read_with(self.cx, |model, _| model.collection(&self.id).cloned()).expect("the collection")
    }

    /// Until everything that moves has arrived.
    pub fn rest(&mut self) {
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(40));
            self.draw();
        }
    }

    pub fn wait(&mut self, millis: u64) {
        self.cx.executor().advance_clock(Duration::from_millis(millis));
        self.draw();
    }

    pub fn point(&mut self, at: Point<Pixels>) {
        self.cx.simulate_event(MouseMoveEvent { position: at, pressed_button: None, modifiers: Modifiers::default() });
        self.draw();
    }

    /// The first or the second click of a row.
    pub fn click(&mut self, at: Point<Pixels>, click_count: usize, modifiers: Modifiers) {
        self.point(at);
        let button = MouseButton::Left;
        self.cx.simulate_event(MouseDownEvent { button, position: at, modifiers, click_count, first_mouse: false });
        self.cx.simulate_event(MouseUpEvent { button, position: at, modifiers, click_count });
        self.draw();
    }

    pub fn key(&mut self, key: &str) {
        self.cx.simulate_keystrokes(key);
        self.draw();
    }

    /// What the window shows.
    pub fn shown(&mut self) -> PictureSlot {
        self.page.read_with(self.cx, |page, cx| page.on_stage(&page.scene().unwrap(), cx)).expect("a picture")
    }

    /// What the desktop shows of this collection.
    pub fn up(&mut self) -> Option<PictureSlot> {
        let stored = self.stored();
        self.model.read_with(self.cx, |model, _| model.shown(&stored)).map(|now| now.slot)
    }

    pub fn put_on(&mut self) {
        let showing = Showing::Collection(self.id.clone());
        assert!(self.model.update(self.cx, |model, cx| model.put_on(showing, None, cx)));
        self.draw();
    }

    pub fn notice(&mut self) -> String {
        self.model.read_with(self.cx, |model, _| model.notice().map(|notice| notice.text.to_string())).unwrap_or_default()
    }

    /// The line under the name.
    pub fn line(&mut self) -> String {
        self.page.read_with(self.cx, |page, cx| page.line(&page.scene().unwrap(), cx).text.to_string())
    }

    fn full(&mut self, pictures: bool) -> Full {
        let folder = self.model.read_with(self.cx, |model, _| model.folder.clone());
        Full::new(if pictures { folder.pictures() } else { folder.collections() })
    }

    /// Takes `what` and lets it go at `to`. Answers where it flies then.
    pub fn drag(&mut self, what: Held, to: Point<Pixels>) -> &'static str {
        let from = gpui::point(px(700.0), px(500.0));
        self.page.update(self.cx, |page, cx| {
            page.hold(Hold::new(what, from, [650.0, 470.0, 100.0, 60.0]), cx);
            page.moved(to, cx);
        });
        self.draw();
        self.page.update_in(self.cx, |page, window, cx| {
            page.let_go(window, cx);
            match page.lift.as_ref().map(|lift| &lift.goal) {
                Some(Goal::Slot(_)) => "slot",
                Some(Goal::Back(_)) => "back",
                Some(Goal::Away) => "away",
                _ => "hand",
            }
        })
    }

    pub fn row(&mut self, slot: usize) -> Point<Pixels> {
        let (page, id) = (self.page.clone(), self.stored().pictures[slot].clone());
        page.read_with(self.cx, |page, _| {
            let [left, top, wide, high] = page.tiles.place(&id, &page.scene().unwrap()).expect("a tile");
            gpui::point(px(left + wide / 2.0), px(top + high / 2.0))
        })
    }

    fn assert_problem(&mut self) {
        let notice = self.model.read_with(self.cx, |model, _| model.notice().cloned()).expect("something is said");
        assert!(notice.is_problem && notice.text.contains("couldn't be saved"), "{}", notice.text);
    }

    /// Whether the row has a tile for it right now, before the next frame.
    fn has_tile(&mut self, id: &PictureID) -> bool {
        self.page.read_with(self.cx, |page, _| page.tiles.place(id, &page.scene().unwrap()).is_some())
    }
}

fn from_mac() -> Held {
    Held::Library { item: RingItem::Mac("Big Sur".into()), face: Face::Empty, is_here: true }
}

#[gpui::test]
fn a_tile_goes_back_when_its_new_place_couldnt_be_saved(cx: &mut TestAppContext) {
    let mut visit = Visit::new(GLASS, cx);
    let (before, first, end) = (visit.stored(), visit.stored().pictures[0].clone(), visit.row(2));
    let was = visit.row(0);
    let full = visit.full(false);
    assert_eq!(visit.drag(Held::Tile(first.clone()), end), "slot");
    assert_eq!(visit.row(0), was, "not at the place it didn't get");
    visit.assert_problem();
    assert_eq!(visit.stored(), before);
    drop(full);
    assert_eq!(visit.drag(Held::Tile(first.clone()), end), "slot");
    assert_eq!(visit.stored().pictures[2], first);
}

#[gpui::test]
fn a_tile_that_couldnt_be_taken_out_comes_back(cx: &mut TestAppContext) {
    let mut visit = Visit::new(GLASS, cx);
    let (before, first, outside) = (visit.stored(), visit.stored().pictures[0].clone(), gpui::point(px(700.0), px(300.0)));
    let full = visit.full(false);
    assert_eq!(visit.drag(Held::Tile(first.clone()), outside), "slot");
    assert!(visit.has_tile(&first));
    visit.assert_problem();
    assert_eq!(visit.stored(), before);
    drop(full);
    assert_eq!(visit.drag(Held::Tile(first.clone()), outside), "away");
    assert!(!visit.stored().pictures.contains(&first));
}

#[gpui::test]
fn what_couldnt_be_kept_becomes_no_tile(cx: &mut TestAppContext) {
    for pictures in [true, false] {
        let mut visit = Visit::new(GLASS, cx);
        let (before, place) = (visit.stored(), visit.row(1));
        let full = visit.full(pictures);
        assert_eq!(visit.drag(from_mac(), place), "back");
        visit.assert_problem();
        assert_eq!(visit.stored(), before);
        drop(full);
        assert_eq!(visit.drag(from_mac(), place), "slot");
        assert_eq!(visit.stored().pictures.len(), before.pictures.len() + 1);
    }
}

#[gpui::test]
fn a_light_that_couldnt_be_changed_sends_it_back(cx: &mut TestAppContext) {
    for pictures in [true, false] {
        let mut visit = Visit::new(HALO, cx);
        let before = visit.stored();
        assert_eq!(before.mode, Mode::Sun);
        let place = gpui::point(px(720.0), px(800.0));
        let full = visit.full(pictures);
        assert_eq!(visit.drag(from_mac(), place), "back");
        visit.assert_problem();
        assert_eq!(visit.stored(), before);
        drop(full);
        assert_eq!(visit.drag(from_mac(), place), "away");
        assert_ne!(visit.stored().sun, before.sun);
    }
}

#[gpui::test]
fn the_page_stays_when_its_collection_couldnt_be_deleted(cx: &mut TestAppContext) {
    let mut visit = Visit::new(GLASS, cx);
    let full = visit.full(false);
    let route = |visit: &mut Visit| visit.navigator.read_with(visit.cx, |navigator, _| navigator.current().clone());
    visit.page.update(visit.cx, |page, cx| page.delete(cx));
    visit.assert_problem();
    assert_eq!(route(&mut visit), Route::Collection(GLASS.into()));
    visit.page.update(visit.cx, |page, cx| page.duplicate(cx));
    assert_eq!(route(&mut visit), Route::Collection(GLASS.into()));
    drop(full);
    visit.page.update(visit.cx, |page, cx| page.delete(cx));
    assert_eq!(route(&mut visit), Route::Home);
}
