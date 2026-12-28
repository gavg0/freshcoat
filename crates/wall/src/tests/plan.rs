use freshcoat_kit::{Mode, Rect, Size};

use super::cover;
use crate::{hung::Rows, plan::Plan, text::Words, wall::Face};

const HOME: Size = Size { width: 543.0, height: 344.0 };
const LIBRARY: Size = Size { width: 396.0, height: 154.0 + Rows::WORDS };

fn plan(mode: Mode, count: usize, face: Face, pointed: Option<usize>) -> Plan {
    Plan::new(&cover("of", mode, count), face, if face == Face::Home { HOME } else { LIBRARY }, pointed)
}

#[test]
fn home_shows_one_large_and_a_strip() {
    let six = plan(Mode::Interval, 9, Face::Home, None);
    let large = six.large.unwrap();
    assert!(six.tiles.len() == 5 && large.width == HOME.width && large.height > HOME.height * 0.7);
    assert!(six.tiles.iter().all(|tile| tile.y == large.max_y() + 3.0 && tile.max_y() == HOME.height));
    assert_eq!(six.tiles[4].max_x(), HOME.width);
    // The sun has its six lights, so it fills it as well.
    assert_eq!(plan(Mode::Sun, 1, Face::Home, None).tiles.len(), 5);
}

#[test]
fn few_pictures_leave_no_hole() {
    let one = plan(Mode::Interval, 1, Face::Home, None);
    assert_eq!((one.large, one.tiles.len()), (Some(Rect::new(0.0, 0.0, HOME.width, HOME.height)), 0));
    let three = plan(Mode::Interval, 3, Face::Home, None);
    let large = three.large.unwrap();
    assert!(three.tiles.len() == 2 && large.height == HOME.height && three.tiles[1].max_y() == HOME.height);
    assert!(three.tiles.iter().all(|tile| tile.x == large.max_x() + 3.0 && tile.max_x() == HOME.width));
    assert_eq!([three.index(500.0, 20.0), three.index(500.0, 300.0), three.index(20.0, 20.0)], [Some(1), Some(2), None]);
    assert_eq!(plan(Mode::Interval, 0, Face::Home, None), Plan::default());
    for count in 1..6 {
        let row = plan(Mode::Interval, count, Face::Library, None);
        assert!(row.tiles.len() == count.min(4) && row.tiles.last().unwrap().max_x() == LIBRARY.width);
        assert!(row.tiles.iter().all(|tile| tile.height == 154.0));
    }
}

#[test]
fn a_day_runs_over_one_picture() {
    let day = plan(Mode::Sun, 1, Face::Library, None);
    assert!(day.is_one && day.tiles.len() == 6);
    assert!(day.tiles.windows(2).all(|pair| pair[0].max_x() == pair[1].min_x()));
}

#[test]
fn the_one_pointed_at_widens_and_stays_under_the_pointer() {
    for x in (1..396).step_by(3).map(f64::from) {
        let mut held = plan(Mode::Interval, 6, Face::Library, None).index(x, 40.0);
        assert!(held.is_some());
        for _ in 0..4 {
            held = plan(Mode::Interval, 6, Face::Library, held).index(x, 40.0);
        }
        assert_eq!(plan(Mode::Interval, 6, Face::Library, held).index(x, 40.0), held);
    }
    let wide = plan(Mode::Interval, 6, Face::Library, Some(2));
    assert!(wide.tiles[2].width > wide.tiles[1].width * 1.8 && wide.tiles[3].max_x() == LIBRARY.width);
}

#[test]
fn only_the_strip_of_home_is_pointed_at() {
    let six = plan(Mode::Interval, 6, Face::Home, None);
    let low = HOME.height - 20.0;
    assert_eq!((six.index(10.0, low), six.index(540.0, low), six.index(10.0, 30.0)), (Some(1), Some(5), None));
    assert_eq!((six.index(-3.0, low), six.index(700.0, low)), (None, None));
    assert_eq!(plan(Mode::Interval, 1, Face::Home, None).index(10.0, low), None);
}

#[test]
fn words() {
    let says = |mode: Mode, count: usize, text: (&str, &str)| {
        let one = cover("of", mode, count).collection;
        assert_eq!((Words::rhythm(&one).as_str(), Words::facts(&one).as_str()), text);
    };
    says(Mode::Interval, 14, ("every 2 hours", "14 pictures, every 2 hours"));
    says(Mode::Interval, 1, ("1 picture", "1 picture"));
    says(Mode::Single, 14, ("one stays up", "14 pictures, one stays up"));
    says(Mode::Sun, 14, ("with the sun", "14 pictures, with the sun"));
    says(Mode::Sun, 1, ("with the sun", "1 picture, with the sun"));
    assert_eq!(Words::homes::<&str>(&[]), "in no collection");
    assert_eq!((Words::homes(&["A"]), Words::homes(&["A", "B"])), ("in A".into(), "in A and B".into()));
    assert_eq!(Words::homes(&["A", "B", "C", "D"]), "in A, B and 2 more");
}
