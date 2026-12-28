//! The wall: one round of new pictures under the other, for as long as somebody wants more.

use std::{collections::HashSet, sync::Arc};

use freshcoat_kit::{
    Dice, Recipe, Style,
    styles::{Card, Wish, deal, order},
};
use freshcoat_ui::{FADE, Follow};
use freshcoat_wall::parts::Scroll;
use gpui::{Bounds, Pixels, Point, SharedString, point, px, size};

use crate::sizes::{Sizes, TOP};

/// Room for the name of the style, where another one begins.
const NAMED: f32 = 58.0;

pub struct Tile {
    pub id: u64,
    pub card: Card,
    pub recipe: Recipe,
    pub name: SharedString,
    /// The ring around one that was taken.
    pub ring: Follow,
}

/// One round: so many at once.
pub struct Batch {
    pub style: Arc<Style>,
    pub wish: Wish,
    pub tiles: Vec<Tile>,
    /// The rounds before it are in another style.
    pub is_named: bool,
}

impl Batch {
    fn rows(&self, sizes: &Sizes) -> usize {
        self.tiles.len().div_ceil(sizes.across).max(sizes.down)
    }

    pub fn height(&self, sizes: &Sizes) -> f32 {
        let rows = self.rows(sizes) as f32;
        rows * sizes.tile.1 + (rows - 1.0) * sizes.gap
    }

    /// In the batch. The colours run down the columns, so what lies side by side is close.
    fn place(&self, at: usize, sizes: &Sizes) -> (f32, f32) {
        let rows = self.rows(sizes);
        let (column, row) = (at / rows, at % rows);
        (sizes.side + column as f32 * (sizes.tile.0 + sizes.gap), row as f32 * (sizes.tile.1 + sizes.gap))
    }
}

pub struct Roll {
    pub batches: Vec<Batch>,
    /// The next round. It is drawn while somebody looks at the last one.
    pub ahead: Option<Batch>,
    pub scroll: Scroll,
    pub dice: Dice,
    next: u64,
}

/// Which round, and which picture of it.
pub type At = (usize, usize);

impl Roll {
    pub fn new(dice: Dice) -> Self {
        Self { batches: Vec::new(), ahead: None, scroll: Scroll::default(), dice, next: 0 }
    }

    pub fn clear(&mut self) {
        self.batches.clear();
        self.ahead = None;
        self.scroll = Scroll::default();
    }

    /// `taken` are names somebody else has already.
    fn batch(&mut self, style: &Arc<Style>, wish: Wish, count: usize, taken: &HashSet<String>) -> Batch {
        let cards = deal(style, count, &mut self.dice);
        let mut tiles = self.tiles(cards, &wish);
        tiles.sort_by(|a, b| order(&a.recipe, wish.hue).total_cmp(&order(&b.recipe, wish.hue)));
        let mut batch = Batch { style: style.clone(), wish, tiles, is_named: false };
        self.name(&mut batch.tiles, |_| true, &wish, taken);
        batch
    }

    fn tiles(&mut self, cards: Vec<Card>, wish: &Wish) -> Vec<Tile> {
        let tile = |card: Card| {
            self.next += 1;
            let recipe = card.make(wish).recipe;
            Tile { id: self.next, card, recipe, name: SharedString::default(), ring: Follow::new(0.0, FADE) }
        };
        cards.into_iter().map(tile).collect()
    }

    /// No two on the wall are called the same, and none like one of the library. `tiles` don't hang yet, or were just taken down.
    fn name(&self, tiles: &mut [Tile], is_new: impl Fn(&Tile) -> bool, wish: &Wish, taken: &HashSet<String>) {
        let mut own: HashSet<String> = self.batches.iter().flat_map(|batch| &batch.tiles).map(|tile| tile.name.to_string()).collect();
        for tile in tiles.iter_mut().filter(|tile| is_new(tile)) {
            let name = tile.card.make(wish).name(|name| own.contains(name) || taken.contains(name));
            own.insert(name.clone());
            tile.name = name.into();
        }
    }

    fn is_for(batch: &Batch, style: &Arc<Style>, wish: &Wish, count: usize) -> bool {
        Arc::ptr_eq(&batch.style, style) && batch.wish == *wish && batch.tiles.len() == count
    }

    /// Makes the next round now, so that it is there when it is asked for.
    pub fn prepare(&mut self, style: &Arc<Style>, wish: &Wish, count: usize, taken: &HashSet<String>) {
        if !self.ahead.as_ref().is_some_and(|ahead| Self::is_for(ahead, style, wish, count)) {
            self.ahead = Some(self.batch(style, *wish, count, taken));
            self.mark_ahead();
        }
    }

    fn mark_ahead(&mut self) {
        let last = self.batches.last().map(|batch| batch.style.id.clone());
        if let Some(ahead) = &mut self.ahead {
            ahead.is_named = last.is_some_and(|last| last != ahead.style.id);
        }
    }

    /// One more round, at the end.
    pub fn more(&mut self, style: &Arc<Style>, wish: &Wish, sizes: &Sizes, taken: &HashSet<String>) {
        self.prepare(style, wish, sizes.count(), taken);
        self.mark_ahead();
        self.batches.extend(self.ahead.take());
        let to = self.top(self.batches.len() - 1, sizes) - TOP;
        if self.batches.len() == 1 { self.scroll.set(f64::from(to)) } else { self.scroll.go(f64::from(to)) }
    }

    /// The last round once more with another wish, each picture in its own place. Those that `stays` names stay as they are.
    pub fn again(&mut self, style: &Arc<Style>, wish: &Wish, stays: impl Fn(&Tile) -> bool, taken: &HashSet<String>) {
        self.ahead = None;
        let Some(mut last) = self.batches.pop() else { return };
        let is_other = !Arc::ptr_eq(&last.style, style);
        for (at, tile) in last.tiles.iter_mut().enumerate().filter(|(_, tile)| !stays(tile)) {
            if is_other {
                tile.card = tile.card.restyled(style, at);
            }
            tile.recipe = tile.card.make(wish).recipe;
        }
        (last.style, last.wish) = (style.clone(), *wish);
        let mut own = taken.clone();
        own.extend(last.tiles.iter().filter(|tile| stays(tile)).map(|tile| tile.name.to_string()));
        self.name(&mut last.tiles, |tile| !stays(tile), wish, &own);
        self.batches.push(last);
    }

    /// The window has room for more or fewer pictures: every round gets as many as there are places. What `stays` stays.
    pub fn fit(&mut self, count: usize, stays: impl Fn(&Tile) -> bool, taken: &HashSet<String>) {
        self.ahead = None;
        for at in 0..self.batches.len() {
            let batch = &mut self.batches[at];
            let mut over = batch.tiles.len().saturating_sub(count);
            for index in (0..batch.tiles.len()).rev() {
                if over > 0 && !stays(&batch.tiles[index]) {
                    batch.tiles.remove(index);
                    over -= 1;
                }
            }
            let missing = count.saturating_sub(batch.tiles.len());
            if missing > 0 {
                let (style, wish) = (batch.style.clone(), batch.wish);
                let cards = deal(&style, missing, &mut self.dice);
                let mut new = self.tiles(cards, &wish);
                self.name(&mut new, |_| true, &wish, taken);
                self.batches[at].tiles.extend(new);
            }
        }
    }

    // Where everything is ---------------------------------------------------------------------------------------------

    /// Where a round begins on the wall. The one after the last is the one ahead.
    pub fn top(&self, at: usize, sizes: &Sizes) -> f32 {
        let mut y = TOP;
        for (index, batch) in self.batches.iter().chain(&self.ahead).enumerate().take(at + 1) {
            if index > 0 {
                y += if batch.is_named { NAMED } else { sizes.gap };
            }
            if index < at {
                y += batch.height(sizes);
            }
        }
        y
    }

    /// How high the wall is: the last round can always be scrolled to the top.
    pub fn height(&self, sizes: &Sizes) -> f32 {
        let Some(last) = self.batches.len().checked_sub(1) else { return sizes.sight() };
        let top = self.top(last, sizes);
        (top - TOP + sizes.sight()).max(top + self.batches[last].height(sizes) + sizes.tray + 2.0 * sizes.gap)
    }

    /// On the wall, not in the window.
    pub fn place(&self, (batch, tile): At, sizes: &Sizes) -> Bounds<Pixels> {
        let own = self.batches.get(batch).or(self.ahead.as_ref());
        let (x, y) = own.map_or((0.0, 0.0), |own| own.place(tile, sizes));
        Bounds::new(point(px(x), px(self.top(batch, sizes) + y)), size(px(sizes.tile.0), px(sizes.tile.1)))
    }

    /// The picture at a point of the wall.
    pub fn hit(&self, point: Point<Pixels>, sizes: &Sizes) -> Option<At> {
        let y = f32::from(point.y);
        for (at, batch) in self.batches.iter().enumerate() {
            let top = self.top(at, sizes);
            if y < top {
                return None;
            }
            if y < top + batch.height(sizes) {
                return (0..batch.tiles.len()).map(|tile| (at, tile)).find(|own| self.place(*own, sizes).contains(&point));
            }
        }
        None
    }

    pub fn tile(&self, (batch, tile): At) -> Option<&Tile> {
        self.batches.get(batch)?.tiles.get(tile)
    }

    pub fn find(&self, id: u64) -> Option<At> {
        self.batches.iter().enumerate().find_map(|(at, batch)| Some((at, batch.tiles.iter().position(|tile| tile.id == id)?)))
    }

    /// The next picture, or the one before, over all rounds and round again.
    pub fn step(&self, id: u64, by: isize) -> Option<&Tile> {
        let all: Vec<&Tile> = self.batches.iter().flat_map(|batch| &batch.tiles).collect();
        let at = all.iter().position(|tile| tile.id == id)?;
        let to = (at as isize + by).rem_euclid(all.len() as isize) as usize;
        Some(all[to])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roll(sizes: &Sizes, rounds: usize) -> (Roll, Arc<Style>) {
        let (mut own, style) = (Roll::new(Dice::new(7)), Style::all()[2].clone());
        for _ in 0..rounds {
            own.more(&style, &Wish::default(), sizes, &HashSet::new());
        }
        (own, style)
    }

    #[test]
    fn forty_rounds_have_a_name_for_each_picture() {
        let sizes = Sizes::new(1728.0, 1080.0);
        let (own, _) = roll(&sizes, 40);
        let names: HashSet<_> = own.batches.iter().flat_map(|batch| &batch.tiles).map(|tile| tile.name.clone()).collect();
        assert_eq!(names.len(), 600);
        let ids: HashSet<_> = own.batches.iter().flat_map(|batch| &batch.tiles).map(|tile| tile.id).collect();
        assert_eq!(ids.len(), 600);
    }

    #[test]
    fn every_picture_is_found_where_it_lies() {
        for (width, height) in [(1060.0, 700.0), (1728.0, 1080.0), (2560.0, 1080.0)] {
            let sizes = Sizes::new(width, height);
            let (mut own, _) = roll(&sizes, 3);
            own.more(&Style::all()[5].clone(), &Wish::default(), &sizes, &HashSet::new());
            assert_eq!(own.batches.iter().map(|batch| batch.is_named).collect::<Vec<_>>(), [false, false, false, true]);
            for batch in 0..4 {
                for tile in 0..own.batches[batch].tiles.len() {
                    let place = own.place((batch, tile), &sizes);
                    assert_eq!(own.hit(place.center(), &sizes), Some((batch, tile)));
                    assert!(place.right() <= px(width - sizes.side + 0.5));
                }
            }
            let last = own.place((3, 0), &sizes);
            assert!(own.height(&sizes) >= f32::from(last.top()) - TOP + sizes.sight(), "the last round gets to the top");
        }
    }

    #[test]
    fn another_wish_keeps_places_and_what_was_taken() {
        let sizes = Sizes::new(1440.0, 900.0);
        let (mut own, style) = roll(&sizes, 2);
        let before: Vec<_> = own.batches[1].tiles.iter().map(|tile| (tile.id, tile.recipe.clone(), tile.name.clone())).collect();
        let kept = [before[2].0, before[9].0];
        let wish = Wish { hue: Some(freshcoat_kit::styles::Hue::Blue), wild: 0.9 };
        own.again(&style, &wish, |tile| kept.contains(&tile.id), &HashSet::new());
        let after = &own.batches[1].tiles;
        for (tile, (id, recipe, name)) in after.iter().zip(&before) {
            assert_eq!(tile.id, *id, "each stays in its place");
            assert_eq!(kept.contains(id), tile.recipe == *recipe);
            assert!(!kept.contains(id) || tile.name == *name);
        }
        assert_eq!(after.iter().map(|tile| &tile.name).collect::<HashSet<_>>().len(), after.len());
    }

    #[test]
    fn another_window_fills_its_places_and_loses_nothing_that_was_taken() {
        let sizes = Sizes::new(2560.0, 1080.0);
        let (mut own, _) = roll(&sizes, 2);
        assert_eq!(own.batches[0].tiles.len(), 21);
        let kept: Vec<u64> = own.batches[0].tiles.iter().rev().take(17).map(|tile| tile.id).collect();
        own.fit(15, |tile| kept.contains(&tile.id), &HashSet::new());
        assert_eq!(own.batches.iter().map(|batch| batch.tiles.len()).collect::<Vec<_>>(), [17, 15]);
        assert!(kept.iter().all(|id| own.find(*id).is_some_and(|(batch, _)| batch == 0)));
        own.fit(21, |_| false, &HashSet::new());
        assert_eq!(own.batches.iter().map(|batch| batch.tiles.len()).collect::<Vec<_>>(), [21, 21]);
    }

    #[test]
    fn the_next_round_is_the_one_that_was_prepared() {
        let sizes = Sizes::new(1440.0, 900.0);
        let (mut own, style) = roll(&sizes, 1);
        own.prepare(&style, &Wish::default(), sizes.count(), &HashSet::new());
        let ids: Vec<u64> = own.ahead.as_ref().expect("made").tiles.iter().map(|tile| tile.id).collect();
        own.more(&style, &Wish::default(), &sizes, &HashSet::new());
        assert_eq!(own.batches[1].tiles.iter().map(|tile| tile.id).collect::<Vec<_>>(), ids);
        own.prepare(&style, &Wish::default(), sizes.count(), &HashSet::new());
        own.more(&style, &Wish { wild: 0.8, ..Wish::default() }, &sizes, &HashSet::new());
        assert_eq!(own.batches[2].wish.wild, 0.8, "not one that was made for something else");
    }
}
