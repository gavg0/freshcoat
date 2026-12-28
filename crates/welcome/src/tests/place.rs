//! Sequences as macOS sends them: a gesture begins, moves about every 8 ms and ends; for a flick up to a second of momentum
//! follows, which looks like moving on. A wheel mouse sends notches and never begins or ends.

use crate::{
    place::{
        Fingers::{Down, Move, Up},
        Place,
        Scroll::{Notch, Points},
    },
    scene::LAST,
};

const HIGH: f32 = 900.0;
const TICK: f32 = 1.0 / 120.0;

/// A hand on the trackpad and the clock both live by.
struct Hand {
    place: Place,
    now: f64,
}

impl Hand {
    fn at(scene: usize) -> Self {
        let mut place = Place::new();
        place.go(scene);
        (0..2000).for_each(|_| place.step(TICK));
        Self { place, now: 100.0 }
    }

    fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds / TICK).round() as usize {
            self.now += f64::from(TICK);
            self.place.pause(self.now);
            self.place.step(TICK);
        }
    }

    fn send(&mut self, points: &[f32]) {
        for by in points {
            self.wait(TICK);
            self.place.scroll(Points(Move, [0.3, -by]), HIGH, self.now);
        }
    }

    fn down(&mut self) {
        self.place.scroll(Points(Down, [0.0, 0.0]), HIGH, self.now);
    }

    fn up(&mut self) {
        self.wait(TICK);
        self.place.scroll(Points(Up, [0.0, 0.0]), HIGH, self.now);
    }

    /// What macOS sends on its own after a flick: a second that dies away.
    fn momentum(&mut self, from: f32) {
        let mut by = from;
        for _ in 0..120 {
            self.send(&[by]);
            by *= 0.96;
        }
    }

    fn ends(&mut self) -> usize {
        self.wait(4.0);
        assert!(!self.place.is_moving());
        assert_eq!(self.place.at(), self.place.going() as f32);
        self.place.going()
    }
}

#[test]
fn a_slow_pull_moves_exactly_as_far_as_the_fingers() {
    let mut hand = Hand::at(1);
    hand.down();
    hand.send(&[4.5; 30]);
    // 135 of the 540 points that are a scene.
    assert!((hand.place.at() - 1.25).abs() < 1e-3, "{}", hand.place.at());
    assert!(hand.place.is_held());
    hand.wait(0.8);
    assert!((hand.place.at() - 1.25).abs() < 1e-3, "it stays under resting fingers");
    hand.up();
    assert_eq!(hand.ends(), 1);
}

#[test]
fn past_a_third_it_goes_on_and_words_know_before() {
    let mut hand = Hand::at(1);
    hand.down();
    hand.send(&[2.0; 10]);
    assert!(hand.place.is_told(1));
    hand.send(&[4.0; 10]);
    assert!(!hand.place.is_told(1) && !hand.place.is_told(2));
    hand.send(&[4.0; 50]);
    assert_eq!(hand.place.going(), 2);
    assert!(!hand.place.is_told(2), "it is still far");
    hand.send(&[4.0; 40]);
    assert!(hand.place.is_told(2));
    hand.wait(0.5);
    hand.up();
    assert_eq!(hand.ends(), 2);
}

#[test]
fn a_flick_with_a_second_of_momentum_is_one_scene() {
    let mut hand = Hand::at(1);
    hand.down();
    hand.send(&[2.0, 8.0, 15.0, 18.0, 20.0]);
    hand.up();
    assert_eq!(hand.place.going(), 2);
    hand.momentum(20.0);
    assert_eq!(hand.ends(), 2);
}

#[test]
fn a_flick_never_swings_over_and_never_turns_round() {
    let mut hand = Hand::at(1);
    hand.down();
    hand.send(&[30.0; 8]);
    hand.up();
    let mut last = hand.place.at();
    for _ in 0..400 {
        hand.wait(TICK);
        assert!(hand.place.at() >= last && hand.place.at() <= 2.0);
        last = hand.place.at();
    }
    assert_eq!(last, 2.0);
}

#[test]
fn turned_round_after_a_throw_it_never_gets_past_either_end() {
    for wait in 1..40 {
        for (scene, way) in [(LAST - 1, 1.0), (1, -1.0)] {
            let mut hand = Hand::at(scene);
            hand.down();
            hand.send(&[22.0 * way; 9]);
            hand.up();
            hand.wait(wait as f32 * TICK);
            if way > 0.0 {
                hand.place.back()
            } else {
                hand.place.next()
            }
            for _ in 0..200 {
                hand.wait(TICK);
                assert!((0.0..=LAST as f32).contains(&hand.place.at()), "at {} after {wait}", hand.place.at());
            }
        }
    }
}

#[test]
fn turned_round_just_before_an_end_it_doesnt_stand_there_first() {
    for wait in 1..60 {
        for (scene, way) in [(LAST - 1, 1.0), (1, -1.0)] {
            let mut hand = Hand::at(scene);
            hand.down();
            hand.send(&[22.0 * way; 9]);
            hand.up();
            hand.wait(wait as f32 * TICK);
            let is_there = |hand: &Hand| [0.0, LAST as f32].contains(&hand.place.at());
            if is_there(&hand) {
                continue;
            }
            hand.place.go(scene);
            for _ in 0..200 {
                hand.wait(TICK);
                assert!(!is_there(&hand), "it got to the end after {wait}");
            }
            assert_eq!(hand.ends(), scene);
        }
    }
}

#[test]
fn taken_back_to_a_scene_just_before_it_passes_that_one_it_stops_there() {
    for wait in 1..200 {
        let mut hand = Hand::at(1);
        hand.place.next();
        hand.place.next();
        hand.wait(wait as f32 * TICK);
        if hand.place.at() >= 2.0 {
            return;
        }
        hand.place.back();
        for _ in 0..200 {
            hand.wait(TICK);
            assert!(hand.place.at() <= 2.0, "at {} after {wait}", hand.place.at());
        }
        assert_eq!(hand.ends(), 2);
    }
    panic!("it never got past");
}

#[test]
fn fingers_that_come_after_quick_presses_start_where_the_window_is() {
    for presses in 2..=3 {
        let mut hand = Hand::at(0);
        for _ in 0..presses {
            hand.place.next();
            hand.wait(0.1);
        }
        let before = hand.place.at();
        hand.down();
        hand.send(&[1.0]);
        assert!((hand.place.at() - before).abs() < 0.1, "from {before} to {}", hand.place.at());
    }
}

#[test]
fn two_flicks_in_a_row_are_two_scenes() {
    let mut hand = Hand::at(1);
    for _ in 0..2 {
        hand.down();
        hand.send(&[4.0, 12.0, 18.0, 18.0]);
        hand.up();
        hand.send(&[17.0; 12]);
    }
    assert_eq!(hand.place.going(), 3);
    let before = hand.place.at();
    hand.wait(TICK);
    assert!(hand.place.at() - before < 0.1, "nothing jumps");
    assert_eq!(hand.ends(), 3);
}

#[test]
fn pulled_there_and_thrown_back_it_is_where_it_was() {
    let mut hand = Hand::at(2);
    hand.down();
    hand.send(&[10.0; 30]);
    assert!(hand.place.at() > 2.5);
    hand.send(&[-14.0; 8]);
    hand.up();
    assert_eq!(hand.ends(), 2);
}

#[test]
fn one_gesture_gets_no_further_than_one_scene() {
    let mut hand = Hand::at(2);
    hand.down();
    hand.send(&[25.0; 200]);
    assert_eq!(hand.place.at(), 3.0);
    hand.send(&[-25.0; 400]);
    assert_eq!(hand.place.at(), 1.0);
    hand.up();
    assert_eq!(hand.ends(), 1);
}

#[test]
fn both_ends_hold() {
    for (scene, way) in [(0, -20.0), (LAST, 20.0)] {
        let mut hand = Hand::at(scene);
        hand.down();
        hand.send(&[way; 20]);
        assert_eq!(hand.place.at(), scene as f32);
        hand.up();
        assert_eq!(hand.ends(), scene);
    }
}

#[test]
fn sideways_is_as_good_and_a_crooked_pull_counts_one_way() {
    let mut hand = Hand::at(1);
    hand.down();
    for _ in 0..20 {
        hand.now += f64::from(TICK);
        hand.place.scroll(Points(Move, [-5.4, 2.0]), HIGH, hand.now);
    }
    assert!((hand.place.at() - 1.2).abs() < 1e-3, "{}", hand.place.at());
}

#[test]
fn fingers_that_only_rest_stop_nothing() {
    let mut hand = Hand::at(1);
    hand.place.next();
    hand.wait(0.3);
    hand.down();
    let before = hand.place.at();
    hand.wait(0.2);
    assert!(hand.place.at() > before);
    // They are lifted again: macOS calls that cancelled, which arrives as a move by nothing.
    hand.place.scroll(Points(Move, [0.0, 0.0]), HIGH, hand.now);
    assert_eq!(hand.ends(), 2);
}

#[test]
fn a_notch_is_a_scene_and_a_smooth_wheel_turns_once_a_push() {
    let mut hand = Hand::at(0);
    for scene in 1..=3 {
        hand.place.scroll(Notch([0.0, -0.1]), HIGH, hand.now);
        hand.wait(0.2);
        assert_eq!(hand.place.going(), scene);
    }
    hand.place.scroll(Notch([0.0, 3.0]), HIGH, hand.now);
    assert_eq!(hand.ends(), 2);
    hand.send(&[6.0; 40]);
    assert_eq!(hand.place.going(), 3);
    hand.wait(1.0);
    hand.send(&[-6.0; 40]);
    assert_eq!(hand.ends(), 2);
}

#[test]
fn a_smooth_wheel_turned_round_in_one_go_goes_back() {
    let mut hand = Hand::at(1);
    hand.send(&[6.0; 15]);
    assert_eq!(hand.place.going(), 2);
    // A hand that trembles isn't one that turns round, and the push is still the same.
    hand.send(&[-2.0, 6.0, 6.0, -2.0, -2.0, 6.0, 6.0, 6.0, 6.0, 6.0]);
    assert_eq!(hand.place.going(), 2);
    hand.send(&[-6.0; 15]);
    assert_eq!(hand.place.going(), 1);
    hand.send(&[6.0; 15]);
    assert_eq!(hand.ends(), 2);
}

#[test]
fn a_wheel_after_fingers_that_only_rested_is_a_wheel() {
    let lifted = |hand: &mut Hand| {
        hand.down();
        hand.wait(0.1);
        hand.place.scroll(Points(Move, [0.0, 0.0]), HIGH, hand.now);
    };
    let mut hand = Hand::at(1);
    lifted(&mut hand);
    assert!(!hand.place.let_go(hand.now), "nothing was pulled");
    hand.send(&[6.0; 5]);
    assert!(!hand.place.is_held() && hand.place.going() == 2, "after the mouse moved");
    let mut hand = Hand::at(1);
    lifted(&mut hand);
    hand.wait(1.0);
    hand.send(&[6.0; 5]);
    assert!(!hand.place.is_held() && hand.place.going() == 2, "after a while");
    let mut hand = Hand::at(1);
    lifted(&mut hand);
    hand.wait(1.0);
    assert!(!hand.place.trails(Points(Move, [0.0, -6.0]), hand.now), "it is for what comes after");
    // Fingers that rest for long and then move say so first.
    let mut hand = Hand::at(1);
    hand.down();
    hand.wait(3.0);
    hand.down();
    hand.send(&[4.5; 30]);
    assert!(hand.place.is_held() && (hand.place.at() - 1.25).abs() < 1e-3);
}

#[test]
fn five_quick_presses_get_to_the_end_without_a_jump() {
    let mut hand = Hand::at(0);
    let (mut last, mut speed) = (0.0, 0.0);
    let mut seconds = 0.0;
    while hand.place.at() < LAST as f32 {
        if seconds < 0.8 && ((seconds / TICK) as usize).is_multiple_of(16) {
            hand.place.next();
        }
        hand.wait(TICK);
        seconds += TICK;
        let now = (hand.place.at() - last) / TICK;
        assert!(now >= -1e-3 && (now - speed).abs() < 0.6, "from {speed} to {now}");
        (last, speed) = (hand.place.at(), now);
        assert!(seconds < 4.0);
    }
    assert_eq!(hand.ends(), LAST);
}

#[test]
fn back_in_the_middle_of_a_way_turns_round() {
    let mut hand = Hand::at(1);
    hand.place.next();
    hand.wait(0.5);
    let before = hand.place.at();
    hand.place.back();
    hand.wait(TICK);
    assert!((hand.place.at() - before).abs() < 0.03);
    assert_eq!(hand.ends(), 1);
}

#[test]
fn the_window_can_lose_the_fingers() {
    let mut hand = Hand::at(1);
    hand.down();
    hand.send(&[6.0; 50]);
    hand.wait(1.0);
    hand.place.let_go(hand.now);
    assert_eq!(hand.ends(), 2);
}

#[test]
fn a_key_or_the_button_in_the_middle_of_a_pull_is_the_same_scene() {
    for (pulled, long) in [(20, 0.0), (20, 0.5), (60, 0.0), (100, 0.0), (20, 3.0)] {
        let mut hand = Hand::at(1);
        hand.down();
        hand.send(&vec![4.0; pulled]);
        hand.place.next();
        hand.wait(long);
        hand.send(&[8.0; 100]);
        hand.up();
        hand.momentum(20.0);
        assert_eq!(hand.ends(), 2, "{pulled} {long}");
    }
}

#[test]
fn a_key_against_a_pull_takes_it_back() {
    let mut hand = Hand::at(2);
    hand.down();
    hand.send(&[5.0; 60]);
    assert_eq!(hand.place.going(), 3);
    hand.place.back();
    hand.send(&[5.0; 60]);
    hand.up();
    assert_eq!(hand.ends(), 2);
}

#[test]
fn a_pull_that_never_ends_settles_by_itself() {
    for (points, scene) in [(100.0, 1), (300.0, 2), (-300.0, 0)] {
        let mut hand = Hand::at(1);
        hand.down();
        hand.send(&[points / 50.0; 50]);
        // What macOS calls cancelled arrives as a move by nothing.
        hand.place.scroll(Points(Move, [0.0, 0.0]), HIGH, hand.now);
        assert_eq!(hand.ends(), scene);
        // And the next gesture is a whole one again.
        hand.down();
        hand.send(&[6.0; 60]);
        hand.up();
        assert_eq!(hand.ends(), scene + 1);
    }
}

#[test]
fn a_new_gesture_doesnt_wait_for_the_end_of_a_lost_one() {
    let mut hand = Hand::at(1);
    hand.down();
    hand.send(&[6.0; 90]);
    assert_eq!(hand.place.at(), 2.0);
    hand.wait(0.2);
    hand.down();
    hand.send(&[6.0; 60]);
    hand.up();
    assert_eq!(hand.ends(), 3);
}

#[test]
fn fingers_that_move_on_after_a_pause_get_no_further_than_their_scene() {
    let mut hand = Hand::at(1);
    hand.down();
    hand.send(&[6.0; 50]);
    hand.wait(3.0);
    assert_eq!(hand.place.at(), 2.0);
    hand.send(&[6.0; 200]);
    assert_eq!(hand.place.at(), 2.0);
    // They still have it, also to take it back.
    hand.send(&[-6.0; 80]);
    assert!((1.0..1.2).contains(&hand.place.at()), "{}", hand.place.at());
    hand.up();
    assert_eq!(hand.ends(), 1);
}

#[test]
fn two_short_pulls_are_one_scene_at_most() {
    let mut hand = Hand::at(1);
    for _ in 0..2 {
        hand.down();
        hand.send(&[2.0; 60]);
        hand.wait(0.1);
        hand.up();
    }
    assert!(hand.ends() <= 2);
}

#[test]
fn momentum_after_a_key_moves_nothing() {
    let mut hand = Hand::at(1);
    hand.down();
    hand.send(&[4.0, 12.0, 18.0, 18.0]);
    hand.up();
    hand.send(&[17.0; 10]);
    hand.place.next();
    // The Mac was busy with something else for a moment.
    hand.wait(0.5);
    hand.momentum(16.0);
    assert_eq!(hand.ends(), 3);
}

#[test]
fn whoever_comes_after_gets_new_gestures_but_not_the_rest_of_an_old_one() {
    let mut hand = Hand::at(1);
    let trails = |hand: &mut Hand, scroll| hand.place.trails(scroll, hand.now);
    hand.down();
    hand.send(&[6.0; 10]);
    assert!(trails(&mut hand, Points(Move, [0.0, -6.0])));
    assert!(trails(&mut hand, Points(Up, [0.0, 0.0])));
    assert!(trails(&mut hand, Points(Move, [0.0, -6.0])), "its momentum");
    assert!(!trails(&mut hand, Notch([0.0, -1.0])));
    assert!(!trails(&mut hand, Points(Down, [0.0, 0.0])));
    assert!(!trails(&mut hand, Points(Move, [0.0, -6.0])));
}
