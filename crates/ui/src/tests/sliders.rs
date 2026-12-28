use freshcoat_kit::Palette;
use gpui::{Bounds, Corners, Rgba, point, px, size};

use crate::{
    controls::{
        GIVES, Paint, Scale, contrast, digits, give, into_view, mask, meant, number_in, other_face, read, share_at, stop, thrown, thumb,
        under,
    },
    fade::{ENOUGH, REACH, faded, strips},
    theme::fg,
};

const PARTS: [(f32, f32); 3] = [(3.0, 60.0), (65.0, 100.0), (167.0, 40.0)];

#[test]
fn the_thumb_lies_on_its_part_and_between_two() {
    for (i, part) in PARTS.iter().enumerate() {
        assert_eq!(thumb(i as f32, &PARTS), Some(*part));
    }
    assert_eq!(thumb(0.5, &PARTS), Some((34.0, 80.0)));
    assert_eq!(thumb(1.25, &PARTS), Some((90.5, 85.0)));
    assert_eq!(thumb(0.0, &[]), None);
    assert_eq!(thumb(0.4, &PARTS[..1]), Some((3.0 + 24.0, 36.0)));
}

#[test]
fn a_thumb_that_swings_over_stays_in_the_group() {
    let end = PARTS[2].0 + PARTS[2].1;
    for over in [0.01, 0.1, 0.4, 3.0] {
        let (left, width) = thumb(-over, &PARTS).unwrap();
        assert!(left == 3.0 && (30.0..60.0).contains(&width), "{left} {width}");
        let (left, width) = thumb(2.0 + over, &PARTS).unwrap();
        assert!((left + width - end).abs() < 1e-3 && (20.0..40.0).contains(&width), "{left} {width}");
    }
}

#[test]
fn the_whole_row_is_the_slider() {
    for (x, share, past) in [(100.0, 0.0, 0.0), (200.0, 0.5, 0.0), (300.0, 1.0, 0.0), (60.0, 0.0, -40.0), (450.0, 1.0, 150.0)] {
        let (at, over) = share_at(x, 100.0, 200.0);
        assert!((at - share).abs() < 1e-6 && (over - past).abs() < 1e-3, "{x}: {at} {over}");
    }
    assert!(share_at(50.0, 0.0, 0.0).0.is_finite());
}

#[test]
fn past_its_end_it_gives_less_and_less() {
    assert_eq!(give(0.0), 0.0);
    let ways: Vec<f32> = (0..60).map(|step| give(step as f32 * 10.0)).collect();
    assert!(ways.windows(2).all(|two| two[1] >= two[0]) && ways.iter().all(|way| *way <= GIVES), "{ways:?}");
    assert!(ways[1] < 1.0 && ways[59] > GIVES - 0.1 && give(-50.0) == -give(50.0));
}

#[test]
fn a_click_close_to_a_tenth_means_it() {
    assert_eq!((meant(0.485), meant(0.02), meant(0.98), meant(0.521)), (0.5, 0.0, 1.0, 0.5));
    assert_eq!((meant(0.45), meant(0.53)), (0.45, 0.53));
}

#[test]
fn there_are_as_many_marks_as_steps_if_those_are_few() {
    let marks = |from: f32, to: f32, step: f32| Scale { from, to, step }.marks();
    assert_eq!((marks(0.0, 1.0, 0.0), marks(1.0, 8.0, 1.0), marks(0.0, 10.0, 1.0)), (10, 7, 10));
    assert_eq!((marks(0.0, 60.0, 1.0), marks(0.0, 1.0, 1.0)), (10, 10));
}

#[test]
fn what_lies_under_words_steps_back_softly() {
    assert_eq!((under(40.0, 50.0, 90.0), under(70.0, 50.0, 90.0), under(100.0, 50.0, 90.0)), (0.0, 1.0, 0.0));
    let edge = under(47.5, 50.0, 90.0);
    assert!(edge > 0.0 && edge < 1.0);
}

#[test]
fn words_read_on_the_paint_of_every_palette() {
    let flat = |r: f32, g: f32, b: f32| [Rgba { r, g, b, a: 1.0 }; 5];
    let own = Palette::ALL
        .into_iter()
        .map(|palette| (palette.title, palette.colors.map(|color| Rgba { r: color.r, g: color.g, b: color.b, a: 1.0 })));
    let hard = [
        ("white", flat(1.0, 1.0, 1.0)),
        ("black", flat(0.0, 0.0, 0.0)),
        ("yellow", flat(1.0, 1.0, 0.0)),
        ("blue", flat(0.0, 0.0, 1.0)),
        ("almost white", flat(0.97, 0.96, 0.93)),
    ];
    let mut last: Option<Paint> = None;
    for (name, colors) in own.chain(hard) {
        let paint = Paint::new([colors[1], colors[2], colors[3]]);
        // On its way over from the one before as well.
        let half = last.map_or(paint, |last| last.mix(&paint, 0.5));
        for paint in [paint, half, paint.lit(1.0), half.lit(1.0)] {
            for (part, color) in [("dark", paint.dark), ("middle", paint.middle), ("light", paint.light)] {
                assert!(contrast(fg(), color) >= 4.5, "{name}, {part}: {color:?}");
            }
            assert!(contrast(paint.edge.into(), paint.light) > 2.4, "{name}: its end is seen");
            assert!(contrast(paint.light.into(), paint.dark) > 1.15, "{name}: it runs from dark to light");
        }
        last = Some(paint);
    }
}

#[test]
fn a_drum_stops_at_its_digit() {
    assert_eq!((digits(1815), digits(100), digits(6000)), ([1, 8, 1, 5], [0, 1, 0, 0], [6, 0, 0, 0]));
    for (at, digit, least) in [(3.0, 7, Some(5.0)), (3.0, 3, Some(8.0)), (9.0, 0, None), (4.4, 9, Some(14.0)), (1.0, 8, None)] {
        let to = stop(at, digit, least);
        assert_eq!(to.rem_euclid(10.0), digit as f32);
        match least {
            Some(least) => assert!((least..least + 10.0).contains(&(to - at)), "{at} {digit} {to}"),
            None => assert!((to - at).abs() <= 5.0, "{at} {digit} {to}"),
        }
    }
}

#[test]
fn a_die_never_shows_the_same_face_twice() {
    let mut face = 4;
    let mut seen = [false; 6];
    for count in 1..60 {
        let next = other_face(face, count);
        assert!(next != face && next < 6);
        (seen[next], face) = (true, next);
    }
    assert!(seen.iter().all(|seen| *seen));
}

#[test]
fn a_typed_pattern_is_the_number_in_it() {
    assert_eq!((number_in("1815"), number_in(" 0415 "), number_in("No. 27")), (Some(1815), Some(415), Some(27)));
    assert_eq!((number_in(""), number_in("wild"), number_in("99999999999999")), (None, None, None));
}

#[test]
fn values_and_shares_are_the_same_thing() {
    let scale = Scale { from: -20.0, to: 60.0, step: 0.0 };
    assert_eq!((scale.share(20.0), scale.value(0.5)), (0.5, 20.0));
    assert_eq!((scale.share(-90.0), scale.share(90.0), scale.held(90.0)), (0.0, 1.0, 60.0));

    let steps = Scale { from: 1.0, to: 10.0, step: 2.0 };
    assert_eq!((steps.held(3.9), steps.held(4.1), steps.held(99.0)), (3.0, 5.0, 10.0));

    let backwards = Scale { from: 10.0, to: 0.0, step: 0.0 };
    assert_eq!((backwards.share(2.5), backwards.value(0.75), backwards.held(12.0)), (0.75, 2.5, 10.0));
    assert_eq!(Scale { from: 4.0, to: 4.0, step: 0.0 }.share(4.0), 0.0);
}

#[test]
fn typed_values_are_read_as_people_write_them() {
    for (text, value) in [
        ("54 %", 54.0),
        ("54", 54.0),
        (" 0.4 ", 0.4),
        ("0,4", 0.4),
        ("-12°", -12.0),
        ("\u{2212}12,4", -12.4),
        ("+3 px", 3.0),
        ("90 s", 90.0),
    ] {
        assert_eq!(read(text), Some(value), "{text}");
    }
    for text in ["", " ", "wide", "-", "1.2.3", "3 to 4", "inf", "NaN"] {
        assert_eq!(read(text), None, "{text}");
    }
}

#[test]
fn a_strip_that_is_let_go_stops_at_its_ends() {
    assert_eq!(thrown(120.0, 0.0, 800.0), 120.0);
    assert!(thrown(120.0, 400.0, 800.0) > 120.0 && thrown(120.0, -400.0, 800.0) < 120.0);
    assert_eq!((thrown(700.0, 9e4, 800.0), thrown(100.0, -9e4, 800.0)), (800.0, 0.0));
    assert_eq!(thrown(10.0, 50.0, -30.0), 0.0, "all of it fits");
}

#[test]
fn an_edge_fades_only_where_the_list_goes_on() {
    assert_eq!(faded([0.0, 500.0], [0.0, 300.0]), 1.0);
    assert_eq!(faded([0.0, 500.0], [300.0, 300.0]), 0.0);
    assert_eq!(faded([REACH, 500.0], [300.0, 300.0]), 1.0);
    // It comes on with the first few points of scrolling, and is whole soon after.
    assert!((faded([0.0, 500.0], [ENOUGH / 4.0, 0.0]) - 0.75).abs() < 1e-6);
    assert_eq!(faded([0.0, 500.0], [ENOUGH, 0.0]), 0.0);
    assert_eq!(faded([REACH / 2.0, 500.0], [ENOUGH, 0.0]), 0.5);

    assert!(strips([0.0, 80.0], 0.0, [0.0, 400.0], [0.0, 300.0], 2.0).is_empty(), "nothing before it");
    assert!(strips([100.0, 180.0], 0.0, [0.0, 400.0], [200.0, 300.0], 2.0).is_empty(), "far from both edges");
    assert!(strips([-90.0, -10.0], 0.0, [0.0, 400.0], [200.0, 300.0], 2.0).is_empty(), "out of sight");
}

#[test]
fn the_strips_of_an_edge_cover_the_thing_once() {
    let cut = strips([-20.3, 80.2], 0.0, [0.0, 400.0], [200.0, 300.0], 2.0);
    assert_eq!((cut[0].0, cut[cut.len() - 1].1), (0.0, 80.0));
    assert!(cut.windows(2).all(|two| two[0].1 == two[1].0 && two[0].2 < two[1].2), "{cut:?}");
    assert_eq!(cut[cut.len() - 1].2, 1.0);
    assert!(cut.len() <= 20, "what is whole is one strip: {}", cut.len());
}

#[test]
fn round_corners_fade_pixel_by_pixel() {
    let cut = strips([-20.0, 80.0], 16.0, [0.0, 400.0], [200.0, 300.0], 2.0);
    let last: Vec<_> = cut.iter().filter(|strip| strip.0 >= 64.0).collect();
    assert!(last.len() == 32 && last.iter().all(|strip| strip.1 - strip.0 == 0.5), "{last:?}");
    assert!(cut.windows(2).all(|two| two[0].1 == two[1].0), "{cut:?}");
}

#[test]
fn a_tile_comes_into_view_clear_of_the_fading_ends() {
    // A strip of 600 that shows 0 to 600 of 2000: 40 at each end are for the fade.
    let go = |at: f32, left: f32| into_view(Some(at), left, left + 100.0, 600.0, 1400.0);
    assert_eq!(go(0.0, 200.0), 0.0, "seen already");
    assert_eq!(go(0.0, 600.0), 140.0);
    assert_eq!(go(500.0, 520.0), 480.0);
    assert_eq!((go(300.0, 0.0), go(0.0, 1900.0)), (0.0, 1400.0), "as far as it goes");
    assert_eq!(into_view(None, 1000.0, 1100.0, 600.0, 1400.0), 750.0);
    assert_eq!(into_view(Some(0.0), 1000.0, 1700.0, 600.0, 1400.0), 1050.0, "wider than the strip: its middle");
    assert_eq!(into_view(Some(0.0), 100.0, 200.0, 600.0, -50.0), 0.0, "all of it fits");
}

#[test]
fn a_cut_keeps_the_corners_that_are_there() {
    let at = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
    let own = at(0.0, 0.0, 200.0, 100.0);
    let whole = mask(own, px(20.0), at(-50.0, -50.0, 900.0, 900.0));
    assert_eq!((whole.bounds, whole.corner_radii), (own, Corners::all(px(20.0))));

    // Scrolled out at the top by more than the corners: square there, round below.
    let cut = mask(own, px(20.0), at(-50.0, 30.0, 900.0, 900.0));
    assert_eq!((cut.corner_radii.top_left, cut.corner_radii.bottom_left), (px(0.0), px(20.0)));
    // Through the corners: it goes on where the curve is.
    let cut = f32::from(mask(own, px(20.0), at(-50.0, 4.0, 900.0, 900.0)).corner_radii.top_right);
    assert!((cut - 8.0).abs() < 1e-3, "{cut}");

    // A slice of one point through the corners is as wide as the shape there.
    let slice = mask(own, px(20.0), at(-50.0, 3.5, 900.0, 1.0));
    assert!((f32::from(slice.bounds.left()) - 8.0).abs() < 1e-3 && (f32::from(slice.bounds.right()) - 192.0).abs() < 1e-3, "{slice:?}");
    assert_eq!(slice.corner_radii, Corners::default());
    assert_eq!(mask(own, px(20.0), at(-50.0, 50.0, 900.0, 1.0)).bounds.size.width, px(200.0));
    assert!(mask(own, px(20.0), at(900.0, 0.0, 10.0, 10.0)).bounds.is_empty());
}
