//! A column that floods the window with the picture that is on the desktop from then on, and runs back into its place after Undo.

use std::sync::Arc;

use freshcoat_kit::Recipe;
use freshcoat_render::Strip;
use freshcoat_ui::{
    Follow, Motion,
    motion::{lerp, smoothstep},
};

use super::offers::Offer;
use crate::press::FIRST;

const COMES: Motion = Motion::EaseOut(0.85);
const GOES: Motion = Motion::Ease(0.55);
const TURN: Motion = Motion::Ease(0.7);
/// How far a picture goes with its column, away from the middle.
const SHIFTS: f32 = 0.92;

pub struct Flood {
    pub offer: Offer,
    /// The picture it had before for as long as they change.
    before: Arc<Recipe>,
    turn: Follow,
    /// Where it comes from: left, right and top in shares of the window.
    from: [f32; 3],
    much: Follow,
}

impl Flood {
    pub fn new(offer: Offer, from: [f32; 3]) -> Self {
        let mut much = Follow::new(0.0, COMES);
        much.to(1.0);
        much.step(FIRST);
        Self { before: offer.recipe.clone(), offer, turn: Follow::new(1.0, TURN), from, much }
    }

    /// Reads the same collection again: it may be on its next picture.
    pub fn become_(&mut self, offer: Offer) {
        if *offer.recipe == *self.offer.recipe {
            // The same `Arc` as before is quicker to compare.
            self.offer = Offer { recipe: self.offer.recipe.clone(), ..offer };
            return;
        }
        self.before = std::mem::replace(&mut self.offer, offer).recipe;
        self.turn.snap(0.0);
        self.turn.to(1.0);
    }

    pub fn goes(&mut self) {
        self.much.to_with(0.0, GOES);
    }

    /// Nobody watches: it is where it was going.
    pub fn settle(&mut self) {
        self.much.snap(self.much.target());
        self.turn.snap(1.0);
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.much.step(dt);
        self.turn.step(dt);
        self.much.is_moving() || self.turn.is_moving()
    }

    pub fn much(&self) -> f32 {
        self.much.at()
    }

    pub fn is_gone(&self) -> bool {
        self.much.target() == 0.0 && !self.much.is_moving()
    }

    pub fn is_whole(&self) -> bool {
        self.much.at() >= 1.0
    }

    /// Whole and with one picture only.
    pub fn picture(&self) -> Option<Arc<Recipe>> {
        (self.is_whole() && self.turn.at() >= 1.0).then(|| self.offer.recipe.clone())
    }

    /// Left, right and top in shares of the window.
    pub fn room(&self) -> [f32; 3] {
        let much = self.much.at().clamp(0.0, 1.0);
        let (up, wide) = (smoothstep(0.0, 0.7, much), smoothstep(0.12, 1.0, much));
        let [left, right, top] = self.from;
        // Out of the floor at first, and past the top of its column only then.
        let risen = lerp(1.0, top, smoothstep(0.0, 0.3, much));
        [lerp(left, 0.0, wide), lerp(right, 1.0, wide), lerp(risen, 0.0, up)]
    }

    pub fn strips(&self) -> Vec<Strip> {
        let [left, right, top] = self.room();
        let shift = SHIFTS * ((left + right) / 2.0 - 0.5) * (1.0 - self.much.at().clamp(0.0, 1.0));
        let strip = |recipe: &Arc<Recipe>, comes| Strip { recipe: recipe.clone(), left, right, shift, comes, from_above: false };
        let turned = self.turn.at();
        if turned < 1.0 {
            vec![strip(&self.before, 1.0 - top), strip(&self.offer.recipe, (1.0 - top) * turned)]
        } else {
            vec![strip(&self.offer.recipe, 1.0 - top)]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flood(from: [f32; 3]) -> Flood {
        let recipe = Arc::new(freshcoat_kit::Samples::pictures()[0].recipe.clone());
        let offer = Offer { id: "own".into(), name: "Own".into(), rhythm: String::new(), says: "".into(), recipe, slots: Vec::new() };
        Flood::new(offer, from)
    }

    #[test]
    fn it_grows_out_of_its_column_and_back_into_it() {
        let mut flood = flood([0.4, 0.47, 0.5]);
        let mut before = flood.room();
        assert!(before[0] > 0.38 && before[2] > 0.9, "{before:?}");
        while flood.step(1.0 / 60.0) {
            let [left, right, top] = flood.room();
            assert!(left <= before[0] + 1e-5 && right >= before[1] - 1e-5 && top <= before[2] + 1e-5, "it only grows");
            before = [left, right, top];
        }
        assert_eq!((flood.room(), flood.strips()[0].shift, flood.picture().is_some()), ([0.0, 1.0, 0.0], 0.0, true));
        flood.goes();
        while flood.step(1.0 / 60.0) {}
        assert!(flood.is_gone() && flood.picture().is_none());
        assert_eq!(flood.room(), [0.4, 0.47, 1.0]);
    }

    #[test]
    fn no_picture_ends_inside_its_column() {
        for from in [[0.0, 0.07, 0.6], [0.4, 0.47, 0.5], [0.93, 1.0, 0.3]] {
            let mut flood = flood(from);
            loop {
                let strip = flood.strips().remove(0);
                assert!(strip.left >= strip.shift - 1e-4 && strip.right <= 1.0 + strip.shift + 1e-4, "{strip:?}");
                if !flood.step(1.0 / 60.0) {
                    break;
                }
            }
        }
    }
}
