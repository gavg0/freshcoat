use crate::{
    Tool,
    layout::{BAR, Foot, GAP, Row, Side, Stage},
    tools::aim::Aim,
};

const SIZES: [(f32, f32); 4] = [(900.0, 600.0), (1440.0, 900.0), (1728.0, 1080.0), (2560.0, 1080.0)];
/// As wide as the buttons are: Shuffle's three, the Studio's with a photo and without one, the Library's.
const BUTTONS: [(Tool, f32); 5] =
    [(Tool::Shuffle, 416.0), (Tool::Studio, 455.0), (Tool::Studio, 285.0), (Tool::Library, 330.0), (Tool::Library, 400.0)];

fn stages() -> impl Iterator<Item = Stage> {
    SIZES.into_iter().map(|(width, height)| Stage::new(width, height))
}

#[test]
fn it_has_the_sizes_of_the_sketch() {
    let stage = Stage::new(1728.0, 1080.0);
    // The sketch is a point off here and there.
    assert!((stage.height - 584.0).abs() <= 1.0 && (stage.strip - 327.0).abs() <= 1.0 && (stage.open - 1068.0).abs() <= 2.0, "{stage:?}");
}

#[test]
fn the_tools_fill_the_width_at_every_moment() {
    for stage in stages() {
        for shares in [[1.0, 0.0, 0.0], [0.3, 0.6, 0.1], [-0.04, 1.06, -0.02]] {
            let places = stage.places(shares);
            let [_, _, (left, width)] = places;
            assert!((left + width - stage.width).abs() < 0.01, "{places:?}");
            assert!(places.windows(2).all(|two| (two[0].0 + two[0].1 + GAP - two[1].0).abs() < 0.01));
        }
        for tool in Tool::ALL {
            let shares = Tool::ALL.map(|one| f32::from(one == tool));
            assert_eq!(stage.places(shares)[tool.index()], (stage.open_left(tool), stage.open));
        }
    }
}

/// Upper and lower edge of the name with what stands over it, from the tool's upper edge.
fn words(stage: &Stage, foot: &Foot, tool: Tool) -> (f32, f32) {
    let line = if tool == Tool::Library { 32.0 + if foot.is_above { 15.0 } else { 22.0 } } else { 0.0 };
    let low = stage.height - foot.name_bottom;
    (low - 0.775 * foot.name - line, low)
}

#[test]
fn nothing_lies_over_anything() {
    for stage in stages() {
        let buttons = (stage.height - Stage::BOTTOM - Stage::BUTTON, stage.height - Stage::BOTTOM);
        for (tool, wide) in BUTTONS {
            let foot = stage.foot(wide);
            let (top, low) = words(&stage, &foot, tool);
            assert!(wide + 2.0 * Stage::LEFT <= stage.open, "{tool:?} {stage:?}");
            if foot.is_above {
                assert!(low <= buttons.0, "{tool:?} {stage:?} {foot:?}");
            } else {
                assert!(foot.room >= 300.0 && Stage::LEFT + foot.room + wide + Stage::LEFT <= stage.open);
            }
            let side = match tool {
                Tool::Studio => stage.panel(),
                Tool::Library => stage.next(),
                Tool::Shuffle => continue,
            };
            let bottom = side.top + side.height;
            assert!(side.right + side.width <= stage.open && bottom < buttons.0, "{tool:?} {stage:?} {side:?}");
            // Beside each other they may share a height.
            let is_beside = Stage::LEFT + foot.room.min(foot.name * 5.5) < stage.open - side.right - side.width;
            assert!(is_beside || bottom <= top, "{tool:?} {stage:?}: {bottom} and {top}");
        }
    }
}

#[test]
fn the_next_three_fit_their_panel() {
    for stage in stages() {
        let side = stage.next();
        let wide = (side.width - 2.0 * Side::PAD - 2.0 * Side::GAP) / 3.0;
        assert!(wide >= 60.0 && wide * 0.625 + 2.0 * Side::PAD < side.height);
    }
}

#[test]
fn the_thin_row_fits_between_the_lights_and_the_gear() {
    for (width, _) in SIZES.into_iter().chain([(1259.0, 700.0), (1260.0, 700.0)]) {
        let row = Row::new(width);
        let names: f32 =
            Tool::ALL.iter().map(|tool| freshcoat_ui::poster_width(tool.title(), row.name, freshcoat_ui::poster::WIDE) + row.apart).sum();
        let filters = if row.is_tight { 236.0 } else { 316.0 };
        let colours = 8.0 * row.dot + 7.0 * row.gap;
        assert!(freshcoat_ui::lights::END + Row::AWAY + names + 4.0 + filters + 12.0 <= width - row.gear - colours, "{width}: {names}");
    }
}

#[test]
fn the_row_stays_once_the_tools_are_gone() {
    let stage = Stage::new(1728.0, 1080.0);
    assert_eq!(Row::stand(&stage, 0.0), (Row::top(&stage), 0.0));
    let (top, much) = Row::stand(&stage, 2000.0);
    assert!(much == 1.0 && top + Row::HEIGHT < BAR && top + Row::HEIGHT / 2.0 == freshcoat_ui::lights::LINE);
    // It never jumps: a point further it is at most a point higher.
    let all: Vec<f32> = (0..1200).map(|y| Row::stand(&stage, y as f32).0).collect();
    assert!(all.windows(2).all(|two| (0.0..=1.0).contains(&(two[0] - two[1]))));
}

#[test]
fn the_window_keeps_its_corners() {
    let stage = Stage::new(1728.0, 1080.0);
    assert_eq!(stage.at(40.0, 30.0, Tool::Shuffle), None);
    assert_eq!(stage.at(1700.0, 30.0, Tool::Shuffle), None);
    assert_eq!(stage.at(1700.0, 300.0, Tool::Shuffle), Some(Tool::Library));
    assert_eq!(stage.at(1700.0, stage.height + 1.0, Tool::Shuffle), None);
}

/// A pointer that goes from one place to another in so many seconds, with Shuffle open and Studio from 0 to 330, Library from 1400.
struct Hand {
    aim: Aim,
    at: (f32, f32),
    now: f64,
    is_free: bool,
}

impl Hand {
    fn new(x: f32, y: f32) -> Self {
        let mut hand = Self { aim: Aim::default(), at: (x, y), now: 1.0, is_free: true };
        hand.go(x, y, 0.0);
        hand
    }

    fn go(&mut self, x: f32, y: f32, seconds: f64) -> Option<Tool> {
        let steps = ((seconds / 0.008).round() as usize).max(1);
        let from = self.at;
        let mut meant = None;
        for step in 1..=steps {
            let share = step as f32 / steps as f32;
            self.at = (from.0 + (x - from.0) * share, from.1 + (y - from.1) * share);
            self.now += seconds / steps as f64;
            let over = Stage::new(1728.0, 1080.0).at(self.at.0, self.at.1, Tool::Shuffle);
            meant = meant.or(self.aim.moved(self.at, over, Tool::Shuffle, self.is_free, self.now));
        }
        meant
    }

    fn rest(&mut self, seconds: f64) -> Option<Tool> {
        self.now += seconds;
        self.aim.waited(Tool::Shuffle, self.is_free, self.now)
    }
}

#[test]
fn resting_opens() {
    let mut hand = Hand::new(200.0, 700.0);
    assert_eq!(hand.go(200.0, 400.0, 0.2), None);
    assert_eq!(hand.rest(0.05), None);
    assert_eq!(hand.rest(0.05), Some(Tool::Studio));
}

#[test]
fn passing_down_or_up_opens_nothing_at_any_speed() {
    for seconds in [0.05, 0.3, 1.0, 3.0] {
        let mut hand = Hand::new(200.0, 80.0);
        assert_eq!(hand.go(230.0, 900.0, seconds), None, "{seconds} s down");
        assert_eq!(hand.go(200.0, 80.0, seconds), None, "{seconds} s up");
    }
}

#[test]
fn coming_in_from_the_side_opens_at_once() {
    let mut hand = Hand::new(500.0, 300.0);
    assert_eq!(hand.go(320.0, 310.0, 0.1), Some(Tool::Studio));
    let mut hand = Hand::new(1300.0, 300.0);
    assert_eq!(hand.go(1420.0, 310.0, 0.1), Some(Tool::Library));
}

#[test]
fn moving_sideways_in_it_opens() {
    let mut hand = Hand::new(100.0, 700.0);
    assert_eq!(hand.go(100.0, 400.0, 0.1), None);
    assert_eq!(hand.go(150.0, 405.0, 0.06), Some(Tool::Studio));
}

#[test]
fn the_open_one_means_nothing() {
    let mut hand = Hand::new(600.0, 300.0);
    assert_eq!((hand.go(900.0, 300.0, 0.3), hand.rest(1.0)), (None, None));
}

#[test]
fn something_in_hand_opens_nothing() {
    let mut hand = Hand::new(500.0, 300.0);
    hand.is_free = false;
    assert_eq!((hand.go(200.0, 300.0, 0.2), hand.rest(1.0)), (None, None));
}

#[test]
fn scrolling_opens_nothing() {
    let mut hand = Hand::new(200.0, 300.0);
    hand.aim.scrolled(hand.now);
    assert_eq!((hand.go(203.0, 300.0, 0.05), hand.rest(0.05)), (None, None));
}

#[test]
fn after_a_key_it_has_to_move_again() {
    let mut hand = Hand::new(200.0, 300.0);
    hand.aim.sleep();
    assert_eq!((hand.rest(2.0), hand.go(202.0, 300.0, 0.02), hand.rest(1.0)), (None, None, None));
    hand.go(230.0, 300.0, 0.05);
    assert_eq!(hand.rest(0.1), Some(Tool::Studio));
}
