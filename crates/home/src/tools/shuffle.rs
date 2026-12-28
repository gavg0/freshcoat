//! Shuffle, right here: every press pulls a new picture over the last one. It is the very picture the Shuffle page has.

use std::sync::Arc;

use freshcoat_kit::{PixelSize, Showing};
use freshcoat_model::{Draft, Route, WallpaperModel, try_on};
use freshcoat_render::{Face, Passage, Shot, Way, pulled};
use freshcoat_shuffle::{ShuffleWall, TileID, Verdict, WallTile};
use freshcoat_ui::{Follow, Icon, Item, Motion, button, item, line_item, motion::lerp};
use gpui::{App, Context, Entity, Window};

use super::{
    Frame,
    big::Big,
    foot::{Buttons, Fits},
    turn::{Look, Manner, Turn},
};
use crate::{HomePage, Tool};

/// How long a picture takes to come.
const PULL: f32 = 0.75;
/// Where the next one's edge stands while the tool is a strip, as a share of the picture.
const PEEKS: f32 = 0.49;

pub struct Shuffle {
    pub big: Big,
    turn: Option<Turn>,
    /// The one after it, half over it in the strip.
    next: Option<(TileID, Look)>,
    one: Option<TileID>,
    /// How far the next one is on its way to where it peeks from.
    peeks: Follow,
    /// How much of the next one there is now.
    done: f32,
}

fn manner(from: f32) -> Manner {
    Manner { way: Way::Pull, at: [0.5, 0.5], from, seconds: PULL }
}

/// How much of the next one is over a picture of this shape, in a tool that is this much open.
fn peek(share: f32, aspect: f32) -> f32 {
    let gone = 0.5 + 0.5 * (aspect + 0.6) / aspect;
    pulled(lerp(PEEKS, gone, share.clamp(0.0, 1.0)), aspect).clamp(0.0, 1.0)
}

impl Shuffle {
    pub fn new(model: &Entity<WallpaperModel>, cx: &App) -> Self {
        Self { big: Big::new(model, cx), turn: None, next: None, one: None, peeks: Follow::new(1.0, Motion::Ease(0.5)), done: 0.0 }
    }

    /// The picture that is shown or comes.
    pub fn look(&self) -> Option<&Look> {
        self.turn.as_ref().map(Turn::look)
    }

    pub fn is_turning(&self) -> bool {
        self.turn.as_ref().is_some_and(Turn::is_turning)
    }

    /// What the dice have now. Whatever changed while nobody looked is simply there.
    pub fn follow(&mut self, wall: &ShuffleWall) {
        let Some(one) = wall.one() else { return };
        if self.one != Some(one.id) {
            self.one = Some(one.id);
            let look = Arc::new(one.recipe.clone());
            match &mut self.turn {
                Some(turn) => turn.snap(look),
                None => self.turn = Some(Turn::new(look)),
            }
        }
        let next = wall.coming().next();
        if self.next.as_ref().map(|(id, _)| *id) != next.map(|next| next.id) {
            self.next = next.map(|next| (next.id, Arc::new(next.recipe.clone())));
        }
    }

    /// The dice went on or back: the picture follows with the edge that pulls it.
    fn turn_to(&mut self, wall: &ShuffleWall, is_back: bool) {
        let (Some(one), Some(turn)) = (wall.one(), &mut self.turn) else { return };
        if self.one == Some(one.id) {
            return;
        }
        let peeking = self.next.take().filter(|(id, _)| *id == one.id);
        let look = peeking.as_ref().map_or_else(|| Arc::new(one.recipe.clone()), |(_, look)| look.clone());
        self.one = Some(one.id);
        if is_back {
            turn.go_back(look, manner(0.0), &mut self.big.film);
        } else {
            let from = if peeking.is_some() && !turn.is_turning() { self.done } else { 0.0 };
            turn.go(look, manner(from), &mut self.big.film);
        }
        self.follow(wall);
    }

    pub fn step(&mut self, frame: &Frame, window: &mut Window, cx: &mut App) {
        let share = frame.shares[Tool::Shuffle.index()];
        let Some(turn) = &mut self.turn else { return };
        if turn.step(window) {
            self.peeks.snap(0.0);
            self.peeks.to(1.0);
        }
        let mut shot = turn.shot(|look| Face::Picture(look.clone()));
        let peeks = self.peeks.now(window);
        self.done = 0.0;
        if !turn.is_turning() {
            self.done = peek(share, frame.pixels.aspect() as f32) * peeks;
            if let Some((_, next)) = self.next.as_ref().filter(|_| self.done > 0.0) {
                let to = Face::Picture(next.clone());
                shot = Shot { passage: Some(Passage { to, way: Way::Pull, done: self.done, at: [0.5, 0.5] }), ..shot };
            }
        }
        self.big.step(shot, frame.moves(Tool::Shuffle), frame.pixels, frame.words(Tool::Shuffle), window, cx);
    }
}

impl HomePage {
    /// The next picture, in the tool or out of its strip.
    pub fn another(&mut self, cx: &mut Context<Self>) {
        let model = self.model.clone();
        self.open_tool(Tool::Shuffle, cx);
        self.dice.update(cx, |wall, cx| {
            wall.answer(Verdict::Next, &model, cx);
            cx.notify();
        });
        self.tools.shuffle.turn_to(self.dice.read(cx), false);
        cx.notify();
    }

    /// The one before. What was saved stays in the library, also when that was on the Shuffle page.
    pub fn take_back(&mut self, cx: &mut Context<Self>) {
        let model = self.model.clone();
        let back = self.dice.update(cx, |wall, cx| {
            cx.notify();
            wall.step_back(&model, cx)
        });
        if back.is_some() {
            self.tools.shuffle.turn_to(self.dice.read(cx), true);
            cx.notify();
        }
    }

    fn one(&self, cx: &App) -> Option<WallTile> {
        self.dice.read(cx).one().cloned()
    }

    /// The library's own id of the picture that is there: kept from here, or it was in it before.
    fn kept(&self, cx: &App) -> Option<String> {
        let (wall, model) = (self.dice.read(cx), self.model.read(cx));
        let one = wall.one()?;
        wall.picture(one, model).or_else(|| model.picture_like(&one.recipe)).map(|kept| kept.id.clone())
    }

    /// Keeps the picture that is there, or takes it out again.
    pub fn save(&mut self, cx: &mut Context<Self>) {
        let (Some(one), model) = (self.one(cx), self.model.clone()) else { return };
        self.dice.update(cx, |wall, cx| {
            if wall.picture(&one, model.read(cx)).is_some() {
                wall.unkeep(&one, &model, cx);
            } else {
                wall.keep(&one, &model, cx);
            }
            cx.notify();
        });
        cx.notify();
    }

    /// Keeps it and puts it on the desktop.
    pub fn put_one_on(&mut self, cx: &mut Context<Self>) {
        let (Some(one), model) = (self.one(cx), self.model.clone()) else { return };
        if self.kept(cx).is_none() {
            self.dice.update(cx, |wall, cx| {
                wall.keep(&one, &model, cx);
                cx.notify();
            });
        }
        if let Some(id) = self.kept(cx) {
            model.update(cx, |model, cx| {
                let on = model.home_display();
                model.put_on(Showing::Picture(id), on.as_deref(), cx)
            });
        }
    }

    pub fn try_one_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(one) = self.one(cx) {
            let this = self.dice.read(cx).to_try(&one, self.model.read(cx));
            try_on(this, &self.model, window, cx);
        }
    }

    /// The Shuffle page begins with this picture and goes on with takes on it.
    pub fn more_like_one(&mut self, cx: &mut Context<Self>) {
        let Some(one) = self.one(cx) else { return };
        self.dice.update(cx, |wall, cx| {
            wall.more_like(&one);
            cx.notify();
        });
        self.go_to(Tool::Shuffle, cx);
    }

    pub fn change_one(&mut self, cx: &mut Context<Self>) {
        let Some(one) = self.one(cx) else { return };
        let (wall, model) = (self.dice.read(cx), self.model.read(cx));
        let draft = match wall.picture(&one, model).or_else(|| model.picture_like(&one.recipe)) {
            Some(kept) => Draft { recipe: kept.recipe.clone(), name: kept.name.clone(), picture: Some(kept.id.clone()), collection: None },
            None => {
                let (recipe, name) = (one.recipe.clone(), wall.library_name(&one));
                Draft { recipe, name, picture: None, collection: wall.collection.clone() }
            }
        };
        self.open_draft(draft, cx);
    }

    pub fn open_draft(&mut self, draft: Draft, cx: &mut Context<Self>) {
        self.dice.update(cx, |wall, _| wall.stays_put = true);
        self.model.update(cx, |model, cx| {
            model.draft = Some(draft);
            cx.notify();
        });
        self.navigator.update(cx, |navigator, cx| navigator.open(Route::Studio, cx));
    }

    pub(super) fn shuffle_buttons(&self, window: &Window, cx: &mut Context<Self>) -> Buttons {
        let kept = self.kept(cx);
        let is_mine = self.one(cx).is_some_and(|one| self.dice.read(cx).picture(&one, self.model.read(cx)).is_some());
        let is_on = kept.as_ref().is_some_and(|id| self.model.read(cx).is_showing(&Showing::Picture(id.clone())));
        let mut buttons = Buttons::default();
        let save = button("save", if kept.is_some() { "Saved" } else { "Save" });
        let save = match (&kept, is_mine) {
            (Some(_), true) => save.icon(Icon::Checkmark).tip("Click to take it out of your library"),
            (Some(_), false) => save.icon(Icon::Checkmark).disabled(true).tip("It is in your library"),
            _ => save.icon(Icon::Plus).tip("Keep it in your library"),
        };
        let save = save.on_click(cx.listener(|own, _, _, cx| own.save(cx)));
        buttons.add(save, Fits { words: &["Save", "Saved"], icon: true, key: None }, window);
        let put = button("put-on", "Put it on").disabled(is_on).tip(if is_on { "It is on your desktop" } else { "Keeps it too" });
        buttons.add(put.on_click(cx.listener(|own, _, _, cx| own.put_one_on(cx))), Fits::words(&["Put it on"]), window);
        let another = button("another", "Another one").main().key("space").on_click(cx.listener(|own, _, _, cx| own.another(cx)));
        buttons.add(another, Fits { words: &["Another one"], icon: false, key: Some("space") }, window);
        buttons
    }

    pub(super) fn shuffle_menu(&self, cx: &App) -> Vec<Item> {
        let kept = self.kept(cx);
        let is_mine = self.one(cx).is_some_and(|one| self.dice.read(cx).picture(&one, self.model.read(cx)).is_some());
        let is_on = kept.as_ref().is_some_and(|id| self.model.read(cx).is_showing(&Showing::Picture(id.clone())));
        let own = self.own.clone();
        let does = move |f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let own = own.clone();
            move |window: &mut Window, cx: &mut App| _ = own.update(cx, |own, cx| f(own, window, cx))
        };
        vec![
            item(if is_mine { "Take it out of the library" } else { "Save" })
                .disabled(kept.is_some() && !is_mine)
                .on_pick(does(|own, _, cx| own.save(cx))),
            item("Put it on").checked(is_on).disabled(is_on).on_pick(does(|own, _, cx| own.put_one_on(cx))),
            item("Try it on").on_pick(does(|own, window, cx| own.try_one_on(window, cx))),
            line_item(),
            item("More like this").on_pick(does(|own, _, cx| own.more_like_one(cx))),
            item("Change it in the Studio").on_pick(does(|own, _, cx| own.change_one(cx))),
        ]
    }
}

/// The picture's pixels while its tool is open.
pub fn pixels(open: f32, height: f32, scale: f32) -> PixelSize {
    let side = |points: f32| (points * scale).round().max(1.0) as u32;
    PixelSize::new(side(open), side(height))
}
