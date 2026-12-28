//! One shot out of what the scenes in the window say: which face passes into which, and which of them stands still because a change
//! of its own was cut short.

use freshcoat_render::{Bend, Face, Passage, Shot, Way};
use freshcoat_ui::motion::lerp;

use crate::scene::{LAST, SCENES, Said, WAYS};

/// A scene whose own change was running when the window began to leave it. Its running frame is what leaves, and if the window comes
/// back, that frame goes on into the picture it was on its way to.
#[derive(Debug)]
struct Caught {
    scene: usize,
    /// How far that change was.
    done: f32,
}

/// The middle of the main button, in shares of the window: a ring opens under the hand that pressed it.
const BUTTON: [f32; 2] = [0.91, 0.915];

#[derive(Default)]
pub struct Cut {
    caught: Option<Caught>,
    /// The own change of each scene in the last frame.
    before: [Option<(Face, f32)>; SCENES],
    /// The held frame is to be a new one.
    pub catches: bool,
}

impl Cut {
    /// `said` is what the scene at `at` says and, on the way, the one after it. `arrive` lets a scene build its own way in.
    pub fn shot(&mut self, at: f32, said: &[(usize, Said)], arrive: impl Fn(usize, &Face, f32) -> Option<Shot>) -> Shot {
        self.catches = false;
        let here = (at as usize).min(LAST);
        let done = at - here as f32;
        let own = |scene: usize| said.iter().find(|(known, _)| *known == scene).map(|(_, said)| said);
        let begins: Vec<usize> = said.iter().filter(|(scene, said)| self.begins(*scene, said)).map(|(scene, _)| *scene).collect();
        for (scene, said) in said {
            self.before[*scene] = said.change.as_ref().map(|change| (change.to.clone(), change.done));
        }
        // Passed through without a stop, the scene has finished its change since.
        if self.caught.as_ref().is_some_and(|caught| own(caught.scene).is_none_or(|said| said.change.is_none())) {
            self.caught = None;
        }
        let Some(first) = own(here) else { return Shot::of(Face::Black) };
        if done <= 0.0 {
            return self.rest(here, first, begins.contains(&here));
        }
        // A coat of paint that hangs half across the window runs on from where it is.
        let coat = first.change.as_ref().filter(|change| change.way == Way::Coat);
        for (scene, said) in said.iter().filter(|(scene, _)| *scene != here || coat.is_none()) {
            if let Some(change) = said.change.as_ref().filter(|_| self.caught.as_ref().is_none_or(|caught| caught.scene != *scene)) {
                self.caught = Some(Caught { scene: *scene, done: change.done });
                self.catches = true;
            }
        }
        let face = |scene: usize, said: &Said| match &self.caught {
            Some(caught) if caught.scene == scene => Face::Held,
            _ => said.change.as_ref().map_or_else(|| said.face.clone(), |change| change.to.clone()),
        };
        let (before, next) = (face(here, first), own(here + 1));
        let bend = bend(first.bend, 1.0 - done, next.map(|next| next.bend).unwrap_or_default(), done);
        let to = || next.map_or(Face::Black, |next| face(here + 1, next));
        let mut shot = match coat {
            Some(coat) => {
                let passage = Passage { to: to(), done: lerp(coat.done, 1.0, done), ..coat.clone() };
                Shot { passage: Some(passage), ..Shot::of(first.face.clone()) }
            }
            None => arrive(here + 1, &before, done)
                .unwrap_or_else(|| Shot { passage: Some(Passage { to: to(), way: WAYS[here], done, at: BUTTON }), ..Shot::of(before) }),
        };
        shot.bend = bend;
        shot
    }

    /// Whether the scene has set out for another picture since the last frame.
    fn begins(&self, scene: usize, said: &Said) -> bool {
        said.change
            .as_ref()
            .is_some_and(|change| self.before[scene].as_ref().is_none_or(|(to, done)| *to != change.to || *done > change.done))
    }

    fn rest(&mut self, here: usize, said: &Said, begins: bool) -> Shot {
        let own = Shot { passage: said.change.clone(), bend: said.bend, ..Shot::of(said.face.clone()) };
        let caught = self.caught.take().filter(|caught| caught.scene == here);
        let (Some(caught), Some(change)) = (caught, &said.change) else {
            self.catches = said.catches || begins && said.face == Face::Held;
            return own;
        };
        if begins {
            // The scene has begun another one over the frame that is held here.
            self.catches = true;
            self.caught = (said.face != Face::Held).then_some(Caught { scene: here, done: change.done });
            return Shot { face: Face::Held, ..own };
        }
        let done = ((change.done - caught.done) / (1.0 - caught.done).max(1e-3)).clamp(0.0, 1.0);
        let passage = Passage { done, ..change.clone() };
        self.caught = Some(caught);
        Shot { passage: Some(passage), bend: said.bend, ..Shot::of(Face::Held) }
    }
}

fn bend(a: Bend, much_a: f32, b: Bend, much_b: f32) -> Bend {
    let (a, b) = (Bend { strength: a.strength * much_a, ..a }, Bend { strength: b.strength * much_b, ..b });
    if a.strength >= b.strength { a } else { b }
}
