use std::sync::Arc;

use freshcoat_kit::{Palette, Recipe, ShapeKind};
use freshcoat_render::{Bend, Face, Passage, Way};

use crate::{
    page::Cut,
    scene::{Said, WAYS},
};

fn picture(seed: usize) -> Face {
    Face::Picture(Arc::new(Recipe::shaped(ShapeKind::Pour, [], Palette::RING.colors).with_seed(seed as f32)))
}

fn passage(to: usize, done: f32) -> Passage {
    Passage { to: picture(to), way: Way::Melt, done, at: [0.5, 0.5] }
}

fn said(face: Face, change: Option<Passage>) -> Said {
    let (title, line, bend) = (Vec::new(), "".into(), Bend::default());
    Said { title, line, face, change, catches: false, bend, pace: 1.0, button: None, top: 0.0, is_moving: false }
}

fn shot(cut: &mut Cut, at: f32, all: &[(usize, Said)]) -> (Face, Option<(Face, Way, f32)>, bool) {
    let shot = cut.shot(at, all, |_, _, _| None);
    (shot.face, shot.passage.map(|passage| (passage.to, passage.way, passage.done)), cut.catches)
}

#[test]
fn between_two_scenes_one_picture_turns_into_the_other() {
    let mut cut = Cut::default();
    let all = [(1, said(picture(1), None)), (2, said(picture(2), None))];
    assert_eq!(shot(&mut cut, 1.25, &all), (picture(1), Some((picture(2), WAYS[1], 0.25)), false));
    assert_eq!(shot(&mut cut, 1.0, &all[..1]), (picture(1), None, false));
}

#[test]
fn a_running_change_is_held_when_the_window_leaves_and_goes_on_when_it_comes_back() {
    let mut cut = Cut::default();
    let running = [(1, said(picture(1), Some(passage(7, 0.5)))), (2, said(picture(2), None))];
    assert_eq!(shot(&mut cut, 1.0, &running[..1]), (picture(1), Some((picture(7), Way::Melt, 0.5)), false));
    assert_eq!(shot(&mut cut, 1.1, &running), (Face::Held, Some((picture(2), WAYS[1], 0.100000024)), true));
    assert!(!cut.shot(1.3, &running, |_, _, _| None).passage.is_none() && !cut.catches, "one frame for the whole way");
    // Back: the same frame goes on into the picture it was on its way to, from its beginning to its end.
    assert_eq!(shot(&mut cut, 1.0, &running[..1]), (Face::Held, Some((picture(7), Way::Melt, 0.0)), false));
    let later = [(1, said(picture(1), Some(passage(7, 0.75))))];
    assert_eq!(shot(&mut cut, 1.0, &later), (Face::Held, Some((picture(7), Way::Melt, 0.5)), false));
    assert_eq!(shot(&mut cut, 1.0, &[(1, said(picture(7), None))]), (picture(7), None, false));
}

#[test]
fn paint_that_hangs_across_the_window_runs_on_and_back_to_where_it_hung() {
    let mut cut = Cut::default();
    let coat = Passage { way: Way::Coat, ..passage(1, 0.5) };
    let all = [(0, said(Face::Grey, Some(coat))), (1, said(picture(1), None))];
    let ways: Vec<_> = [0.0, 0.5, 0.9, 0.0].map(|at| shot(&mut cut, at, &all)).into_iter().collect();
    for ((face, change, catches), done) in ways.into_iter().zip([0.5, 0.75, 0.95, 0.5]) {
        let (to, way, at) = change.expect("it runs");
        assert_eq!((face, to, way, catches), (Face::Grey, picture(1), Way::Coat, false));
        assert!((at - done).abs() < 1e-5, "{at} {done}");
    }
}

#[test]
fn it_is_held_towards_the_scene_before_too() {
    let mut cut = Cut::default();
    let all = [(0, said(picture(3), None)), (1, said(picture(1), Some(passage(7, 0.5))))];
    assert_eq!(shot(&mut cut, 0.9, &all), (picture(3), Some((Face::Held, WAYS[0], 0.9)), true));
}

#[test]
fn every_change_over_a_running_one_catches_a_frame_of_its_own() {
    let mut cut = Cut::default();
    let mut at_rest = |face: Face, to: usize, done: f32| shot(&mut cut, 1.0, &[(1, said(face, Some(passage(to, done))))]).2;
    assert!(!at_rest(picture(1), 2, 0.0));
    assert!(!at_rest(picture(1), 2, 0.3));
    assert!(at_rest(Face::Held, 3, 0.0));
    assert!(!at_rest(Face::Held, 3, 0.2));
    assert!(at_rest(Face::Held, 4, 0.0));
}

#[test]
fn a_scene_can_ask_for_a_new_frame_under_strips_of_its_own() {
    let mut cut = Cut::default();
    let strips = || Face::Strips(Box::new(Face::Held), Vec::new());
    for catches in [false, true, false] {
        assert_eq!(shot(&mut cut, 5.0, &[(5, Said { catches, ..said(strips(), None) })]), (strips(), None, catches));
    }
}

#[test]
fn a_scene_nobody_can_come_back_to_hangs_on_to_nothing() {
    let mut cut = Cut::default();
    let running = [(1, said(picture(1), Some(passage(7, 0.5)))), (2, said(picture(2), None))];
    _ = shot(&mut cut, 1.5, &running);
    assert_eq!(shot(&mut cut, 2.0, &[(2, said(picture(2), None))]).0, picture(2));
    let again = [(1, said(picture(7), None)), (2, said(picture(2), None))];
    assert_eq!(shot(&mut cut, 1.9, &again).0, picture(7));
}

#[test]
fn neither_does_one_passed_through_without_a_stop() {
    let mut cut = Cut::default();
    let last = || (2, said(picture(2), None));
    _ = shot(&mut cut, 1.5, &[(1, said(picture(1), Some(passage(7, 0.5)))), last()]);
    _ = shot(&mut cut, 2.01, &[last(), (3, said(picture(3), None))]);
    assert_eq!(shot(&mut cut, 1.99, &[(1, said(picture(7), None)), last()]).0, picture(7));
}
