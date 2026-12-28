//! Shape, effect and colours as three drums. What stands in the middle is the picture beside them.

mod drum;
mod parts;
mod tiles;
mod view;

use freshcoat_kit::{RGB, Recipe, ShuffleOptions};
use freshcoat_model::WallpaperModel;
use freshcoat_ui::{Follow, Motion};
use gpui::{App, AppContext, Context, Entity, SharedString};

use super::{ShufflePage, swipe::Fingers};
use crate::{Held, ShuffleWall, TileID};
use drum::Drum;
use parts::Item;
pub use parts::effect;
use tiles::Tiles;
pub use view::PANEL;
#[cfg(test)]
pub use view::unit;

const OPENS: Motion = Motion::Spring { response: 0.5, damping: 0.94 };
/// How high each of them ticks.
const TONES: [f32; 3] = [0.15, 0.5, 0.85];

pub struct Drums {
    /// 0 closed, 1 open.
    pub open: Follow,
    drums: [Drum; 3],
    items: [Vec<Item>; 3],
    tiles: Entity<Tiles>,
    /// The picture they stand for.
    shows: Option<TileID>,
    /// The picture a hand began with. What it passes is made from that one.
    from: Option<Recipe>,
    /// The drum the arrow keys turn.
    last: usize,
    /// Where the pointer is: on which drum, and how far from its middle.
    over: Option<(usize, f32)>,
    /// How much of the pointer's light each tile has.
    glows: Vec<((usize, usize), f32)>,
}

/// What somebody did to a drum.
#[derive(Clone, Copy)]
pub enum Hand {
    Press(f32),
    Drag(f32),
    Release(f32),
    Scroll(Fingers, [f32; 2]),
    Wheel(f32),
    Pause,
    Keys(isize),
}

impl Drums {
    pub fn new(model: &Entity<WallpaperModel>, is_open: bool, cx: &mut Context<ShufflePage>) -> Self {
        let items = Held::ALL.map(parts::items);
        let tiles = cx.new(|cx| Tiles::new(model, &items, cx));
        cx.observe(&tiles, |_, _, cx| cx.notify()).detach();
        let mut own = Self {
            open: Follow::new(f32::from(is_open), OPENS),
            drums: items.each_ref().map(|items| Drum::new(items.len())),
            items,
            tiles,
            shows: None,
            from: None,
            last: 0,
            over: None,
            glows: Vec::new(),
        };
        if let Some((colors, name)) = on_desktop(model, cx) {
            own.add_colors(colors, name, cx);
        }
        own
    }

    fn add_colors(&mut self, colors: [RGB; 5], name: &'static str, cx: &mut App) {
        let items = &mut self.items[2];
        if items.iter().any(|item| matches!(item, Item::Colors(there, _) if *there == colors)) {
            return;
        }
        let title = |item: &Item| matches!(item, Item::Colors(_, title) if title.as_ref() == name);
        let index = items.iter().position(title).unwrap_or(items.len());
        items.resize(items.len().max(index + 1), Item::Colors(colors, name.into()));
        items[index] = Item::Colors(colors, name.into());
        self.drums[2].set_count(items.len());
        let item = items[index].clone();
        self.tiles.update(cx, |tiles, cx| tiles.colors(2, index, &item, cx));
    }

    /// They go where the picture on the wall is. A new one lets them spin, all but the ones that are held to one tile.
    pub fn show(&mut self, wall: &ShuffleWall, was_dealt: bool, cx: &mut App) {
        let Some(one) = wall.one() else { return };
        if self.shows == Some(one.id) {
            return;
        }
        let is_first = self.shows.replace(one.id).is_none();
        self.from = None;
        if parts::place(&self.items[2], &one.recipe).is_none() {
            self.add_colors(one.recipe.colors, "Its own", cx);
        }
        for (order, part) in Held::ALL.into_iter().enumerate() {
            let Some(index) = parts::place(&self.items[order], &one.recipe) else { continue };
            let drum = &mut self.drums[order];
            match () {
                () if is_first || self.open.target() == 0.0 => drum.snap(index),
                () if was_dealt && wall.held(part) != 1 => drum.spin(index, order),
                () => drum.to(index),
            }
        }
    }

    pub fn set_open(&mut self, is_open: bool) {
        if is_open && self.open.at() < 0.02 {
            self.drums.iter_mut().for_each(|drum| drum.roll_in(drum.target()));
        }
        self.open.to(f32::from(is_open));
        self.over = None;
    }

    /// What a part is held to, if that is one thing.
    pub fn held_title(&self, part: Held, options: &ShuffleOptions) -> Option<SharedString> {
        match part {
            Held::Shape => options.shape.map(|shape| shape.title().into()),
            Held::Effect => match options.effects.as_deref()? {
                [] => Some("no effect".into()),
                [one] => Some(one.title().into()),
                _ => None,
            },
            Held::Colors => {
                let colors = options.colors?;
                let item = self.items[2].iter().find(|item| matches!(item, Item::Colors(there, _) if *there == colors));
                item.map(Item::title)
            }
        }
    }

    pub fn step(&mut self, unit: f32, dt: f32, cx: &App) {
        self.open.step(dt);
        self.drums.iter_mut().for_each(|drum| drum.step(dt));
        if self.open.target() > 0.0 {
            self.drums.iter_mut().zip(TONES).for_each(|(drum, tone)| drum.tick(tone, cx));
        }
        let over = self.pointed(unit);
        if let Some(over) = over.filter(|over| self.glows.iter().all(|(tile, _)| tile != over)) {
            self.glows.push((over, 0.0));
        }
        let much = 1.0 - (-dt * 18.0).exp();
        self.glows.iter_mut().for_each(|(tile, glow)| *glow += (f32::from(Some(*tile) == over) - *glow) * much);
        self.glows.retain(|(tile, glow)| Some(*tile) == over || *glow > 0.01);
    }

    /// The tile under the pointer, but not while they go by.
    fn pointed(&self, unit: f32) -> Option<(usize, usize)> {
        let (order, down) = self.over?;
        let drum = &self.drums[order];
        let tile = drum.hit(down, unit).filter(|_| drum.blur() == 0.0)?;
        Some((order, drum.beside(tile)))
    }

    fn glow(&self, order: usize, index: usize) -> f32 {
        self.glows.iter().find(|(tile, _)| *tile == (order, index)).map_or(0.0, |(_, glow)| *glow)
    }

    pub fn is_moving(&self, unit: f32) -> bool {
        let over = self.pointed(unit);
        let glows = self.glows.iter().any(|(tile, glow)| Some(*tile) != over || *glow < 0.99);
        let is_new = over.is_some_and(|over| self.glows.iter().all(|(tile, _)| *tile != over));
        self.open.is_moving() || self.open.at() > 0.0 && (glows || is_new || self.drums.iter().any(Drum::is_moving))
    }

    pub fn is_held(&self) -> bool {
        self.drums.iter().any(Drum::is_held)
    }

    pub fn cancel(&mut self) {
        self.drums.iter_mut().for_each(Drum::cancel);
        self.from = None;
    }

    /// The tile the picture should have now, if that is another one.
    fn turned(&mut self, order: usize, hand: Hand, unit: f32, now: f64) -> Option<usize> {
        let drum = &mut self.drums[order];
        self.last = order;
        let was_held = drum.is_held();
        let wanted = match hand {
            Hand::Press(y) => {
                drum.press(y, now);
                None
            }
            Hand::Drag(y) => drum.drag(y, unit, now),
            Hand::Release(_) => drum.release(unit, now),
            Hand::Scroll(fingers, by) => drum.scroll(fingers, by, unit, now),
            Hand::Wheel(by) => drum.wheel(by, unit, now),
            Hand::Pause => drum.pause(unit, now),
            Hand::Keys(by) => Some(drum.turn(by)),
        };
        // Another hand, another beginning.
        if !was_held {
            self.from = None;
        }
        wanted
    }
}

fn on_desktop(model: &Entity<WallpaperModel>, cx: &App) -> Option<([RGB; 5], &'static str)> {
    let model = model.read(cx);
    let recipe = model.showing(None).and_then(|now| model.recipe(&now.slot)).filter(|recipe| recipe.photo().is_none())?;
    Some((recipe.lit_colors(), "Your desktop"))
}

impl ShufflePage {
    pub(super) fn open_drums(&mut self, is_open: bool, cx: &mut Context<Self>) {
        self.lose_grip();
        self.around.go(cx, |wall, _| {
            wall.has_drums = is_open;
            wall.pick(None);
        });
        self.drums.set_open(is_open);
        cx.notify();
    }

    fn turn_drum(&mut self, order: usize, hand: Hand, cx: &mut Context<Self>) {
        let (unit, now) = (self.drum_unit(), self.clock());
        let was_held = self.drums.drums[order].is_held();
        let wanted = self.drums.turned(order, hand, unit, now);
        // Pressed and let go in one place, it is a click on a tile.
        let clicked = match hand {
            Hand::Release(down) if !was_held => self.drums.drums[order].hit(down, unit).filter(|by| *by != 0),
            _ => None,
        };
        let wanted = clicked.map(|by| self.drums.drums[order].turn(by)).or(wanted);
        if let Some(index) = wanted {
            self.turn_part(order, index, cx);
        }
        cx.notify();
    }

    fn turn_part(&mut self, order: usize, index: usize, cx: &mut Context<Self>) {
        let wall = self.around.wall.read(cx);
        let Some(recipe) = wall.one().map(|one| one.recipe.clone()) else { return };
        let (items, wild) = (&self.drums.items[order], wall.options.wild);
        if parts::place(items, &recipe) == Some(index) {
            return;
        }
        let is_first = self.drums.from.is_none();
        let from = self.drums.from.get_or_insert(recipe);
        let made = if parts::place(items, from) == Some(index) { from.clone() } else { items[index].applied(from, wild) };
        self.waits = None;
        self.around.go(cx, |wall, _| wall.turn_part(Held::ALL[order], made, is_first));
        self.drums.shows = self.around.wall.read(cx).one().map(|one| one.id);
    }

    /// The arrows turn the drum somebody turned last.
    pub(super) fn turn_with_keys(&mut self, by: isize, cx: &mut Context<Self>) {
        self.turn_drum(self.drums.last, Hand::Keys(by), cx);
    }

    fn hold_part(&mut self, order: usize, cx: &mut Context<Self>) {
        let part = Held::ALL[order];
        self.around.go(cx, |wall, _| {
            let holds = wall.held(part) == 0;
            wall.hold(part, holds);
        });
    }
}
