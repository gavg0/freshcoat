use freshcoat_kit::{Align, PosterLayout, Rect, Size, TextBlock};
use freshcoat_studio::text_geometry::{Guides, Handle, SIZES, Spot, aligned, caret, count, dragged, moved, offset, sized, within};

crate::tests! { [] [
    catches_on_the_middle, catches_an_edge_on_a_third, words_cannot_be_lost, a_corner_keeps_the_opposite_one,
    every_handle_stays_put_at_its_own_place, a_side_makes_anybody_wider_and_other_faces_looser, sizes_stay_in_range,
    another_alignment_keeps_the_place, a_click_on_the_caret_finds_its_place, the_caret_sits_at_the_edges_of_the_words,
    a_box_larger_than_the_picture_ends_at_its_edges,
] }

const DISPLAYS: [Size; 2] = [Size::new(3456.0, 2234.0), Size::new(3840.0, 1600.0)];

fn block(layout: PosterLayout) -> TextBlock {
    layout.block(None, None)
}

fn each(test: impl Fn(Size, TextBlock)) {
    for display in DISPLAYS {
        for layout in [PosterLayout::Stacked, PosterLayout::Centre, PosterLayout::Upright] {
            test(display, block(layout));
        }
    }
}

fn is_near(a: f64, b: f64, slack: f64) -> bool {
    (a - b).abs() < slack
}

fn catches_on_the_middle() {
    for display in DISPLAYS {
        let block = block(PosterLayout::Centre);
        let area = block.frame(display);
        let delta = Spot::new(0.5 - area.mid_x() + 0.004, 0.5 - area.mid_y() - 0.004);
        let (caught, guides) = moved(&block, delta, display, Spot::new(0.01, 0.01));
        assert_eq!(guides, Guides { x: Some(0.5), y: Some(0.5) });
        let after = caught.frame(display);
        assert!(is_near(after.mid_x(), 0.5, 0.002) && is_near(after.mid_y(), 0.5, 0.002));

        let (free, guides) = moved(&block, delta, display, Spot::default());
        assert!(guides == Guides::default() && is_near(free.frame(display).mid_x(), 0.504, 0.002));
    }
}

fn catches_an_edge_on_a_third() {
    let display = DISPLAYS[1];
    let block = TextBlock { size: 0.1, ..block(PosterLayout::Centre) };
    let third = 1.0 / 3.0;
    let delta = Spot::new(third - block.frame(display).x + 0.003, 0.0);
    let (caught, guides) = moved(&block, delta, display, Spot::new(0.006, 0.0));
    assert_eq!(guides, Guides { x: Some(third), y: None });
    assert!(is_near(caught.frame(display).x, third, 0.002));
}

fn words_cannot_be_lost() {
    each(|display, block| {
        for far in [5.0, -5.0] {
            let area = moved(&block, Spot::new(far, far), display, Spot::default()).0.frame(display);
            assert!(area.x < 1.0 && area.y < 1.0 && area.max_x() > 0.0 && area.max_y() > 0.0);
        }
    });
}

fn a_corner_keeps_the_opposite_one() {
    each(|display, block| {
        let area = block.frame(display);
        let small = dragged(&block, Handle::BottomRight, Spot::of(&area, Spot::new(0.7, 0.7)), display);
        let after = small.frame(display);
        assert!(is_near((small.size / block.size).into(), 0.7, 0.01));
        assert!(is_near(after.x, area.x, 0.002) && is_near(after.y, area.y, 0.002));
    });
}

fn every_handle_stays_put_at_its_own_place() {
    each(|display, block| {
        let area = block.frame(display);
        for handle in Handle::ALL {
            let after = dragged(&block, handle, Spot::of(&area, handle.unit()), display).frame(display);
            assert!(is_near(after.x, area.x, 0.004) && is_near(after.max_x(), area.max_x(), 0.004), "{handle:?}");
        }
    });
}

fn a_side_makes_anybody_wider_and_other_faces_looser() {
    let display = DISPLAYS[0];
    let anybody = TextBlock { size: 0.2, ..block(PosterLayout::Stacked) };
    let area = anybody.frame(display);
    let wide = dragged(&anybody, Handle::Right, Spot::new(area.x + area.width * 1.15, 0.0), display);
    assert!(wide.width > anybody.width && wide.size == anybody.size && wide.spacing == anybody.spacing);
    let after = wide.frame(display);
    assert!(is_near(after.x, area.x, 0.002) && is_near(after.width, area.width * 1.15, 0.01));

    let didot = TextBlock { size: 0.2, ..block(PosterLayout::Centre) };
    let area = didot.frame(display);
    let loose = dragged(&didot, Handle::Left, Spot::new(area.x - 0.05, 0.0), display);
    assert!(loose.spacing > didot.spacing && loose.width == didot.width);
    assert!(is_near(loose.frame(display).max_x(), area.max_x(), 0.002));
}

fn sizes_stay_in_range() {
    let block = block(PosterLayout::Stacked);
    assert_eq!(sized(&block, 9.0, DISPLAYS[0]).size, *SIZES.end());
    assert_eq!(dragged(&block, Handle::BottomRight, Spot::new(-3.0, -3.0), DISPLAYS[0]).size, *SIZES.start());
}

fn another_alignment_keeps_the_place() {
    for display in DISPLAYS {
        let block = block(PosterLayout::Stacked);
        let area = block.frame(display);
        for align in [Align::Center, Align::Right] {
            let after = aligned(&block, align, display).frame(display);
            assert!(is_near(after.x, area.x, 0.002) && is_near(after.y, area.y, 0.002));
        }
        let upright = aligned(&block, Align::Upright, display).frame(display);
        assert!(upright.x >= 0.0 && upright.max_x() <= 1.0 && upright.y >= 0.0 && upright.max_y() <= 1.0);
    }
}

fn a_click_on_the_caret_finds_its_place() {
    each(|display, block| {
        for letter in 0..=count(&block.words) {
            let place = caret(&block, letter, display);
            assert_eq!(offset(&block, Spot::new(place.mid_x(), place.mid_y()), display), letter);
        }
    });
}

fn the_caret_sits_at_the_edges_of_the_words() {
    let (display, block) = (DISPLAYS[0], block(PosterLayout::Centre));
    let area = block.frame(display);
    assert!(is_near(caret(&block, 0, display).x, area.x, 0.02));
    assert!(is_near(caret(&block, 99, display).x, area.max_x(), 0.02));
}

fn a_box_larger_than_the_picture_ends_at_its_edges() {
    let stage = Size::new(780.0, 504.0);
    assert_eq!(within(Rect::new(-20.0, 320.0, 860.0, 160.0), stage), Rect::new(0.0, 320.0, 780.0, 160.0));
    assert_eq!(within(Rect::new(100.0, 40.0, 200.0, 90.0), stage), Rect::new(100.0, 40.0, 200.0, 90.0));
    // Beside the picture its handles still lie on the edge.
    assert_eq!(within(Rect::new(800.0, 40.0, 200.0, 90.0), stage), Rect::new(780.0, 40.0, 0.0, 90.0));
}
