//! Escape in the middle of a drag, in a window.

use freshcoat_kit::{EffectKind, Layer, PosterLayout, Recipe, Samples};
use freshcoat_model::{Draft, Navigator, Route, fixtures::Fixture};
use gpui::{AppContext, Entity, Pixels, Point, TestAppContext, VisualTestContext, size};

use super::*;
use crate::{desk, editor::Selection, plan::Plan};

struct Visit<'a> {
    page: Entity<StudioPage>,
    navigator: Entity<Navigator>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Visit<'a> {
    fn new(recipe: Recipe, cx: &'a mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(freshcoat_ui::init);
        freshcoat_render::set_up();
        let (page, cx) = cx.add_window_view(|window, cx| {
            desk::clear(cx);
            let model = Fixture::default().model(cx);
            model.update(cx, |model, _| model.draft = Some(Draft::new(recipe, "Mine")));
            let navigator = cx.new(Navigator::new);
            navigator.update(cx, |navigator, cx| navigator.open(Route::Studio, cx));
            StudioPage::new(model, navigator, window, cx)
        });
        cx.simulate_resize(size(px(1440.0), px(900.0)));
        let navigator = page.read_with(cx, |page, _| page.navigator.clone());
        let mut own = Self { page, navigator, cx };
        own.settle();
        own
    }

    fn draw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }

    /// Long enough for what moves to have come to rest.
    fn settle(&mut self) {
        for _ in 0..8 {
            self.draw();
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        self.draw();
    }

    fn down(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        self.draw();
    }

    fn pull(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        self.draw();
    }

    fn up(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        self.draw();
    }

    fn escape(&mut self) {
        self.cx.simulate_keystrokes("escape");
        self.draw();
    }

    fn recipe(&mut self) -> Recipe {
        self.page.read_with(self.cx, |page, cx| page.editor.read(cx).recipe().clone())
    }

    fn selection(&mut self) -> Selection {
        self.page.read_with(self.cx, |page, cx| page.editor.read(cx).selection())
    }

    /// (undo, redo) have something to do.
    fn steps(&mut self) -> (bool, bool) {
        self.page.read_with(self.cx, |page, cx| (page.editor.read(cx).can_undo(), page.editor.read(cx).can_redo()))
    }

    fn select(&mut self, next: Selection) {
        self.page.update(self.cx, |page, cx| page.select(next, cx));
        self.settle();
    }

    /// The middle of the words, in the window.
    fn words(&mut self) -> Point<Pixels> {
        self.page.update_in(self.cx, |page, window, cx| {
            let stage = page.plan(window, cx).stage;
            let frame = page.editor.read(cx).text().expect("words").frame(stage.size());
            point(px((stage.x + frame.mid_x() * stage.width) as f32), px((stage.y + frame.mid_y() * stage.height) as f32))
        })
    }

    /// The top row of the layers.
    fn row(&self) -> Point<Pixels> {
        at(120.0, Plan::TOP + 62.0 + 28.0)
    }

    fn click(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn undo(&mut self) {
        self.page.update(self.cx, |page, cx| page.editor.act(cx, StudioEditor::undo));
        self.draw();
    }

    /// Where the first thing down the right side is that does this to the picture, at this distance from the window's edge.
    fn find(&mut self, from_edge: f32, does: impl Fn(&Recipe, &Recipe) -> bool) -> Point<Pixels> {
        let before = self.recipe();
        for step in 0..100 {
            let place = at(1440.0 - from_edge, Plan::TOP + 12.0 + 5.0 * step as f32);
            self.click(place);
            let now = self.recipe();
            if now != before {
                self.undo();
                assert!(self.recipe() == before);
            }
            if does(&before, &now) {
                return place;
            }
        }
        panic!("there is nothing that does it");
    }

    /// The left half of the first slider on the right.
    fn slider(&mut self) -> Point<Pixels> {
        let before = self.recipe();
        for step in 0..60 {
            let place = at(1180.0, Plan::TOP + 30.0 + 5.0 * step as f32);
            self.down(place);
            self.pull(place + at(20.0, 0.0));
            self.pull(place + at(40.0, 0.0));
            let has_moved = self.page.read_with(self.cx, |page, cx| page.editor.read(cx).is_moving());
            self.up(place + at(40.0, 0.0));
            if has_moved {
                self.undo();
                assert!(self.recipe() == before);
                self.settle();
                return place;
            }
        }
        panic!("there is no slider");
    }

    /// Takes something at one place, pulls it to another and presses Escape, then moves on and lets the mouse go.
    fn takes_back(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        let (before, selected, steps) = (self.recipe(), self.selection(), self.steps());
        self.down(from);
        self.pull(from + (to - from) * 0.5);
        self.pull(to);
        assert!(self.recipe() != before, "nothing was pulled at {from:?}");
        self.escape();
        assert!(self.recipe() == before && self.selection() == selected && self.steps() == steps);
        self.pull(from + (to - from) * 0.7);
        self.up(to);
        assert!(self.recipe() == before && self.selection() == selected && self.steps() == steps, "the mouse still pulled");
        assert!(self.is_open());
        // The next one counts again.
        self.settle();
        self.down(from);
        self.pull(from + (to - from) * 0.5);
        self.pull(to);
        self.up(to);
        assert!(self.recipe() != before && self.steps().0);
        self.page.update(self.cx, |page, cx| page.editor.act(cx, StudioEditor::undo));
        assert!(self.recipe() == before);
        self.settle();
    }

    fn is_open(&mut self) -> bool {
        self.navigator.read_with(self.cx, |navigator, _| navigator.pages().last().is_some_and(|page| page.route == Route::Studio))
    }
}

fn halo() -> Recipe {
    Samples::pictures()[0].recipe.clone()
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

#[gpui::test]
fn words_go_back_and_the_next_escape_lets_go_of_them(cx: &mut TestAppContext) {
    let words = Layer::text(PosterLayout::Centre.block(None, None));
    let selected = Selection::Layer(words.id);
    let mut visit = Visit::new(halo().with_layers([words]), cx);
    assert_eq!(visit.selection(), selected);
    let middle = visit.words();
    visit.takes_back(middle, middle + at(70.0, 45.0));
    let page = visit.page.clone();
    // Only taken, not moved yet.
    visit.down(middle);
    visit.escape();
    assert_eq!(visit.selection(), selected);
    assert!(page.read_with(visit.cx, |page, _| page.held.is_none()));
    // The mouse is still down, and the key does what it always did.
    visit.escape();
    assert_eq!(visit.selection(), Selection::Base);
    visit.up(middle);
}

#[gpui::test]
fn a_layer_goes_back_to_its_row(cx: &mut TestAppContext) {
    let layers = [EffectKind::Reeded, EffectKind::Swirl, EffectKind::Dots].map(Layer::new);
    let mut visit = Visit::new(halo().with_layers(layers.clone()), cx);
    let place = visit.row();
    visit.select(Selection::Layer(layers[0].id));
    visit.takes_back(place, place + at(0.0, 80.0));
}

#[gpui::test]
fn a_slider_goes_back(cx: &mut TestAppContext) {
    let mut visit = Visit::new(halo().with_layers([Layer::new(EffectKind::Reeded)]), cx);
    let line = visit.slider();
    visit.takes_back(line, line + at(60.0, 0.0));
}

#[gpui::test]
fn a_click_on_a_slider_is_one_step(cx: &mut TestAppContext) {
    let mut visit = Visit::new(halo().with_layers([Layer::new(EffectKind::Reeded)]), cx);
    let before = visit.recipe();
    let place = visit.slider();
    visit.click(place + at(90.0, 0.0));
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(8));
        visit.cx.update(|window, cx| window.simulate_next_frame(cx));
        visit.cx.run_until_parked();
    }
    assert!(visit.recipe() != before && visit.steps() == (true, false));
    visit.undo();
    assert!(visit.recipe() == before && !visit.steps().0);
}

const DIE: f32 = 50.0;
const NUMBER: f32 = 90.0;

#[gpui::test]
fn every_roll_is_a_step_and_none_waits(cx: &mut TestAppContext) {
    let mut visit = Visit::new(halo().with_seed(18.1537), cx);
    visit.select(Selection::Base);
    let before = visit.recipe();
    let place = visit.find(DIE, |before, now| before.seed != now.seed);
    let mut seen = vec![before.seed];
    for _ in 0..10 {
        visit.click(place);
        let now = visit.recipe();
        assert!(Some(&now.seed) != seen.last());
        assert!(Recipe { seed: before.seed, ..now.clone() } == before, "only the pattern");
        seen.push(now.seed);
    }
    for seed in seen.iter().rev().skip(1) {
        visit.undo();
        assert_eq!(visit.recipe().seed, *seed);
    }
    assert!(visit.recipe() == before && !visit.steps().0);

    // As it stands there, it stays what it is, decimals too.
    let number = place + at(DIE - NUMBER, 0.0);
    visit.click(number);
    visit.cx.simulate_keystrokes("enter");
    visit.draw();
    assert!(visit.recipe() == before && !visit.steps().0);
    visit.click(number);
    visit.cx.simulate_input("2740");
    visit.cx.simulate_keystrokes("enter");
    visit.draw();
    assert_eq!(visit.recipe().seed, 27.4);
    visit.undo();
    assert!(visit.recipe() == before && !visit.steps().0);
}

#[gpui::test]
fn a_part_is_thrown_at_once(cx: &mut TestAppContext) {
    let glass = Layer::new(EffectKind::Reeded);
    let mut visit = Visit::new(halo().with_seed(18.1537).with_layers([glass.clone()]), cx);
    visit.select(Selection::Layer(glass.id));
    let before = visit.recipe();
    let place = visit.find(DIE, |before, now| before.layers != now.layers);
    visit.click(place);
    let now = visit.recipe();
    assert!(now.layers[0].values.len() > 1 && now.layers[0].values != glass.values);
    assert!(Recipe { layers: before.layers.clone(), ..now } == before, "nothing else");
    visit.undo();
    assert!(visit.recipe() == before && !visit.steps().0);
}

#[gpui::test]
fn a_nudge_before_the_press_stays(cx: &mut TestAppContext) {
    let mut visit = Visit::new(halo().with_layers([Layer::text(PosterLayout::Centre.block(None, None))]), cx);
    let before = visit.recipe();
    visit.cx.simulate_keystrokes("right right");
    visit.draw();
    let nudged = visit.recipe();
    assert!(nudged != before);
    let middle = visit.words();
    visit.down(middle);
    visit.escape();
    assert!(visit.recipe() == nudged);
    visit.up(middle);
    visit.page.update(visit.cx, |page, cx| page.editor.act(cx, StudioEditor::undo));
    assert!(visit.recipe() == before);
}

#[gpui::test]
fn with_nothing_in_hand_escape_does_what_it_did(cx: &mut TestAppContext) {
    let words = Layer::text(PosterLayout::Centre.block(None, None));
    let mut visit = Visit::new(halo().with_layers([words]), cx);
    visit.escape();
    assert_eq!(visit.selection(), Selection::Base);
}
