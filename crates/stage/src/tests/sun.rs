//! The names over the day, and the tip about its edges.

use gpui::{Modifiers, TestAppContext, point};

use super::*;
use crate::hand::tests::{HALO, Visit};

#[gpui::test]
fn the_name_of_the_night_fades_where_the_mouse_was(cx: &mut TestAppContext) {
    let mut visit = Visit::new(HALO, cx);
    for (is_late, share) in [(true, 0.995), (false, 0.005), (true, 0.995)] {
        let over = visit.page.read_with(visit.cx, |page, _| {
            let frame = page.scene().expect("drawn").frame;
            point(px(frame.left() + frame.room() * share), px(frame.floor() - frame.track() / 2.0))
        });
        visit.cx.simulate_mouse_move(over, None, Modifiers::default());
        visit.draw();
        visit.cx.simulate_mouse_move(point(px(700.0), px(300.0)), None, Modifiers::default());
        visit.draw();
        visit.page.update(visit.cx, |page, _| {
            assert!(page.track.mouse.is_none());
            page.track.over.snap(SunLight::Night, 0.5);
            let (frame, all) = (page.scene().expect("drawn").frame, day::pieces(&page.track.shown));
            let named: Vec<bool> =
                all.iter().filter(|piece| page.tag(piece, &all, &frame).is_some()).map(|piece| piece.from > 0.0).collect();
            assert_eq!(named, [is_late]);
        });
    }
}

#[test]
fn a_tip_about_an_edge_stays_away_from_the_pointer_all_day() {
    // Berlin in December and in June.
    let days = [[461.0, 525.0, 642.0, 838.0, 932.0, 1023.0], [233.0, 283.0, 480.0, 1080.0, 1235.0, 1342.0]];
    for (wide, high) in [(1060.0, 700.0), (1440.0, 900.0), (1728.0, 1080.0)] {
        let frame = Frame::new(wide, high, 1.0, 0.0);
        for (starts, now) in days.iter().flat_map(|starts| (0..1440).map(move |now| (starts, now as f32))) {
            let edge = free_edge(starts, now, &frame);
            assert!((edge - x_of(now, &frame)).abs() >= FREE, "{wide} wide at {}", day::text(now));
        }
    }
}
