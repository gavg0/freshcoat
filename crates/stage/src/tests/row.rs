use super::*;

const HIGH: f32 = 112.0;

#[test]
fn equal_tiles_fill_the_room() {
    for count in [5, 7, 10, 12] {
        let row = Row::new(count, 1376.0, HIGH);
        assert!((row.length() - 1376.0).abs() < 0.01, "{count}");
    }
}

#[test]
fn few_stay_narrower_than_the_room_and_many_go_beyond_it() {
    assert_eq!(Row::new(1, 1376.0, HIGH).width, HIGH * WIDE);
    assert_eq!(Row::new(0, 1376.0, HIGH).length(), 0.0);
    assert!(Row::new(40, 1376.0, HIGH).length() > 3000.0);
}

#[test]
fn a_point_finds_its_tile() {
    let row = Row::new(10, 1376.0, HIGH);
    for index in 0..10 {
        assert_eq!(row.tile_at(row.left(index as f32) + 1.0), Some(index));
        assert_eq!(row.tile_at(row.left(index as f32) + row.width - 1.0), Some(index));
        assert_eq!(row.tile_at(row.left(index as f32) + row.width + 3.0), None);
    }
    assert_eq!([row.tile_at(-1.0), row.tile_at(1390.0)], [None, None]);
}

#[test]
fn a_gap_opens_under_the_hand() {
    for others in [0, 1, 2, 9, 40] {
        let row = Row::new(others + 1, 1376.0, HIGH);
        for x in (0..row.length() as i32).step_by(7) {
            let gap = row.gap_at(x as f32);
            let left = row.left(gap as f32);
            assert!((left..=left + row.pitch()).contains(&(x as f32)));
        }
    }
}

#[test]
fn every_position_can_be_reached() {
    let row = Row::new(13, 1376.0, HIGH);
    let mut found: Vec<usize> = (-200..2000).map(|x| row.gap_at(x as f32)).collect();
    found.dedup();
    assert_eq!(found, (0..13).collect::<Vec<_>>());
    assert_eq!(Row::new(1, 1376.0, HIGH).gap_at(900.0), 0);
}

#[test]
fn the_others_make_room() {
    assert_eq!([0, 1, 2, 3].map(|index| beside(index, Some(1))), [0, 2, 3, 4]);
    assert_eq!([0, 1].map(|index| beside(index, None)), [0, 1]);
}

#[test]
fn a_row_scrolls_near_its_ends_only() {
    assert_eq!(pull(700.0, 1376.0), 0.0);
    assert!(pull(4.0, 1376.0) < -700.0 && pull(1370.0, 1376.0) > 700.0);
}
