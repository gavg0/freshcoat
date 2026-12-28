use freshcoat_kit::EffectKind;
use freshcoat_model::fixtures::Fixture;
use gpui::{AppContext, IntoElement, ParentElement, Render, Styled, TestAppContext, VisualTestContext, div, point, px, size};

use super::*;
use crate::scenes::starter;

const FRAME: f32 = 1.0 / 60.0;

struct Bench(Entity<Yours>, Entity<WallpaperModel>);

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

type Own<'a> = (Entity<Yours>, Entity<Mine>, Entity<WallpaperModel>, &'a mut VisualTestContext);

/// With a picture that was kept, if that is said.
fn yours(kept: Option<Arc<Recipe>>, cx: &mut TestAppContext) -> Own<'_> {
    cx.executor().allow_parking();
    cx.update(|cx| {
        freshcoat_ui::init(cx);
        freshcoat_model::init(cx);
    });
    let (bench, cx) = cx.add_window_view(|window, cx| {
        let model = Fixture { has_mac_wallpapers: false, ..Fixture::default() }.model(cx);
        let mine = cx.new(|_| Mine::new(model.clone()));
        if let Some(kept) = kept {
            mine.update(cx, |mine, cx| assert!(mine.keep(&kept, cx)));
        }
        Bench(cx.new(|cx| Yours::new(model.clone(), mine, window, cx)), model)
    });
    let (own, model) = bench.read_with(cx, |bench, _| (bench.0.clone(), bench.1.clone()));
    let mine = own.read_with(cx, |own, _| own.mine.clone());
    (own, mine, model, cx)
}

fn frames(own: &Entity<Yours>, seconds: f32, cx: &mut VisualTestContext) {
    let tick = Tick { dt: FRAME, view: size(px(1440.0), px(900.0)), off: 0.0, is_told: true, is_on: true, is_leaving: false };
    for _ in 0..(seconds / FRAME).ceil() as usize {
        own.update_in(cx, |own, window, cx| _ = own.step(&tick, window, cx));
    }
}

fn drag(own: &Entity<Yours>, from: [f32; 2], to: [f32; 2], cx: &mut VisualTestContext) {
    let at = |of: [f32; 2]| point(px(of[0]), px(of[1]));
    own.update(cx, |own, cx| {
        own.grabbed(Grab::Down(at(from)), cx);
        own.grabbed(Grab::Move(at(to)), cx);
    });
    frames(own, 0.1, cx);
    own.update(cx, |own, cx| own.grabbed(Grab::Up(at(to)), cx));
}

fn has_glass(recipe: &Recipe) -> bool {
    recipe.layers.iter().any(|layer| layer.kind == EffectKind::Reeded)
}

const SCALE: Scale = Scale { width: 1440.0, height: 900.0, unit: 1.0 };

fn pour() -> Arc<Recipe> {
    Arc::new(Recipe { seed: 77.0, ..(*starter("starter-ember-pour").expect("a starter")).clone() })
}

#[gpui::test]
fn it_shows_itself_once_and_leaves_the_picture_as_it_was(cx: &mut TestAppContext) {
    let (own, mine, _, cx) = yours(Some(pour()), cx);
    frames(&own, 1.6, cx);
    own.read_with(cx, |own, _| assert!((own.edge() - SWAYS).abs() < 0.02));
    frames(&own, 3.0, cx);
    own.read_with(cx, |own, _| assert!(own.edge() == BEGINS && own.soak.is_some()));
    frames(&own, 8.0, cx);
    own.read_with(cx, |own, cx| {
        assert!(own.chosen == OWN && own.falls.is_empty() && own.soak.is_none() && own.waits.1 == ITSELF.len());
        assert_eq!(mine.read(cx).now(), pour());
    });
}

#[gpui::test]
fn what_is_made_of_it_takes_its_place_in_the_library_once(cx: &mut TestAppContext) {
    let (own, mine, model, cx) = yours(Some(pour()), cx);
    let count = |cx: &mut VisualTestContext| model.read_with(cx, |model, _| model.pictures().len());
    let before = count(cx);
    frames(&own, 0.3, cx);
    drag(&own, [792.0, 500.0], [300.0, 520.0], cx);
    drag(&own, view::home(4, SCALE), [600.0, 400.0], cx);
    // The next step has it at once, the library when this one is over.
    let made = mine.read_with(cx, |mine, _| mine.now());
    assert!(!has_glass(&made) && made.colors == own.read_with(cx, |own, _| own.look.picture(4, false).colors));
    assert!(model.read_with(cx, |model, _| model.picture_like(&made).is_none()));
    frames(&own, 4.0, cx);
    own.read_with(cx, |own, _| assert!(own.chosen == 4 && own.falls.is_empty() && own.soak.is_none()));
    for _ in 0..2 {
        own.update(cx, |own, cx| own.leave(cx));
        assert!(model.read_with(cx, |model, _| model.picture_like(&made).is_some() && model.picture_like(&pour()).is_none()));
        assert_eq!(count(cx), before);
    }
    own.update_in(cx, |own, window, cx| own.enter(true, window, cx));
    own.read_with(cx, |own, _| assert!(own.chosen == 4 && own.glass < 0.3));
}

#[gpui::test]
fn a_drop_that_is_brought_back_changes_nothing(cx: &mut TestAppContext) {
    let (own, mine, _, cx) = yours(None, cx);
    let first = mine.read_with(cx, |mine, _| mine.now());
    frames(&own, 0.3, cx);
    let home = view::home(1, SCALE);
    own.update(cx, |own, cx| {
        own.grabbed(Grab::Down(point(px(home[0]), px(home[1]))), cx);
        own.grabbed(Grab::Move(point(px(700.0), px(400.0))), cx);
    });
    frames(&own, 0.5, cx);
    own.update(cx, |own, cx| {
        assert!(own.soak.as_ref().is_some_and(|soak| soak.done() > 0.1 && !soak.has_fallen()));
        own.grabbed(Grab::Move(point(px(home[0] + 4.0), px(home[1] + 9.0))), cx);
        own.grabbed(Grab::Up(point(px(home[0]), px(home[1]))), cx);
    });
    frames(&own, 2.0, cx);
    own.read_with(cx, |own, cx| {
        assert!(own.picked.is_none() && own.soak.is_none() && own.falls.is_empty() && own.rail[1].there.at() == 1.0);
        assert_eq!(mine.read(cx).now(), first);
    });
}

#[gpui::test]
fn many_drops_one_after_the_other_end_with_the_last(cx: &mut TestAppContext) {
    let (own, mine, _, cx) = yours(None, cx);
    frames(&own, 0.3, cx);
    for index in [0, 1, 3, 4, 0, 3] {
        drag(&own, view::home(index, SCALE), [500.0 + 40.0 * index as f32, 500.0], cx);
        frames(&own, 0.15, cx);
    }
    frames(&own, 4.0, cx);
    own.read_with(cx, |own, cx| {
        assert!(own.chosen == 3 && own.falls.is_empty() && own.soak.is_none(), "{} {:?} {:?}", own.chosen, own.falls, own.soak);
        assert_eq!(mine.read(cx).now().colors, own.look.picture(3, true).colors);
    });
}

#[gpui::test]
fn it_turns_to_the_one_that_was_kept_while_it_was_going(cx: &mut TestAppContext) {
    let (own, mine, _, cx) = yours(Some(pour()), cx);
    frames(&own, 0.3, cx);
    drag(&own, view::home(4, SCALE), [600.0, 400.0], cx);
    frames(&own, 2.0, cx);
    // Half way back somebody keeps another one and comes here again. This page was never left.
    let away = Tick { dt: FRAME, view: size(px(1440.0), px(900.0)), off: -0.2, is_told: false, is_on: false, is_leaving: false };
    own.update_in(cx, |own, window, cx| _ = own.step(&away, window, cx));
    let other = Arc::new(Recipe { seed: 78.0, ..(*pour()).clone() });
    mine.update(cx, |mine, cx| assert!(mine.keep(&other, cx)));
    frames(&own, 0.3, cx);
    own.read_with(cx, |own, _| assert!(*own.look.own() == other && own.picked.is_none()));
    drag(&own, view::home(4, SCALE), [600.0, 400.0], cx);
    let made = mine.read_with(cx, |mine, _| mine.now());
    assert_eq!(made.seed, 78.0);
}

#[test]
fn a_window_without_any_width_has_an_edge_too() {
    for wide in [1.0, 30.0, 60.0] {
        assert!(!view::is_on_edge([-400.0, 0.0], 0.5, Scale::new(wide, 400.0)));
    }
}
