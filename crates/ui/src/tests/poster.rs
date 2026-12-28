use crate::poster::{NARROWEST, SMALLEST, WIDTH, poster_family, poster_fit, poster_width};

/// What CoreText measured with the variable font itself: `swift scripts/poster-widths.swift`.
const MEASURED: &str = include_str!("poster-widths.tsv");

#[test]
fn widths_are_those_of_core_text() {
    let mut lines = 0;
    for line in MEASURED.lines() {
        let [text, width, size, advance] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let [width, size, advance] = [width, size, advance].map(|number| number.parse::<f32>().expect(line));
        let own = poster_width(text, size, width);
        assert!((own - advance).abs() <= 0.001 * size, "{text} at {size}, {width} wide: {own} instead of {advance}");
        lines += 1;
    }
    assert!(lines > 100, "{lines}");
}

#[test]
fn a_word_gets_narrower_before_it_gets_smaller() {
    let (size, text) = (104.0, "Wallpapers");
    let full = poster_width(text, size, WIDTH);
    let least = poster_width(text, size, NARROWEST);
    assert_eq!(poster_fit(text, size, WIDTH, full + 1.0), (size, WIDTH));

    let mut before = WIDTH;
    for i in 1..40 {
        let room = full + (least - full) * i as f32 / 40.0;
        let (own, width) = poster_fit(text, size, WIDTH, room);
        assert_eq!(own, size);
        assert!(width < before && width >= NARROWEST, "{width} after {before}");
        assert!((poster_width(text, own, width) - room).abs() < 0.05, "fills its room");
        before = width;
    }

    let (own, width) = poster_fit(text, size, WIDTH, least / 2.0);
    assert_eq!(width, NARROWEST);
    assert!((own - size / 2.0).abs() < 0.01);
    assert_eq!(poster_fit(text, size, WIDTH, 0.0), (size * SMALLEST, NARROWEST));
    assert_eq!(poster_fit(text, size, WIDTH, -5.0), (size * SMALLEST, NARROWEST));
}

#[test]
fn a_narrow_word_never_gets_wider_to_fit() {
    let (_, width) = poster_fit("Wallpapers", 40.0, 52.0, 10.0);
    assert_eq!(width, 52.0);
}

#[test]
fn odd_text_has_a_width() {
    assert_eq!(poster_width("", 100.0, WIDTH), 0.0);
    assert_eq!(poster_fit("", 100.0, WIDTH, 0.0), (100.0, WIDTH));
    for text in ["日本", "a\nb", "Überfluß", "🌅 dusk", " "] {
        let width = poster_width(text, 100.0, WIDTH);
        assert!(width.is_finite() && width > 0.0, "{text:?}: {width}");
    }
    assert_eq!(poster_width("Dusk", 50.0, 20.0), poster_width("Dusk", 50.0, 50.0));
    assert_eq!(poster_width("Dusk", 50.0, 400.0), poster_width("Dusk", 50.0, 150.0));
}

#[test]
fn the_nearest_cut_is_taken() {
    for (width, family) in [(50.0, 50), (50.9, 50), (51.2, 52), (117.6, 118), (150.0, 150), (0.0, 50), (900.0, 150)] {
        assert_eq!(poster_family(width).as_ref(), format!("Freshcoat Poster {family}"), "{width}");
    }
}
