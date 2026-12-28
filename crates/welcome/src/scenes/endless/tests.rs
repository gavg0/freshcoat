use freshcoat_model::fixtures::Fixture;
use gpui::{AppContext, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};

use super::*;

const FRAME: f32 = 1.0 / 60.0;

struct Bench(Entity<Endless>, Entity<WallpaperModel>);

impl gpui::Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

type Own<'a> = (Entity<Endless>, Entity<WallpaperModel>, &'a mut VisualTestContext);

fn endless(cx: &mut TestAppContext) -> Own<'_> {
    cx.executor().allow_parking();
    cx.update(|cx| {
        freshcoat_ui::init(cx);
        freshcoat_model::init(cx);
    });
    let (bench, cx) = cx.add_window_view(|_, cx| {
        let model = Fixture { has_mac_wallpapers: false, ..Fixture::default() }.model(cx);
        let mine = cx.new(|_| Mine::new(model.clone()));
        Bench(cx.new(|cx| Endless::with(Pictures::new(Dice::new(5)), mine, cx)), model)
    });
    let (own, model) = bench.read_with(cx, |bench, _| (bench.0.clone(), bench.1.clone()));
    cx.simulate_resize(size(px(1440.0), px(900.0)));
    (own, model, cx)
}

fn frames(own: &Entity<Endless>, seconds: f32, cx: &mut VisualTestContext) {
    let tick = Tick { dt: FRAME, view: size(px(1440.0), px(900.0)), off: 0.0, is_told: true, is_on: true, is_leaving: false };
    for _ in 0..(seconds / FRAME).ceil() as usize {
        own.update_in(cx, |own, window, cx| _ = own.step(&tick, window, cx));
    }
}

fn press(own: &Entity<Endless>, key: &str, cx: &mut VisualTestContext) {
    own.update(cx, |own, cx| {
        assert!(own.key(key, cx));
        own.key_up(key, cx);
    });
}

fn homes(own: &Endless) -> Vec<Home> {
    own.pile.there().map(|(_, home)| home).collect()
}

/// The middle of what lies there last.
fn last(own: &Endless) -> Point<Pixels> {
    let (index, _) = own.pile.there().last().expect("something lies there");
    let [left, top, wide, high] = own.pile.room(index, own.scale);
    point(px(left + wide / 2.0), px(top + high / 2.0))
}

#[gpui::test]
fn it_presses_itself_three_times_and_then_rests(cx: &mut TestAppContext) {
    let (own, _, cx) = endless(cx);
    let first = own.read_with(cx, |own, _| own.now.clone());
    frames(&own, 2.0, cx);
    own.read_with(cx, |own, _| assert!(own.now != first && homes(own) == [Home::Pile]));
    frames(&own, 12.0, cx);
    own.read_with(cx, |own, _| {
        assert_eq!(homes(own), [Home::Pile; 3]);
        assert!(!own.pile.is_moving() && own.itself.0 == 0 && own.down.is_none());
    });
}

#[gpui::test]
fn every_press_counts_in_the_next_frame_and_only_the_last_three_stay(cx: &mut TestAppContext) {
    let (own, _, cx) = endless(cx);
    let mut seen = Vec::new();
    for _ in 0..30 {
        let before = own.read_with(cx, |own, _| own.now.clone());
        press(&own, "space", cx);
        frames(&own, 2.0 * FRAME, cx);
        own.read_with(cx, |own, _| {
            assert!(own.now != before && own.key.at() > 0.3);
            let live = own.cards.iter().filter(|card| matches!(card.print, freshcoat_render::Print::Picture(_)) && card.shown > 0.0);
            assert!(live.count() < 12 && own.cards.last().is_some_and(|card| card.size[1] < 1.0));
        });
        seen.push(before);
    }
    frames(&own, 3.0, cx);
    own.read_with(cx, |own, _| {
        assert_eq!((homes(own), own.key.at()), (vec![Home::Pile; 3], 0.0));
        assert!(seen.iter().enumerate().all(|(index, one)| !seen[..index].contains(one)));
    });
}

#[gpui::test]
fn three_are_kept_in_the_library_and_one_can_come_back(cx: &mut TestAppContext) {
    let (own, model, cx) = endless(cx);
    let count = |cx: &mut VisualTestContext| model.read_with(cx, |model, _| model.pictures().len());
    // The picked ones are in the library of a new Mac already, so nothing is kept twice.
    let before = count(cx);
    for _ in 0..13 {
        press(&own, "space", cx);
    }
    frames(&own, 2.0, cx);
    let kept: Vec<_> = (0..4)
        .map(|_| {
            let now = own.read_with(cx, |own, _| own.now.clone());
            press(&own, "k", cx);
            frames(&own, 0.2, cx);
            now
        })
        .collect();
    frames(&own, 2.0, cx);
    assert_eq!(count(cx), before + 3);
    own.read_with(cx, |own, cx| {
        assert_eq!(homes(own).iter().filter(|home| matches!(home, Home::Slot(_))).count(), SLOTS);
        assert!(own.is_full() && !own.is_quiet() && own.now == kept[3]);
        assert_eq!(own.mine.read(cx).now(), kept[2]);
    });
    let there = own.read_with(cx, |own, _| last(own));
    cx.run_until_parked();
    cx.simulate_click(there, Modifiers::default());
    frames(&own, 2.0, cx);
    assert_eq!(count(cx), before + 2);
    own.read_with(cx, |own, cx| {
        assert!(own.now == kept[2] && own.next == kept[3] && own.is_quiet());
        assert_eq!(own.mine.read(cx).now(), kept[1]);
    });
}

#[gpui::test]
fn one_on_its_way_back_can_be_sent_off_again(cx: &mut TestAppContext) {
    let (own, _, cx) = endless(cx);
    press(&own, "space", cx);
    frames(&own, 2.0, cx);
    let now = own.read_with(cx, |own, _| own.now.clone());
    own.update(cx, |own, cx| own.fetch(0, cx));
    frames(&own, 0.1, cx);
    press(&own, "space", cx);
    frames(&own, 2.0, cx);
    own.read_with(cx, |own, _| assert!(own.now == now && homes(own) == [Home::Pile]));
}

/// What stands in the slots, from the left.
fn slots(own: &Endless) -> Vec<Arc<Recipe>> {
    let there = own.pile.there().filter(|(_, home)| matches!(home, Home::Slot(_)));
    there.map(|(index, _)| own.pile.recipe(index).clone()).collect()
}

fn golden(recipe: &Arc<Recipe>, seed: f32) -> Arc<Recipe> {
    Arc::new((**recipe).clone().with_seed(seed))
}

#[gpui::test]
fn one_kept_on_the_way_back_stays_as_it_is_and_the_changed_one_can_still_go(cx: &mut TestAppContext) {
    let (own, model, cx) = endless(cx);
    let mine = own.read_with(cx, |own, _| own.mine.clone());
    let count = |cx: &mut VisualTestContext| model.read_with(cx, |model, _| model.pictures().len());
    let before = count(cx);
    for _ in 0..13 {
        press(&own, "space", cx);
    }
    frames(&own, 2.0, cx);
    let first = own.read_with(cx, |own, _| own.now.clone());
    press(&own, "k", cx);
    frames(&own, 2.0, cx);
    // The next step changes it. On the way back that isn't in the library yet, and another one is kept already.
    let changed = golden(&first, 4001.0);
    mine.update(cx, |mine, _| mine.change(changed.clone()));
    own.update_in(cx, |own, window, cx| own.enter(true, window, cx));
    own.read_with(cx, |own, _| assert!(slots(own) == vec![changed.clone()]));
    let second = own.read_with(cx, |own, _| own.now.clone());
    press(&own, "k", cx);
    mine.update(cx, |mine, cx| {
        assert_eq!(mine.now(), second);
        mine.settle(cx);
        assert_eq!((mine.now(), mine.kept().collect::<Vec<_>>()), (second.clone(), vec![second.clone(), changed.clone()]));
    });
    frames(&own, 2.0, cx);
    assert_eq!(count(cx), before + 2);
    model.read_with(cx, |model, _| {
        assert!(model.picture_like(&changed).is_some() && model.picture_like(&second).is_some() && model.picture_like(&first).is_none());
    });
    let index = own.read_with(cx, |own, _| own.pile.there().find(|(_, home)| *home == Home::Slot(0)).expect("the first one").0);
    own.update(cx, |own, cx| own.fetch(index, cx));
    assert_eq!(count(cx), before + 1);
    model.read_with(cx, |model, _| assert!(model.picture_like(&changed).is_none() && model.picture_like(&second).is_some()));
}

#[gpui::test]
fn a_slot_finds_its_picture_after_many_changes(cx: &mut TestAppContext) {
    let (own, _, cx) = endless(cx);
    let mine = own.read_with(cx, |own, _| own.mine.clone());
    let first = own.read_with(cx, |own, _| own.now.clone());
    press(&own, "k", cx);
    frames(&own, 2.0, cx);
    let looks = [1.0, 2.0, 3.0].map(|seed| golden(&first, 5000.0 + seed));
    mine.update(cx, |mine, _| mine.change(looks[0].clone()));
    own.update_in(cx, |own, window, cx| own.enter(true, window, cx));
    // Two more steps forward and back again before this page is seen once more.
    for look in &looks[..2] {
        mine.update(cx, |mine, cx| {
            mine.change(look.clone());
            mine.settle(cx);
        });
    }
    mine.update(cx, |mine, _| mine.change(looks[2].clone()));
    own.update_in(cx, |own, window, cx| own.enter(true, window, cx));
    own.read_with(cx, |own, _| assert!(slots(own) == vec![looks[2].clone()]));
}

#[gpui::test]
fn whoever_presses_on_and_on_keeps_only_the_last_prints(cx: &mut TestAppContext) {
    let (own, _, cx) = endless(cx);
    for _ in 0..80 {
        press(&own, "space", cx);
        frames(&own, 2.0 * FRAME, cx);
    }
    own.read_with(cx, |own, cx| {
        let mine = own.mine.read(cx);
        assert!(mine.prints() <= 48 && mine.has_print(&own.now) && mine.has_print(&own.next));
    });
}
