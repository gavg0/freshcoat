//! One picture after the other: a press of the space bar throws the one that is there on the pile and draws the next, and three
//! of them can be kept.

mod pictures;
mod pile;
mod view;

use std::sync::Arc;

use freshcoat_kit::{Dice, Recipe};
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Bend, Card, Face};
use freshcoat_ui::{Follow, Motion};
use gpui::{AnyElement, Context, Entity, EventEmitter, IntoElement, ParentElement, SharedString, Styled, Window, div};

use self::{
    pictures::Pictures,
    pile::{Home, Pile, SLOTS},
};
use crate::{
    mine::Mine,
    press::press,
    scene::{Ask, Said, Scene, Tick},
    words::Scale,
};

/// How often it presses itself while nobody does, when for the first time and then how long after each.
const TIMES: usize = 3;
const FIRST: f32 = 1.2;
const EVERY: f32 = 2.4;
/// The key goes down before the picture flies, and stays there so long at least.
const DOWN: Motion = Motion::EaseOut(0.06);
const UP: Motion = Motion::Spring { response: 0.24, damping: 0.62 };
const STAYS: f32 = 0.1;
/// Longer nobody holds it: the window lost the keyboard before the key came up.
const LONGEST: f32 = 3.0;
const TOLD: Motion = Motion::Ease(0.3);
const GONE: Motion = Motion::Ease(0.16);

const LINE: &str = "Every press draws a new one. Keep three you like.";
const DONE: &str = "All three are in your library.";

pub struct Endless {
    mine: Entity<Mine>,
    pictures: Pictures,
    now: Arc<Recipe>,
    /// Drawn small already, so that it has a print when it is thrown.
    next: Arc<Recipe>,
    pile: Pile,
    key: Follow,
    /// For how long the key has been down, and whether something still holds it there.
    down: Option<(f32, bool)>,
    /// How often it still presses itself, and when.
    itself: (usize, f32),
    told: Follow,
    keeps: Follow,
    cards: Vec<Card>,
    scale: Scale,
}

impl EventEmitter<Ask> for Endless {}

impl Endless {
    pub fn new(_: Entity<WallpaperModel>, mine: Entity<Mine>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with(Pictures::new(Dice::fresh()), mine, cx)
    }

    fn with(mut pictures: Pictures, mine: Entity<Mine>, cx: &mut Context<Self>) -> Self {
        cx.observe(&mine, |_, _, cx| cx.notify()).detach();
        let (now, next) = (pictures.next(), pictures.next());
        mine.update(cx, |mine, _| mine.looks_at(&now));
        Self {
            mine,
            pictures,
            now,
            next,
            pile: Pile::default(),
            key: Follow::new(0.0, UP),
            down: None,
            itself: (TIMES, FIRST),
            told: Follow::new(0.0, TOLD),
            keeps: Follow::new(1.0, TOLD),
            cards: Vec::new(),
            scale: Scale::new(1440.0, 900.0),
        }
    }

    fn is_full(&self) -> bool {
        self.pile.free_slot().is_none()
    }

    /// The one in the window flies off, and the next is behind it.
    fn send(&mut self, home: Home, cx: &mut Context<Self>) {
        if self.pile.send(home).is_none() {
            self.pile.throw(self.now.clone(), home, self.scale);
            self.now = std::mem::replace(&mut self.next, self.pictures.next());
        }
        self.look(cx);
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let now = self.pile.coming().unwrap_or(&self.now).clone();
        self.mine.update(cx, |mine, _| mine.looks_at(&now));
        cx.notify();
    }

    fn strike(&mut self, is_held: bool, cx: &mut Context<Self>) {
        self.down = Some((0.0, is_held));
        self.send(Home::Pile, cx);
    }

    fn touched(&mut self) {
        self.itself.0 = 0;
    }

    /// Somebody presses the key.
    fn press(&mut self, cx: &mut Context<Self>) {
        self.touched();
        self.strike(true, cx);
    }

    fn let_go(&mut self) {
        if let Some((_, is_held)) = &mut self.down {
            *is_held = false;
        }
    }

    fn keep(&mut self, cx: &mut Context<Self>) {
        self.touched();
        let Some(slot) = self.pile.free_slot() else { return };
        let recipe = self.pile.coming().unwrap_or(&self.now).clone();
        if self.mine.update(cx, |mine, cx| mine.keep(&recipe, cx)) {
            self.send(Home::Slot(slot), cx);
        }
    }

    /// Back into the window, from the pile or out of its slot.
    fn fetch(&mut self, index: usize, cx: &mut Context<Self>) {
        self.touched();
        self.pile.send(Home::Pile);
        let Some(recipe) = self.pile.fetch(index) else { return };
        self.mine.update(cx, |mine, cx| mine.take_out(&recipe, cx));
        self.look(cx);
    }

    fn go_on(&mut self, dt: f32, is_on: bool, cx: &mut Context<Self>) {
        let (left, wait) = &mut self.itself;
        if is_on && *left > 0 {
            *wait -= dt;
            if *wait <= 0.0 {
                (*left, *wait) = (*left - 1, EVERY);
                self.strike(false, cx);
            }
        }
        if let Some((since, is_held)) = &mut self.down {
            *since += dt;
            if !*is_held && *since > STAYS || *since > LONGEST {
                self.down = None;
            }
        }
        let is_down = self.down.is_some();
        self.key.to_with(f32::from(is_down), if is_down { DOWN } else { UP });
        self.key.step(dt);
        self.keeps.to(f32::from(!self.is_full()));
        self.keeps.step(dt);
        self.pile.step(self.scale, dt);
        if let Some(back) = self.pile.landed() {
            // The two that would have come stay the next ones.
            self.pictures.put_back(std::mem::replace(&mut self.next, std::mem::replace(&mut self.now, back)));
        }
    }

    fn lay(&mut self, cx: &mut Context<Self>) {
        let told = self.told.at();
        let (pile, scale) = (&self.pile, self.scale);
        self.cards = self.mine.update(cx, |mine, cx| {
            for ahead in [&self.now, &self.next] {
                mine.plate(ahead, cx);
            }
            pile.cards(scale, |recipe| mine.plate(recipe, cx))
        });
        self.cards.iter_mut().for_each(|card| card.shown *= told);
        self.cards.retain(Card::is_seen);
    }
}

impl Scene for Endless {
    fn enter(&mut self, _: bool, _: &mut Window, cx: &mut Context<Self>) {
        let mine = self.mine.read(cx);
        self.pile.renew(|recipe| mine.now_of(recipe));
    }

    fn leave(&mut self, _: &mut Context<Self>) {
        self.down = None;
        self.told.snap(0.0);
    }

    fn step(&mut self, tick: &Tick, _: &mut Window, cx: &mut Context<Self>) -> Said {
        self.scale = Scale::new(tick.view.width.into(), tick.view.height.into());
        self.told.to_with(f32::from(tick.is_told), if tick.is_told { TOLD } else { GONE });
        self.told.step(tick.dt);
        self.go_on(tick.dt, tick.is_on, cx);
        self.lay(cx);
        let (title, line) = self.first_words();
        let is_moving = self.pile.is_moving() || [&self.key, &self.told, &self.keeps].into_iter().any(Follow::is_moving);
        Said {
            title,
            line,
            face: Face::Picture(self.now.clone()),
            change: None,
            catches: false,
            bend: Bend::default(),
            pace: 1.0,
            button: Some("Continue".into()),
            top: 0.0,
            // The film draws all the time here, and that keeps the seconds until the next press going.
            is_moving: is_moving || self.down.is_some(),
        }
    }

    fn cards(&self) -> Vec<Card> {
        self.cards.clone()
    }

    /// The second line is the key.
    fn first_words(&self) -> (Vec<SharedString>, SharedString) {
        (vec!["Press".into(), "".into()], if self.is_full() { DONE } else { LINE }.into())
    }

    fn is_quiet(&self) -> bool {
        !self.is_full()
    }

    fn beside(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (own, shown) = (cx.weak_entity(), self.keeps.at().clamp(0.0, 1.0));
        let keep = press("keep", "Keep it").key("K").on_click(move |_, cx| _ = own.update(cx, |own, cx| own.keep(cx)));
        (shown > 0.0).then(|| div().opacity(shown).child(keep).into_any_element())
    }

    fn key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            "space" => self.press(cx),
            "k" => self.keep(cx),
            _ => return false,
        }
        true
    }

    fn key_up(&mut self, key: &str, _: &mut Context<Self>) {
        if key == "space" {
            self.let_go();
        }
    }
}

#[cfg(test)]
mod tests;
