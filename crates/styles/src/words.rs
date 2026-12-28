//! Words that give way to others in the same place.

use freshcoat_ui::{Follow, Motion};
use gpui::{SharedString, Window};

const GIVE_WAY: Motion = Motion::EaseOut(0.16);

/// Each of them on its way in or out. One that comes back turns round.
#[derive(Default)]
pub struct Fading(Vec<(SharedString, Follow)>);

impl Fading {
    pub fn say(&mut self, words: impl Into<SharedString>) {
        let (words, is_first) = (words.into(), self.0.is_empty());
        for (_, seen) in self.0.iter_mut().filter(|(own, _)| *own != words) {
            seen.to(0.0);
        }
        match self.0.iter_mut().find(|(own, _)| *own == words) {
            Some((_, seen)) => seen.to(1.0),
            None => {
                let mut seen = Follow::new(f32::from(is_first), GIVE_WAY);
                seen.to(1.0);
                self.0.push((words, seen));
            }
        }
    }

    /// All that can be seen in this frame, and how much of each.
    pub fn now(&mut self, window: &Window) -> Vec<(SharedString, f32)> {
        let all: Vec<_> = self.0.iter_mut().map(|(words, seen)| (words.clone(), seen.now(window))).collect();
        self.0.retain(|(_, seen)| seen.is_moving() || seen.at() > 0.0);
        all
    }
}
