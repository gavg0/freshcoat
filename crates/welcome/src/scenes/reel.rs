//! The picture of a scene, and how the next one takes its place.

use freshcoat_render::{Face, Passage, Way};
use freshcoat_ui::motion::lerp;

/// How every transition moves: slow, fast, slow.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 }
}

/// For a change somebody asked for: it is under way in the first frame.
fn swift(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    lerp(ease(t), 1.0 - (1.0 - t).powi(2), 0.7)
}

#[derive(Clone, Debug)]
struct Run {
    to: Face,
    way: Way,
    at: [f32; 2],
    gone: f32,
    seconds: f32,
    pace: f32,
}

/// So much faster a change goes on that somebody waits behind, and how soon it does, in seconds.
const HURRY: f32 = 3.6;
const SOON: f32 = 0.05;

#[derive(Clone, Debug)]
pub struct Reel {
    face: Face,
    run: Option<Run>,
}

impl Reel {
    pub fn new(face: Face) -> Self {
        Self { face, run: None }
    }

    /// Goes on to `to` because of a key or a click. A change that is still running stands still where it is, and that is what it
    /// goes on from.
    pub fn answer(&mut self, to: Face, way: Way, at: [f32; 2], seconds: f32) {
        if self.run.as_ref().is_some_and(|run| run.gone > 0.0) {
            self.face = Face::Held;
        }
        self.run = Some(Run { to, way, at, gone: 0.0, seconds, pace: 1.0 });
    }

    pub fn step(&mut self, dt: f32) {
        if let Some(run) = &mut self.run {
            run.gone += dt * run.pace / run.seconds;
            if run.gone >= 1.0 {
                self.finish();
            }
        }
    }

    /// The next one waits until this change is through, so it gets there sooner. Called for every frame as long as one waits.
    pub fn hurry(&mut self, dt: f32) {
        if let Some(run) = &mut self.run {
            run.pace = (run.pace + (HURRY - 1.0) * dt / SOON).min(HURRY);
        }
    }

    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }

    /// As if nobody had looked away before the end.
    pub fn finish(&mut self) {
        if let Some(run) = self.run.take() {
            self.face = run.to;
        }
    }

    pub fn face(&self) -> Face {
        self.face.clone()
    }

    pub fn change(&self) -> Option<Passage> {
        self.run.as_ref().map(|run| Passage { to: run.to.clone(), way: run.way, done: swift(run.gone), at: run.at })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_begins_and_ends_exactly() {
        let mut reel = Reel::new(Face::Black);
        reel.answer(Face::Clear, Way::Ring, [0.2, 0.3], 1.0);
        let first = reel.change().expect("it runs");
        assert_eq!((reel.face(), first.to, first.done, first.at), (Face::Black, Face::Clear, 0.0, [0.2, 0.3]));
        reel.step(0.999);
        assert!(reel.change().is_some());
        reel.step(0.002);
        assert_eq!((reel.face(), reel.change()), (Face::Clear, None));
    }

    #[test]
    fn what_was_asked_for_is_seen_in_the_first_frame() {
        assert!(swift(1.0 / 60.0) > 0.02 && ease(1.0 / 60.0) < 0.001);
        assert_eq!((swift(0.0), swift(1.0)), (0.0, 1.0));
        assert!((0..100).all(|i| swift(i as f32 / 100.0) < swift((i + 1) as f32 / 100.0)));
    }

    #[test]
    fn a_change_that_hurries_goes_on_from_where_it_is_and_ends_early() {
        let mut reel = Reel::new(Face::Black);
        reel.answer(Face::Clear, Way::Ring, [0.5; 2], 1.05);
        (0..12).for_each(|_| reel.step(0.01));
        let (mut frames, mut before) = (0, 0.0);
        while let Some(change) = reel.change() {
            assert!(change.done >= before && change.done - before < 0.2, "{before} to {}", change.done);
            assert_ne!(reel.face(), Face::Held);
            before = change.done;
            reel.hurry(0.01);
            reel.step(0.01);
            frames += 1;
        }
        assert!(frames < 32, "{frames}");
    }

    #[test]
    fn a_change_over_a_running_one_goes_on_from_its_frame() {
        let mut reel = Reel::new(Face::Black);
        reel.answer(Face::Clear, Way::Ring, [0.5; 2], 1.0);
        reel.step(0.4);
        reel.answer(Face::Black, Way::Melt, [0.5; 2], 1.0);
        assert_eq!(reel.face(), Face::Held);
        assert_eq!(reel.change().map(|change| change.done), Some(0.0));
        reel.finish();
        assert_eq!(reel.face(), Face::Black);
        // Nobody has seen anything of the first one.
        reel.answer(Face::Clear, Way::Ring, [0.5; 2], 1.0);
        reel.answer(Face::Clear, Way::Melt, [0.5; 2], 1.0);
        assert_eq!(reel.face(), Face::Black);
    }
}
