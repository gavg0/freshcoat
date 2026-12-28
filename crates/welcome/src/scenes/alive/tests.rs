use freshcoat_model::fixtures::Fixture;
use gpui::{AppContext, TestAppContext, VisualTestContext, point, px, size};

use super::*;

const FRAME: f32 = 1.0 / 60.0;

fn alive(cx: &mut TestAppContext) -> (Entity<Alive>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        freshcoat_ui::init(cx);
        freshcoat_model::init(cx);
    });
    cx.add_window_view(|window, cx| {
        let model = Fixture { has_mac_wallpapers: false, ..Fixture::default() }.model(cx);
        let mine = cx.new(|_| Mine::new(model.clone()));
        Alive::new(model, mine, window, cx)
    })
}

fn frames(own: &Entity<Alive>, seconds: f32, off: f32, cx: &mut VisualTestContext) -> Said {
    let is_on = off == 0.0;
    let tick = Tick { dt: FRAME, view: size(px(1440.0), px(900.0)), off, is_told: is_on, is_on, is_leaving: false };
    let count = (seconds / FRAME).ceil() as usize;
    let said = (0..count).map(|_| own.update_in(cx, |own, window, cx| own.step(&tick, window, cx))).last();
    said.expect("a frame")
}

fn edge(own: &Entity<Alive>, cx: &mut VisualTestContext) -> f32 {
    own.read_with(cx, |own, _| own.edge.expect("paint").at())
}

#[gpui::test]
fn nobody_does_anything_and_the_paint_hangs_half_across(cx: &mut TestAppContext) {
    let (own, cx) = alive(cx);
    assert!(frames(&own, 0.3, 0.0, cx).change.is_none(), "the tired desktop first");
    let said = frames(&own, 2.6, 0.0, cx);
    assert!((edge(&own, cx) - 0.5).abs() < 0.01 && said.button.is_some() && !said.line.is_empty());
    assert_eq!(said.change.expect("paint").way, Way::Coat);
}

#[gpui::test]
fn it_leans_after_the_pointer_and_never_reaches_the_files_or_the_button(cx: &mut TestAppContext) {
    let (own, cx) = alive(cx);
    frames(&own, 3.0, 0.0, cx);
    for (x, room) in [(0.0, 0.25..0.35), (1440.0, 0.65..0.75)] {
        own.update(cx, |own, cx| own.point(Some(point(px(x), px(450.0))), cx));
        frames(&own, 3.0, 0.0, cx);
        assert!(room.contains(&edge(&own, cx)), "{}", edge(&own, cx));
    }
    own.update(cx, |own, cx| own.point(None, cx));
    frames(&own, 3.0, 0.0, cx);
    assert!((edge(&own, cx) - 0.5).abs() < 0.01);
}

#[gpui::test]
fn on_the_way_it_runs_over_everything_from_where_it_hangs(cx: &mut TestAppContext) {
    let (own, cx) = alive(cx);
    frames(&own, 3.0, 0.0, cx);
    let runs = [0.01, 0.5, 1.0].map(|off| {
        frames(&own, FRAME, off, cx);
        own.read_with(cx, |own, _| own.runs())
    });
    assert!((runs[0] - 0.5).abs() < 0.02 && runs[1] < runs[0] && runs[2] < 0.0, "{runs:?}");
}
