use gpui::{Bounds, Pixels, Size, point, px, size};

use crate::controls::{Side, put};

const WINDOWS: [(f32, f32); 3] = [(1060.0, 700.0), (1440.0, 900.0), (1728.0, 1080.0)];

fn control(x: f32, y: f32, wide: f32, high: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(wide), px(high)))
}

fn bubble() -> Size<Pixels> {
    size(px(264.0), px(96.0))
}

#[test]
fn a_bubble_stays_in_the_window_and_off_its_control() {
    for (wide, high) in WINDOWS {
        let window = size(px(wide), px(high));
        for x in 0..=20 {
            for y in 0..=20 {
                for (w, h) in [(24.0, 24.0), (170.0, 46.0), (300.0, 38.0)] {
                    let own = control((wide - w) * x as f32 / 20.0, (high - h) * y as f32 / 20.0, w, h);
                    for side in [Side::Above, Side::Below, Side::Left, Side::Right] {
                        let put = put(own, own.center(), bubble(), window, side);
                        assert!(put.bubble.left() >= px(16.0) && put.bubble.right() <= px(wide - 16.0), "{own:?} {put:?}");
                        assert!(put.bubble.top() >= px(16.0) && put.bubble.bottom() <= px(high - 16.0), "{own:?} {put:?}");
                        assert!(!put.bubble.intersects(&own), "{own:?} {put:?}");
                        assert!(!own.contains(&put.dot), "the dot would take the control's clicks: {own:?} {put:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn it_goes_where_it_is_wanted_if_it_fits() {
    let window = size(px(1440.0), px(900.0));
    let low = control(400.0, 800.0, 200.0, 40.0);
    assert_eq!(put(low, low.center(), bubble(), window, Side::Above).side, Side::Above);
    assert_eq!(put(low, low.center(), bubble(), window, Side::Below).side, Side::Above, "there is no room under it");
    let left = control(16.0, 300.0, 236.0, 200.0);
    assert_eq!(put(left, left.center(), bubble(), window, Side::Right).side, Side::Right);
    assert_eq!(put(left, left.center(), bubble(), window, Side::Left).side, Side::Right);
}

#[test]
fn the_dot_is_at_what_a_wide_control_is_about() {
    let window = size(px(1440.0), px(900.0));
    let row = control(32.0, 700.0, 1376.0, 110.0);
    let near = put(row, point(px(200.0), row.center().y), bubble(), window, Side::Above);
    assert_eq!(near.dot.x, px(200.0));
    let edge = put(row, point(px(33.0), row.center().y), bubble(), window, Side::Above);
    assert!(edge.dot.x >= edge.bubble.left() && edge.dot.x <= edge.bubble.right(), "it still belongs to its bubble");
}
