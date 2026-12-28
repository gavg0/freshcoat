//! One picture that gives way to the next, whatever it was doing.

use std::sync::Arc;

use freshcoat_film::Film;
use freshcoat_kit::Recipe;
use freshcoat_render::{Face, Passage, Shot, Way};
use freshcoat_ui::{Follow, Motion};
use gpui::Window;

pub type Look = Arc<Recipe>;

#[derive(Clone, Debug)]
enum Side {
    Look(Look),
    /// What was on screen when somebody turned once more.
    Held,
}

#[derive(Clone, Debug)]
struct Under {
    from: Side,
    to: Side,
    way: Way,
    at: [f32; 2],
    done: Follow,
    /// It goes back to `from`.
    is_back: bool,
}

#[derive(Clone, Debug)]
pub struct Turn {
    /// The picture it is about: the one that is there, or that comes.
    look: Look,
    under: Option<Under>,
}

/// How a picture comes.
#[derive(Clone, Copy, Debug)]
pub struct Manner {
    pub way: Way,
    /// Where a ring opens or a drop falls, in shares.
    pub at: [f32; 2],
    /// How much of it is there already.
    pub from: f32,
    pub seconds: f32,
}

impl Turn {
    pub fn new(look: Look) -> Self {
        Self { look, under: None }
    }

    pub fn look(&self) -> &Look {
        &self.look
    }

    pub fn is_turning(&self) -> bool {
        self.under.is_some()
    }

    /// At once, for what nobody watches.
    pub fn snap(&mut self, look: Look) {
        (self.look, self.under) = (look, None);
    }

    /// The same picture, changed by hand.
    pub fn change(&mut self, look: Look) {
        self.look = look.clone();
        if let Some(under) = &mut self.under {
            *(if under.is_back { &mut under.from } else { &mut under.to }) = Side::Look(look);
        }
    }

    fn there(&mut self, film: &mut Film) -> Side {
        if self.is_turning() {
            film.catch();
            return Side::Held;
        }
        Side::Look(self.look.clone())
    }

    /// The next one comes over what is there. One on its way counts as there.
    pub fn go(&mut self, next: Look, manner: Manner, film: &mut Film) {
        if next == self.look {
            return;
        }
        let from = self.there(film);
        let mut done = Follow::new(manner.from, Motion::Ease(manner.seconds));
        done.to(1.0);
        self.under = Some(Under { from, to: Side::Look(next.clone()), way: manner.way, at: manner.at, done, is_back: false });
        self.look = next;
    }

    /// The one before comes back from under what is there.
    pub fn go_back(&mut self, before: Look, manner: Manner, film: &mut Film) {
        if before == self.look {
            return;
        }
        let to = self.there(film);
        let mut done = Follow::new(1.0, Motion::Ease(manner.seconds));
        done.to(manner.from);
        self.under = Some(Under { from: Side::Look(before.clone()), to, way: manner.way, at: manner.at, done, is_back: true });
        self.look = before;
    }

    /// True when it has just arrived.
    pub fn step(&mut self, window: &Window) -> bool {
        let Some(under) = &mut self.under else { return false };
        under.done.now(window);
        let has_arrived = !under.done.is_moving();
        if has_arrived {
            self.under = None;
        }
        has_arrived
    }

    /// `dress` says what a picture is drawn as.
    pub fn shot(&self, dress: impl Fn(&Look) -> Face) -> Shot {
        let face = |side: &Side| match side {
            Side::Look(look) => dress(look),
            Side::Held => Face::Held,
        };
        match &self.under {
            None => Shot::of(dress(&self.look)),
            Some(under) => {
                let done = under.done.at().clamp(0.0, 1.0);
                Shot { passage: Some(Passage { to: face(&under.to), way: under.way, done, at: under.at }), ..Shot::of(face(&under.from)) }
            }
        }
    }
}
