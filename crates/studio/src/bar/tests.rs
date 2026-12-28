//! The button in the bar and the offer after keeping, also while the disk takes nothing.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, rc::Rc, thread::sleep, time::Duration};

use freshcoat_kit::{Recipe, Samples, Showing};
use freshcoat_model::{
    Draft, Navigator, Route, WallpaperModel,
    fixtures::{self, Fixture},
};
use gpui::{AppContext, Entity, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point, size};

use super::*;
use crate::editor::Hand;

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

struct Visit<'a> {
    page: Entity<StudioPage>,
    model: Entity<WallpaperModel>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Visit<'a> {
    /// A new picture was just kept, and the offer is there.
    fn new(cx: &'a mut TestAppContext) -> Self {
        let mut own = Self::on(2, false, cx);
        own.page.update(own.cx, |page, cx| page.keep(cx));
        own.wait();
        assert!(own.is_offered());
        own
    }

    /// A new picture nobody kept yet.
    fn on(displays: usize, separate: bool, cx: &'a mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(freshcoat_ui::init);
        freshcoat_render::set_up();
        let (page, cx) = cx.add_window_view(|window, cx| {
            desk::clear(cx);
            let there = move || fixtures::displays().into_iter().take(displays).collect();
            let model = Fixture { displays: Rc::new(there), has_mac_wallpapers: false, ..Default::default() }.model(cx);
            if separate {
                model.update(cx, |model, cx| model.set_separate(true, cx));
            }
            let recipe = Recipe { seed: 99.0, ..Samples::pictures()[0].recipe.clone() };
            model.update(cx, |model, _| model.draft = Some(Draft::new(recipe, "Mine")));
            let navigator = cx.new(Navigator::new);
            navigator.update(cx, |navigator, cx| navigator.open(Route::Studio, cx));
            StudioPage::new(model, navigator, window, cx)
        });
        cx.simulate_resize(size(px(1440.0), px(900.0)));
        let model = page.read_with(cx, |page, _| page.model.clone());
        let mut own = Self { page, model, cx };
        own.wait();
        own
    }

    /// Long enough for what moves to have come to rest, and for a second click to count on its own.
    fn wait(&mut self) {
        for _ in 0..6 {
            self.draw();
            sleep(Duration::from_millis(100));
        }
        self.draw();
    }

    fn draw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }

    fn is_offered(&mut self) -> bool {
        self.page.read_with(self.cx, |page, _| page.offer.is_shown())
    }

    fn click(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
    }

    /// The button in the bar. `beside`: a split one, whose right end is another button.
    fn press(&mut self, beside: bool) {
        self.click(point(px(if beside { 1296.0 } else { 1330.0 }), px(PageFrame::BAR.0 + 23.0)));
        self.draw();
    }

    fn says(&mut self) -> &'static str {
        self.page.read_with(self.cx, |page, cx| Kept::of(page.editor.read(cx), page.model.read(cx)).says())
    }

    /// The displays the picture is on.
    fn shows_on(&mut self) -> Vec<String> {
        self.page.read_with(self.cx, |page, cx| {
            let model = page.model.read(cx);
            let Some(saved) = page.editor.read(cx).saved() else { return Vec::new() };
            let showing = Showing::Picture(saved.id.clone());
            let is_on = |id: &str| model.running(Some(id)).is_some_and(|running| running.showing == showing);
            model.displays().iter().map(|display| display.id.clone()).filter(|id| is_on(id)).collect()
        })
    }

    fn change(&mut self, grain: f32) {
        self.page.update(self.cx, |page, cx| page.editor.act(cx, |editor| editor.change(|recipe| recipe.grain = grain)));
        self.wait();
    }

    fn count(&mut self) -> usize {
        self.model.read_with(self.cx, |model, _| model.pictures().len())
    }

    /// Which collections have the picture.
    fn is_in(&mut self) -> Vec<String> {
        self.model.read_with(self.cx, |model, _| {
            let mine = &model.pictures().values().find(|picture| picture.name == "Mine").expect("it is kept").id;
            let with = model.collections().iter().filter(|own| own.pictures.contains(mine));
            with.map(|own| own.name.clone()).collect()
        })
    }
}

/// The first collection, and "New collection" under the list.
const ROWS: [(f32, f32, bool); 2] = [(1230.0, 158.0, false), (1230.0, 416.0, true)];

#[gpui::test]
fn the_offer_stays_open_until_it_worked(cx: &mut TestAppContext) {
    for (x, y, is_new) in ROWS {
        let mut visit = Visit::new(cx);
        let folder = visit.model.read_with(visit.cx, |model, _| model.folder.collections());
        let full = Full::new(folder);
        visit.click(point(px(x), px(y)));
        let notice = visit.model.read_with(visit.cx, |model, _| model.notice().cloned()).expect("something is said");
        assert!(notice.is_problem && notice.text.contains("couldn't be saved"), "{}", notice.text);
        assert!(visit.is_offered() && visit.is_in().is_empty());
        drop(full);
        visit.click(point(px(x), px(y)));
        assert!(!visit.is_offered());
        let into = visit.is_in();
        assert!(into.len() == 1 && (into[0] == "Mine") == is_new, "{into:?}");
    }
}

#[gpui::test]
fn one_button_keeps_and_then_sets(cx: &mut TestAppContext) {
    for (displays, on) in [(1, vec!["mbp"]), (2, vec!["mbp", "38"])] {
        let mut visit = Visit::on(displays, false, cx);
        assert_eq!(visit.says(), "Keep");
        visit.press(false);
        assert_eq!(visit.says(), "Put it on");
        // The second click of a double click.
        visit.press(false);
        assert!(visit.says() == "Put it on" && visit.is_offered());
        visit.wait();
        // It is there while the offer is open, which stays.
        visit.press(false);
        assert_eq!((visit.says(), visit.shows_on()), ("On your desktop", on.iter().map(ToString::to_string).collect()));
        assert!(visit.is_offered());
        let notice = visit.model.read_with(visit.cx, |model, _| model.notice().map(|notice| notice.id));
        visit.wait();
        visit.press(false);
        assert_eq!(visit.model.read_with(visit.cx, |model, _| model.notice().map(|notice| notice.id)), notice);
    }
}

#[gpui::test]
fn a_changed_picture_is_kept_again_first(cx: &mut TestAppContext) {
    let mut visit = Visit::on(1, false, cx);
    visit.press(false);
    visit.page.update(visit.cx, |page, _| page.offer.show(false));
    visit.change(0.4);
    assert_eq!(visit.says(), "Keep");
    visit.page.update(visit.cx, |page, cx| page.editor.act(cx, crate::editor::StudioEditor::undo));
    assert_eq!(visit.says(), "Put it on");
    visit.change(0.5);
    let count = visit.count();
    visit.press(true);
    assert_eq!((visit.says(), visit.count()), ("Put it on", count));
    visit.wait();
    visit.press(false);
    assert_eq!(visit.says(), "On your desktop");
    // It is on the desktop, and what is changed comes there with Keep.
    visit.change(0.3);
    assert_eq!(visit.says(), "Keep");
    visit.press(true);
    assert_eq!(visit.says(), "On your desktop");
}

#[gpui::test]
fn displays_with_their_own_are_asked_for(cx: &mut TestAppContext) {
    let mut visit = Visit::on(2, true, cx);
    visit.press(false);
    visit.wait();
    visit.press(false);
    assert!(visit.shows_on().is_empty() && !visit.is_offered());
    visit.cx.simulate_keystrokes("down down enter");
    visit.wait();
    assert_eq!((visit.says(), visit.shows_on()), ("On your desktop", vec!["38".to_owned()]));
    visit.press(false);
    visit.cx.simulate_keystrokes("down down down enter");
    visit.wait();
    assert_eq!(visit.shows_on(), ["mbp", "38"]);
}

#[gpui::test]
fn what_was_left_on_is_this_picture(cx: &mut TestAppContext) {
    let mut visit = Visit::on(1, false, cx);
    let recipe = visit.page.read_with(visit.cx, |page, cx| page.editor.read(cx).recipe().clone());
    let start = |visit: &mut Visit| visit.model.update(visit.cx, |model, cx| model.try_on(&recipe, None, cx));
    start(&mut visit);
    visit.model.update(visit.cx, |model, cx| model.end_try_on(cx));
    visit.draw();
    assert_eq!(visit.says(), "Keep");
    start(&mut visit);
    visit.model.update(visit.cx, |model, cx| {
        let made = model.keep(&recipe, Some("Mine"), None, cx);
        assert!(model.put_on(Showing::Picture(made.id), None, cx));
    });
    visit.draw();
    let count = visit.count();
    assert_eq!(visit.says(), "On your desktop");
    visit.page.update(visit.cx, |page, cx| page.keep(cx));
    assert_eq!(visit.count(), count);
}
