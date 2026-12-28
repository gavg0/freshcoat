//! The button in a window: what a click does while it says what.

use std::{cell::Cell, thread::sleep};

use freshcoat_kit::Recipe;
use freshcoat_model::fixtures::{self, Fixture};
use gpui::{Context, Modifiers, Render, TestAppContext, VisualTestContext, point, size};

use super::*;

/// A page that keeps what the button is about, and counts the clicks that got through to it.
struct Page {
    model: Entity<WallpaperModel>,
    recipe: Recipe,
    through: Rc<Cell<usize>>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kept = self.model.read(cx).picture_like(&self.recipe).cloned();
        let (model, recipe, through) = (self.model.clone(), self.recipe.clone(), self.through.clone());
        let button = keep_button("keep", kept.as_ref(), &self.model, cx).on_keep(move |_, cx| {
            model.update(cx, |model, cx| _ = model.keep(&recipe, None, None, cx));
        });
        div().id("page").size_full().flex().items_start().child(button).on_click(move |_, _, _| through.set(through.get() + 1))
    }
}

struct Visit<'a> {
    page: Entity<Page>,
    through: Rc<Cell<usize>>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Visit<'a> {
    fn new(displays: usize, separate: bool, cx: &'a mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(freshcoat_ui::init);
        let through = Rc::new(Cell::new(0));
        let counted = through.clone();
        let (page, cx) = cx.add_window_view(|_, cx| {
            let there = move || fixtures::displays().into_iter().take(displays).collect();
            let model = Fixture { displays: Rc::new(there), has_mac_wallpapers: false, ..Default::default() }.model(cx);
            model.update(cx, |model, cx| {
                if separate {
                    model.set_separate(true, cx);
                }
                model.dismiss_notice(cx);
            });
            cx.observe(&model, |_, _, cx| cx.notify()).detach();
            let recipe = model.pictures_recipe(cx).with_seed(77.0);
            Page { model, recipe, through: counted }
        });
        cx.simulate_resize(size(px(600.0), px(400.0)));
        cx.run_until_parked();
        Self { page, through, cx }
    }

    fn click(&mut self) {
        self.cx.simulate_click(point(px(20.0), px(20.0)), Modifiers::default());
        self.cx.run_until_parked();
        assert_eq!(self.through.get(), 0, "the picture under it heard it");
    }

    /// It is kept, and the click that follows isn't the second one of a double click.
    fn keep(&mut self) {
        self.click();
        assert_eq!(self.says(), "Put it on");
        sleep(TWICE);
    }

    fn says(&mut self) -> &'static str {
        self.page.read_with(self.cx, |page, cx| {
            let model = page.model.read(cx);
            Kept::of(model.picture_like(&page.recipe), model).says()
        })
    }

    /// The displays it is on.
    fn on(&mut self) -> Vec<String> {
        self.page.read_with(self.cx, |page, cx| {
            let model = page.model.read(cx);
            let Some(own) = model.picture_like(&page.recipe) else { return Vec::new() };
            let showing = Showing::Picture(own.id.clone());
            let is_on = |id: &str| model.running(Some(id)).is_some_and(|running| running.showing == showing);
            model.displays().iter().map(|display| display.id.clone()).filter(|id| is_on(id)).collect()
        })
    }
}

trait Any {
    fn pictures_recipe(&self, cx: &App) -> Recipe;
}

impl Any for Entity<WallpaperModel> {
    fn pictures_recipe(&self, cx: &App) -> Recipe {
        self.read(cx).pictures().values().next().expect("a picture").recipe.clone()
    }
}

#[gpui::test]
fn one_click_keeps_and_the_next_one_sets(cx: &mut TestAppContext) {
    for (displays, on) in [(1, vec!["mbp"]), (2, vec!["mbp", "38"])] {
        let mut visit = Visit::new(displays, false, cx);
        assert_eq!(visit.says(), "Keep");
        visit.keep();
        assert!(visit.on().is_empty());
        visit.click();
        assert_eq!((visit.says(), visit.on()), ("On your desktop", on.iter().map(ToString::to_string).collect()));
        // Now it only says so.
        let notice = |visit: &mut Visit| visit.page.read_with(visit.cx, |page, cx| page.model.read(cx).notice().map(|notice| notice.id));
        let before = notice(&mut visit);
        assert!(before.is_some());
        visit.click();
        assert!(visit.says() == "On your desktop" && notice(&mut visit) == before);
    }
}

#[gpui::test]
fn a_double_click_on_keep_sets_nothing(cx: &mut TestAppContext) {
    let mut visit = Visit::new(1, false, cx);
    visit.click();
    visit.click();
    assert_eq!(visit.says(), "Put it on");
}

#[gpui::test]
fn displays_with_their_own_are_asked_for(cx: &mut TestAppContext) {
    let mut visit = Visit::new(2, true, cx);
    visit.keep();
    visit.click();
    assert!(visit.on().is_empty());
    visit.cx.simulate_keystrokes("down down enter");
    visit.cx.run_until_parked();
    assert_eq!((visit.says(), visit.on()), ("On your desktop", vec!["38".to_owned()]));
    // It still opens, for the other one, and for all of them.
    visit.click();
    visit.cx.simulate_keystrokes("down down down enter");
    visit.cx.run_until_parked();
    assert_eq!(visit.on(), ["mbp", "38"]);
    assert!(!visit.page.read_with(visit.cx, |page, cx| page.model.read(cx).state().separate));
}

#[gpui::test]
fn with_one_display_left_there_is_nothing_to_choose(cx: &mut TestAppContext) {
    let mut visit = Visit::new(1, true, cx);
    visit.keep();
    visit.click();
    assert_eq!((visit.says(), visit.on()), ("On your desktop", vec!["mbp".to_owned()]));
}
