use freshcoat_kit::{Rect, Showing};
use gpui::{point, px};

use super::{covers, items};
use crate::{
    hung::{Bands, GAP, Hung, Rows, near},
    parts::Scroll,
    shelf::Piece,
};

/// From the smallest window to a wide display.
const WIDTHS: [f64; 6] = [836.0, 996.0, 1380.0, 1656.0, 2464.0, 3700.0];

fn are_apart(hung: &Hung) -> bool {
    hung.pieces.iter().enumerate().all(|(index, (_, one))| {
        hung.pieces[index + 1..].iter().all(|(_, other)| {
            one.max_x() <= other.min_x() || other.max_x() <= one.min_x() || one.max_y() <= other.min_y() || other.max_y() <= one.min_y()
        })
    })
}

fn is_large(piece: &Piece) -> bool {
    matches!(piece, Piece::Collection(_))
}

#[test]
fn the_wall_follows_the_window() {
    let columns = WIDTHS.map(|width| Bands::new(width).columns);
    assert_eq!(columns, [4, 4, 6, 6, 8, 10]);
    let usual = Bands::new(1656.0);
    assert_eq!((usual.tile.width.round(), usual.tile.height), (264.0, 165.0));
    for width in WIDTHS {
        assert!((180.0..=400.0).contains(&Bands::new(width).tile.width), "{width}");
    }
}

#[test]
fn everything_hangs_once_and_nothing_overlaps() {
    for width in WIDTHS {
        for (own, brought, singles) in
            [(0, 14, 98), (3, 14, 98), (1, 0, 0), (0, 0, 1), (2, 0, 3), (60, 14, 20), (0, 0, 300), (9, 0, 0), (1, 1, 300)]
        {
            let bands = Bands::new(width);
            let hung = bands.hang(covers(own, brought), items(singles / 3, singles - singles / 3));
            assert_eq!(hung.pieces.len(), own + brought + singles, "{width} {own} {brought} {singles}");
            assert!(are_apart(&hung), "{width} {own} {brought} {singles}");
            assert!(hung.pieces.iter().all(|(_, place)| place.min_x() >= 0.0 && place.max_x() <= width && place.x == place.x.round()));
        }
    }
}

/// Every row goes on without a gap until it ends, however few a filter leaves.
#[test]
fn a_last_band_has_no_hole() {
    for width in WIDTHS {
        let bands = Bands::new(width);
        for (large, singles) in (0..=12).flat_map(|large| (0..=14).map(move |singles| (large, singles))) {
            let hung = bands.hang(covers(0, large), items(0, singles));
            assert_eq!(hung.pieces.len(), large + singles);
            for row in 0..(hung.height / bands.row()).ceil() as usize {
                let y = (row as f64 + 0.3) * bands.row();
                let mut there: Vec<_> = hung.pieces.iter().filter(|(_, at)| at.y < y && at.max_y() > y).map(|(_, at)| *at).collect();
                there.sort_by(|a, b| a.x.total_cmp(&b.x));
                let mut end = -GAP;
                for place in &there {
                    assert!((place.x - end - GAP).abs() <= 1.0, "{width} {large} {singles}: {there:?}");
                    end = place.max_x();
                }
                assert!(end <= width);
            }
        }
    }
}

/// No hole in it but at its end.
#[test]
fn a_wall_is_full_to_its_last_band() {
    for width in WIDTHS {
        for (own, brought, singles) in [(0, 14, 98), (3, 14, 98), (60, 14, 20), (1, 1, 300), (6, 0, 7)] {
            let bands = Bands::new(width);
            let hung = bands.hang(covers(own, brought), items(0, singles));
            let last = ((hung.height - 1.0) / (bands.row() * 2.0)).floor() * bands.row() * 2.0;
            let filled: f64 = hung.pieces.iter().filter(|(_, at)| at.y < last).map(|(_, at)| (at.width + GAP) * (at.height + GAP)).sum();
            let whole = (width + GAP) * last;
            assert!((filled / whole.max(1.0) - 1.0).abs() < 0.01 || last == 0.0, "{width} {own} {brought} {singles}: {filled} of {whole}");
        }
    }
}

#[test]
fn both_kinds_run_out_together() {
    let hung = Bands::new(1656.0).hang(covers(0, 14), items(0, 98));
    let last = |large: bool| hung.pieces.iter().filter(|(piece, _)| is_large(piece) == large).map(|(_, at)| at.y).fold(0.0, f64::max);
    assert!((last(true) - last(false)).abs() < Bands::new(1656.0).row() * 5.0, "{} {}", last(true), last(false));
    // The first band has both.
    let first: Vec<bool> = hung.pieces.iter().filter(|(_, at)| at.y == 0.0).map(|(piece, _)| is_large(piece)).collect();
    assert!(first.contains(&true) && first.contains(&false));
}

#[test]
fn their_own_come_before_what_freshcoat_brought() {
    let bands = Bands::new(1656.0);
    let hung = bands.hang(covers(1, 14), items(40, 98));
    let lowest_own = hung.pieces.iter().filter(|(piece, _)| matches!(piece, Piece::Picture(item) if item.is_own)).map(|(_, at)| at.y);
    let lowest_own = lowest_own.fold(0.0, f64::max);
    let first_brought = hung.pieces.iter().filter(|(piece, _)| match piece {
        Piece::Picture(item) => !item.is_own,
        Piece::Collection(cover) => !cover.is_own,
    });
    let first_brought = first_brought.map(|(_, at)| at.y).fold(f64::MAX, f64::min);
    assert!(first_brought >= lowest_own - bands.row() * 1.5, "{first_brought} {lowest_own}");
}

#[test]
fn a_filter_keeps_the_first_one_that_stays() {
    let bands = Bands::new(1656.0);
    let all = items(0, 90);
    let some: Vec<_> = all.iter().step_by(3).cloned().collect();
    let (before, after) = (bands.hang(Vec::new(), all), bands.hang(Vec::new(), some));
    let top = bands.row() * 5.0;
    let down = before.keeps(&after, top, top + 700.0).unwrap();
    // It is as high on the screen as it was.
    let stays = Showing::Picture("starter-p30".into());
    assert_eq!(after.place(&stays).unwrap().y - before.place(&stays).unwrap().y, down);
    assert_eq!(before.keeps(&bands.hang(Vec::new(), items(4, 0)), top, top + 700.0), None);
}

#[test]
fn pictures_are_read_from_left_to_right() {
    let hung = Bands::new(1656.0).hang(covers(0, 2), items(0, 30));
    let order = hung.order();
    assert_eq!(order.len(), 30);
    let place = |id: &String| hung.place(&Showing::Picture(id.clone())).unwrap();
    assert!(order.windows(2).all(|pair| (place(&pair[0]).y, place(&pair[0]).x) < (place(&pair[1]).y, place(&pair[1]).x)));
    let touched = hung.touched(&Rect::new(0.0, 0.0, 1656.0, 10.0));
    assert!(!touched.is_empty() && touched.iter().all(|id| place(id).y == 0.0));
}

#[test]
fn rows_of_the_library() {
    let (covers, pictures) = (Rows::covers(1656.0), Rows::pictures(1656.0));
    assert_eq!((covers.columns, covers.tile.width, covers.tile.height), (4, 396.0, 154.0 + Rows::WORDS));
    assert_eq!((pictures.columns, pictures.tile.height), (7, 140.0));
    assert_eq!(WIDTHS.map(|width| Rows::covers(width).columns), [2, 2, 3, 4, 5, 7]);
    for rows in [covers, pictures] {
        assert_eq!(rows.place(rows.columns - 1).max_x(), 1656.0);
        assert_eq!(rows.height(rows.columns + 1), rows.place(rows.columns).max_y());
        assert_eq!(rows.height(0), 0.0);
    }
}

#[test]
fn what_is_near_changes_only_sometimes() {
    let (from, to) = near(1000.0, 1900.0);
    assert!(from <= 680.0 && to >= 2220.0);
    assert_eq!(near(1001.0, 1901.0), near(1010.0, 1910.0));
}

#[test]
fn a_wheel_that_threw_the_page_past_its_end_is_held() {
    let scroll = Scroll::default();
    let after = |offset: f32, end: f64| {
        scroll.handle.set_offset(point(px(0.0), px(offset)));
        scroll.hold(end);
        scroll.y()
    };
    assert_eq!([after(-300.0, 500.0), after(-800.0, 500.0), after(40.0, 500.0), after(-20.0, -90.0)], [300.0, 500.0, 0.0, 0.0]);
}
