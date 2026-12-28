//! One picture after the other: what comes next, what somebody said about each, and how that is taken back.

use std::time::Instant;

use freshcoat_kit::{Part, Recipe, ShuffleOptions, Shuffler, Taste};
use freshcoat_model::WallpaperModel;
use gpui::{App, Entity};

use crate::{ShuffleWall, TileID, WallTile, variations};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Keep,
    NotThis,
    /// Another one, without an opinion on this.
    Next,
    /// The same one, with another part.
    Turned,
}

/// A part of the pictures that can be held while the others change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Held {
    Shape,
    Effect,
    Colors,
}

impl Held {
    pub const ALL: [Self; 3] = [Self::Shape, Self::Effect, Self::Colors];
}

/// What was said about a picture, and what that taught.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Answer {
    pub tile: TileID,
    pub verdict: Verdict,
    /// This is what put it into the tray, so taking it back takes it out again.
    kept: bool,
    learned: Vec<Part>,
    /// The part that was turned, and what the dice were held to before.
    turned: Option<(Held, ShuffleOptions)>,
    at: Instant,
}

/// So many pictures in a row have different looks.
const DIFFERENT: usize = 6;

impl ShuffleWall {
    /// So many are ready before anybody asks for them.
    pub const AHEAD: usize = 3;

    /// For a page that shows the picture that is there without being the Shuffle page: the dice know what is liked, and there
    /// is a first picture.
    pub fn be_ready(&mut self, taste: &Taste) {
        if self.sheet().is_none() {
            self.taste = taste.clone();
            self.arrive(None);
        }
    }

    pub fn one(&self) -> Option<&WallTile> {
        self.tiles().first()
    }

    /// What comes after this one, the next first. After a step back that is what was there before.
    pub fn coming(&self) -> impl Iterator<Item = &WallTile> {
        let later = self.sheets.get(self.index + 1..).unwrap_or_default();
        later.iter().filter_map(|sheet| sheet.tiles.first()).chain(&self.ahead)
    }

    /// The one before, and whether something was said about it.
    pub fn before(&self) -> Option<(&WallTile, Verdict)> {
        let tile = self.sheets.get(self.index.checked_sub(1)?)?.tiles.first()?;
        let said = self.answers.last().filter(|answer| answer.tile == tile.id);
        Some((tile, said.map_or(Verdict::Next, |answer| answer.verdict)))
    }

    /// The way back to the one before is the next one to take: nothing was done since anywhere else that can go back too.
    pub fn goes_back_first(&self, model: &WallpaperModel) -> bool {
        let Some((tile, _)) = self.before() else { return false };
        let said = self.answers.last().filter(|answer| answer.tile == tile.id).map(|answer| answer.at);
        said >= model.undo_at()
    }

    fn deal(&mut self) -> WallTile {
        if let Some(like) = &self.like {
            let recipe = variations::like(&like.recipe, self.options.wild.max(0.5), &mut self.dice);
            return WallTile::named(recipe, like.name.clone());
        }
        let there = self.sheets.iter().filter_map(|sheet| sheet.tiles.first()).chain(&self.ahead).rev();
        let lately: Vec<&Recipe> = there.take(DIFFERENT).map(|tile| &tile.recipe).collect();
        WallTile::new(Shuffler::another(&self.options, &self.taste, &lately, &mut self.dice))
    }

    fn look_ahead(&mut self) {
        while self.ahead.len() < Self::AHEAD {
            let next = self.deal();
            self.ahead.push_back(next);
        }
    }

    /// The dice have changed: this one stays, what comes after it is new.
    pub(crate) fn look_ahead_anew(&mut self) {
        self.sheets.truncate(self.index + 1);
        self.ahead.clear();
        self.look_ahead();
    }

    pub(crate) fn deal_anew(&mut self) {
        self.look_ahead_anew();
        self.step_on();
    }

    /// Goes on with takes on this one, which may come from another page.
    pub(crate) fn deal_like(&mut self, tile: &WallTile) {
        if self.one().map(|one| one.id) != Some(tile.id) {
            let own = WallTile::named(tile.recipe.clone(), tile.name.clone());
            self.like = Some(own.clone());
            self.put_up(vec![own]);
        }
        self.look_ahead_anew();
    }

    fn step_on(&mut self) {
        if self.can_go_forward() {
            self.go(1);
        } else if let Some(next) = self.ahead.pop_front() {
            self.put_up(vec![next]);
        }
        self.look_ahead();
    }

    /// Says something about the picture that is there and goes on to the next one. False when it couldn't be kept: that was
    /// said, and it stays.
    pub fn answer(&mut self, verdict: Verdict, model: &Entity<WallpaperModel>, cx: &mut App) -> bool {
        let Some(tile) = self.one().cloned() else { return false };
        let was_kept = self.picture(&tile, model.read(cx)).is_some();
        if verdict == Verdict::Keep {
            self.keep(&tile, model, cx);
            if self.picture(&tile, model.read(cx)).is_none() {
                return false;
            }
        }
        // One that was saved on Home before it goes is liked, too. That only counts now, as it can still be taken out again.
        let is_liked = verdict == Verdict::Keep || verdict == Verdict::Next && self.picture(&tile, model.read(cx)).is_some();
        // Takes on one picture say little about others.
        let is_free = (is_liked || verdict == Verdict::NotThis && !was_kept) && self.like.is_none();
        let learned = if is_free { self.taste.learn(&tile.recipe, &self.options, is_liked) } else { Vec::new() };
        let kept = verdict == Verdict::Keep && !was_kept;
        self.answers.push(Answer { tile: tile.id, verdict, kept, learned, turned: None, at: Instant::now() });
        self.remember(model, cx);
        self.step_on();
        true
    }

    /// How many choices a part is held to. 0: it is free.
    pub fn held(&self, part: Held) -> usize {
        match part {
            Held::Shape => self.options.shape.iter().len(),
            Held::Effect => self.options.effects.as_ref().map_or(0, |effects| effects.len().max(1)),
            Held::Colors => self.options.colors.iter().len(),
        }
    }

    /// Every picture from now on has this part of the one that is there, or any again.
    pub fn hold(&mut self, part: Held, holds: bool) {
        self.set_held(part, holds);
        self.like = None;
        self.look_ahead_anew();
    }

    fn set_held(&mut self, part: Held, holds: bool) {
        let Some(recipe) = self.one().map(|one| one.recipe.clone()).filter(|recipe| !holds || recipe.shape().is_some()) else { return };
        match part {
            Held::Shape => self.options.shape = recipe.shape().filter(|_| holds),
            Held::Effect => self.options.effects = holds.then(|| crate::one::effect(&recipe).into_iter().collect()),
            Held::Colors => self.options.colors = holds.then_some(recipe.colors),
        }
    }

    /// Another part in the picture that is there. The first turn of a hand leaves the one before a step back; what else it
    /// passes on its way isn't remembered. A part that is held is held to the new one.
    pub fn turn_part(&mut self, part: Held, recipe: Recipe, is_first: bool) {
        let Some(one) = self.one().map(|one| one.id) else { return };
        let tile = WallTile::new(recipe);
        if is_first {
            let turned = Some((part, self.options.clone()));
            for sheet in self.sheets.split_off(self.index + 1).into_iter().rev() {
                sheet.tiles.into_iter().rev().for_each(|tile| self.ahead.push_front(tile));
            }
            self.answers.push(Answer { tile: one, verdict: Verdict::Turned, kept: false, learned: Vec::new(), turned, at: Instant::now() });
            self.put_up(vec![tile]);
        } else if let Some(sheet) = self.sheets.get_mut(self.index) {
            sheet.tiles = vec![tile];
        }
        let was_like = self.like.take().is_some();
        if self.held(part) > 0 {
            self.set_held(part, true);
        }
        if was_like || self.held(part) > 0 {
            self.look_ahead_anew();
        }
    }

    /// It begins anew with this one. What comes next is dealt again.
    pub fn forget(&mut self, part: Part, model: &Entity<WallpaperModel>, cx: &mut App) {
        self.taste.forget(part);
        self.remember(model, cx);
        if self.like.is_none() {
            self.look_ahead_anew();
        }
    }

    pub fn taste(&self) -> &Taste {
        &self.taste
    }

    fn remember(&self, model: &Entity<WallpaperModel>, cx: &mut App) {
        model.update(cx, |model, cx| model.set_taste(&self.taste, cx));
    }

    /// The last picture comes back, and what was said about it counts no more. One that was kept before it went stays kept.
    /// None when there was none before.
    pub fn take_back(&mut self, model: &Entity<WallpaperModel>, cx: &mut App) -> Option<Verdict> {
        let tile = self.before().map(|(tile, _)| tile.clone());
        if let Some(tile) = tile.filter(|tile| self.answers.last().is_some_and(|answer| answer.kept && answer.tile == tile.id)) {
            self.unkeep(&tile, model, cx);
        }
        self.step_back(model, cx)
    }

    /// The same, but a picture that was kept stays in the library.
    pub fn step_back(&mut self, model: &Entity<WallpaperModel>, cx: &mut App) -> Option<Verdict> {
        let (tile, verdict) = self.before().map(|(tile, verdict)| (tile.clone(), verdict))?;
        let answer = self.answers.pop_if(|answer| answer.tile == tile.id);
        if let Some(answer) = answer.as_ref().filter(|answer| !answer.learned.is_empty()) {
            self.taste.unlearn(&answer.learned, verdict != Verdict::NotThis);
            self.remember(model, cx);
        }
        self.go(-1);
        if let Some((part, before)) = answer.and_then(|answer| answer.turned)
            && self.held(part) > 0
        {
            self.hold_as(part, before);
        }
        Some(verdict)
    }

    /// A held part was turned and is back. What comes next has it as it was too.
    fn hold_as(&mut self, part: Held, before: ShuffleOptions) {
        let was = self.options.clone();
        match part {
            Held::Shape => self.options.shape = before.shape,
            Held::Effect => self.options.effects = before.effects,
            Held::Colors => self.options.colors = before.colors,
        }
        if self.options != was {
            self.look_ahead_anew();
        }
    }
}
