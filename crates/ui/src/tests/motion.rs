use std::time::{Duration, Instant};

use crate::motion::{FADE, Follow, HOVER, Many, Motion, PRESS, Presence, SNAPPY, SOFT, SPRING, smoothstep};

const FRAME: f32 = 1.0 / 120.0;

/// Seconds until it stands still, and the furthest it got on the way.
fn run(follow: &mut Follow, dt: f32) -> (f32, f32) {
    let (mut gone, mut furthest) = (0.0, follow.at());
    while follow.is_moving() {
        furthest = f32::max(furthest, follow.step(dt));
        gone += dt;
        assert!(gone < 10.0, "never settles: {follow:?}");
    }
    (gone, furthest)
}

#[test]
fn everything_settles_exactly_on_its_target() {
    for motion in [SPRING, SNAPPY, SOFT, FADE, PRESS] {
        for to in [1.0, -340.0, 0.02, 12_000.0] {
            let mut follow = Follow::new(0.0, motion);
            follow.to(to);
            let (seconds, _) = run(&mut follow, FRAME);
            assert_eq!((follow.at(), follow.speed()), (to, 0.0), "{motion:?}");
            assert!(seconds < 2.5, "{motion:?} takes {seconds} s to {to}");
        }
    }
}

#[test]
fn springs_swing_over_by_their_damping_and_eases_never() {
    for motion in [SPRING, SNAPPY, SOFT] {
        let Motion::Spring { damping, .. } = motion else { unreachable!() };
        let mut follow = Follow::new(0.0, motion);
        follow.to(1.0);
        let over = run(&mut follow, 1.0 / 1000.0).1 - 1.0;
        let expected = (-std::f32::consts::PI * damping / (1.0 - damping * damping).sqrt()).exp();
        assert!((over - expected).abs() < 1e-3, "{motion:?}: {over} instead of {expected}");
    }
    for motion in [FADE, PRESS] {
        let mut follow = Follow::new(0.0, motion);
        follow.to(1.0);
        assert!(run(&mut follow, 1.0 / 1000.0).1 <= 1.0 + 1e-5);
    }
}

#[test]
fn dropped_frames_land_where_it_would_have_been() {
    for motion in [SPRING, SNAPPY, SOFT, FADE, PRESS] {
        let (mut smooth, mut late) = (Follow::new(10.0, motion), Follow::new(10.0, motion));
        smooth.to(250.0);
        late.to(250.0);
        for frames in [1, 9, 3, 1, 6] {
            for _ in 0..frames {
                smooth.step(FRAME);
            }
            late.step(FRAME * frames as f32);
            assert!((smooth.at() - late.at()).abs() < 0.05, "{motion:?}: {} and {}", smooth.at(), late.at());
        }
    }
}

#[test]
fn the_clock_starts_with_the_first_frame() {
    let start = Instant::now();
    let after = |ms: u64| start + Duration::from_millis(ms);
    let mut follow = Follow::new(0.0, SNAPPY);
    assert_eq!(follow.at_time(start), 0.0);
    // Stood still for a minute: the way isn't half over with its first frame.
    follow.to(100.0);
    assert_eq!(follow.at_time(after(60_000)), 0.0);
    let first = follow.at_time(after(60_008));
    assert!(first > 0.0 && first < 5.0, "{first}");

    // A target that changes on the way keeps the clock running.
    let before = follow.at_time(after(60_100));
    follow.to(40.0);
    let same = follow.at_time(after(60_100));
    assert_eq!(before, same);
    assert_ne!(follow.at_time(after(60_108)), before);

    let mut whole = Follow::new(0.0, SNAPPY);
    whole.to(100.0);
    whole.at_time(start);
    whole.at_time(after(30_000));
    assert!(!whole.is_moving(), "a frame half a minute late is there");
}

#[test]
fn a_new_target_on_the_way_goes_on_at_the_same_speed() {
    for motion in [SPRING, FADE] {
        let mut follow = Follow::new(0.0, motion);
        follow.to(1.0);
        follow.step(0.08);
        let (at, speed) = (follow.at(), follow.speed());
        assert!(speed > 1.0);
        follow.to(0.0);
        assert_eq!((follow.at(), follow.speed()), (at, speed));
        follow.step(0.001);
        assert!((follow.at() - at - speed * 0.001).abs() < 1e-3, "{motion:?} jumps");
        run(&mut follow, FRAME);
        assert_eq!(follow.at(), 0.0);
    }
}

#[test]
fn a_shift_keeps_the_target_and_a_push_comes_back() {
    let mut follow = Follow::new(0.0, SNAPPY);
    follow.shift(-80.0);
    assert_eq!((follow.at(), follow.target()), (-80.0, 0.0));
    run(&mut follow, FRAME);
    assert_eq!(follow.at(), 0.0);

    follow.push(600.0);
    assert!(run(&mut follow, FRAME).1 > 10.0);
    assert_eq!(follow.at(), 0.0);
}

#[test]
fn nonsense_changes_nothing() {
    let mut follow = Follow::new(3.0, SPRING);
    follow.to(f32::NAN);
    follow.to(f32::INFINITY);
    assert!(!follow.is_moving());
    follow.to(5.0);
    follow.step(-1.0);
    follow.step(0.0);
    assert_eq!(follow.at(), 3.0);
    follow.snap(9.0);
    assert!(!follow.is_moving() && follow.at() == 9.0);
}

#[test]
fn a_presence_is_gone_only_after_its_way_out() {
    let mut own = Presence::entering(FADE);
    assert!(own.is_shown() && !own.is_gone());
    while own.is_moving() {
        own.step(FRAME);
    }
    assert_eq!(own.step(FRAME), 1.0);
    own.toggle();
    assert!(!own.is_shown() && !own.is_gone(), "still to be drawn");
    own.step(0.1);
    own.show(true);
    assert!(!own.is_gone(), "comes back from the middle");
    own.show(false);
    let mut least = 1.0_f32;
    while !own.is_gone() {
        least = least.min(own.step(FRAME));
    }
    assert_eq!(least, 0.0);

    let mut springy = Presence::new(true, SOFT);
    springy.show(false);
    while !springy.is_gone() {
        assert!(springy.step(FRAME) >= 0.0);
    }
}

#[test]
fn many_forget_what_has_left() {
    let mut many = Many::new(FADE);
    many.enter("a", 0.0, 1.0);
    many.to("b", 1.0);
    many.snap("c", 1.0);
    assert_eq!((many.at(&"a"), many.at(&"b")), (Some(0.0), Some(1.0)));
    many.step(0.5);
    assert!(!many.is_moving() && many.keys().count() == 3);

    many.leave_others(&["b"], 0.0);
    many.step(0.1);
    assert!(many.is_leaving(&"a") && !many.is_leaving(&"b"));
    many.enter("a", 0.0, 1.0);
    assert!(many.at(&"a").is_some_and(|at| at > 0.1 && at < 0.9), "comes back from where it was");
    many.step(0.5);
    assert_eq!((many.at(&"a"), many.at(&"c"), many.keys().count()), (Some(1.0), None, 2));
    many.remove(&"a");
    many.leave(&"never here", 0.0);
    assert_eq!(many.keys().collect::<Vec<_>>(), [&"b"]);
}

#[test]
fn a_smoothstep_without_length_is_a_step() {
    assert_eq!((smoothstep(2.0, 2.0, 1.0), smoothstep(2.0, 2.0, 2.0)), (0.0, 1.0));
    assert_eq!((smoothstep(0.0, 4.0, 2.0), smoothstep(0.0, 4.0, 9.0), smoothstep(4.0, 0.0, 9.0)), (0.5, 1.0, 0.0));
}

#[test]
fn a_hover_shows_in_its_first_frame_and_turns_round_at_once() {
    let mut hover = Follow::new(0.0, HOVER);
    hover.to(1.0);
    let now = Instant::now();
    assert!(hover.at_time(now) > 0.3, "the frame that answers the pointer isn't the one before");
    assert!(hover.at_time(now + Duration::from_millis(33)) > 0.8);
    hover.to(0.0);
    let left = hover.at();
    assert!(hover.at_time(now + Duration::from_millis(42)) < left, "it doesn't go on up first");
    for ms in (50..260).step_by(8) {
        hover.at_time(now + Duration::from_millis(ms));
    }
    assert!(!hover.is_moving() && hover.at() == 0.0);
}

#[test]
fn a_pointer_that_only_passes_leaves_nothing_behind() {
    let now = Instant::now();
    let after = |ms: u64| now + Duration::from_millis(ms);
    // Whatever happens between two frames, from rest and on the way: the last word counts, and nothing goes beyond it.
    for frames in [0, 1, 2, 4, 40] {
        for (rests, other) in [(0.0, 1.0), (1.0, 0.0)] {
            for words in [&[other, rests][..], &[other, rests, other, rests], &[rests, other], &[other, rests, other]] {
                let mut hover = Follow::new(rests, HOVER);
                if frames > 0 {
                    hover.to(other);
                }
                (0..frames).for_each(|frame| _ = hover.at_time(after(frame * 8)));
                let from = hover.at();
                words.iter().for_each(|to| hover.to(*to));
                let to = words[words.len() - 1];
                let mut last = from;
                for frame in frames..frames + 40 {
                    let at = hover.at_time(after(frame * 8));
                    assert!((at - to).abs() <= (last - to).abs(), "{frames} {words:?}: {last} to {at}");
                    assert!(at == to || at != last, "{frames} {words:?}: answers in the first frame");
                    last = at;
                }
                assert!(!hover.is_moving() && last == to, "{frames} {words:?}");
            }
        }
    }
}

#[test]
fn many_forget_what_the_pointer_only_passed() {
    let mut many = Many::new(HOVER);
    many.enter("a", 0.0, 1.0);
    many.leave(&"a", 0.0);
    assert!(!many.is_moving());
    many.step(FRAME);
    assert_eq!(many.at(&"a"), None);
}
