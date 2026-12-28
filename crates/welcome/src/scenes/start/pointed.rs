//! The name of the collection the pointer is on, in place of the title.

use freshcoat_ui::{Follow, Motion, fg, poster, sans, text};
use gpui::{Div, FontWeight, ParentElement, SharedString, Styled, div, px};

use crate::words::Scale;

const TURN: Motion = Motion::EaseOut(0.2);
const WIDTH: f32 = 124.0;
/// Letters begin a little beside their place, of the size of the type.
const BESIDE: f32 = 0.05;
/// From the end of the name to what it says, at 1440 points.
const UNDER: f32 = 24.0;

type Words = (SharedString, SharedString);

pub struct Pointed {
    now: Option<Words>,
    before: Option<Words>,
    turn: Follow,
}

impl Default for Pointed {
    fn default() -> Self {
        Self { now: None, before: None, turn: Follow::new(1.0, TURN) }
    }
}

pub fn says_size(scale: Scale) -> f32 {
    (23.0 * scale.unit).max(text::BODY + 1.0)
}

/// Where all of it ends.
pub fn bottom(scale: Scale) -> f32 {
    scale.name_below() + UNDER * scale.unit + freshcoat_ui::leading(says_size(scale))
}

impl Pointed {
    pub fn say(&mut self, words: Option<Words>) {
        if words != self.now {
            self.before = std::mem::replace(&mut self.now, words);
            self.turn.snap(0.0);
            self.turn.to(1.0);
        }
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.turn.step(dt);
        self.turn.is_moving()
    }

    /// Something is said, or was a moment ago.
    pub fn is_there(&self) -> bool {
        self.now.is_some() || self.before.is_some() && self.turn.is_moving()
    }

    pub fn elements(&self, scale: Scale) -> impl Iterator<Item = Div> {
        let turned = self.turn.at();
        // Two names over each other can't be read: one is gone before the next is there.
        let before = self.before.as_ref().map(|own| (own, 1.0 - turned * 2.6, 0.0));
        let now = self.now.as_ref().map(|own| (own, turned * 1.5 - 0.3, 12.0 * scale.unit * (1.0 - turned)));
        before.into_iter().chain(now).filter(|(_, shown, _)| *shown > 0.0).map(move |((name, says), shown, down)| {
            let size = scale.poster(2);
            let name = poster(name.clone(), size, WIDTH).fit(scale.width - 2.0 * scale.side()).color(fg());
            let name = div().absolute().left(px(scale.side() - BESIDE * size)).top(px(scale.title_top(0.0) + down)).child(name);
            let says = sans(says_size(scale))
                .absolute()
                .left(px(scale.side()))
                .top(px(scale.name_below() + UNDER * scale.unit + down * 0.6))
                .whitespace_nowrap()
                .font_weight(FontWeight(450.0))
                .text_color(fg().opacity(0.86))
                .child(says.clone());
            div().absolute().inset_0().opacity(shown.min(1.0)).child(name).child(says)
        })
    }
}
