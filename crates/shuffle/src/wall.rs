use std::{
    collections::{HashMap, VecDeque},
    sync::atomic::{AtomicU64, Ordering},
};

use freshcoat_kit::{Base, CollectionID, Dice, EffectKind, PhotoBase, PictureID, Recipe, ShuffleOptions, Shuffler, Taste};
use freshcoat_model::{PhotoInHand, WallpaperModel};
use gpui::{App, AppContext, Context, Entity, Global, SharedString, Subscription, WeakEntity};

use crate::{
    WallGrid, WallPainter,
    deal::Answer,
    variations,
    wall_painter::{PhotoMissing, Tile},
};

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub type TileID = u64;

#[derive(Clone, Debug, PartialEq)]
pub struct WallTile {
    pub id: TileID,
    pub recipe: Recipe,
    /// "Ember Pour", or a finish: "Engraved".
    pub name: SharedString,
}

impl WallTile {
    pub fn new(recipe: Recipe) -> Self {
        let name = Shuffler::name(&recipe, None);
        Self::named(recipe, name)
    }

    pub fn named(recipe: Recipe, name: impl Into<SharedString>) -> Self {
        Self { id: next_id(), recipe, name: name.into() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub id: u64,
    pub tiles: Vec<WallTile>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Kept {
    pub id: PictureID,
    /// The library had it before, so taking it out of the tray must not delete it.
    pub was_there: bool,
    /// The collections it was put into from here. It may have been taken out of one since.
    pub joined: Vec<CollectionID>,
    /// What it was called then.
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Picker {
    Kept,
    Colours,
    Effects,
    Text,
    Crop,
    Photos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Space,
    Left,
    Right,
    Up,
    Down,
    Enter,
    Escape,
}

/// The Shuffle page's memory: every wall so far, what you point at, what you kept and what the next wall may use.
/// It outlives the page, so the walls of the last visit are still an arrow away. To change it, use its methods.
pub struct ShuffleWall {
    pub options: ShuffleOptions,
    pub sheets: Vec<Sheet>,
    pub index: usize,
    pub selected: Option<usize>,
    /// The arrows chose the tile, so they go on moving between tiles.
    pub(crate) by_keys: bool,
    /// The chosen tile fills the window.
    pub is_open: bool,
    /// Set by "More like this": walls are takes on this picture.
    pub like: Option<WallTile>,
    pub photo: Option<PhotoInHand>,
    pub photo_is_missing: bool,
    /// What is kept from now on goes there, too. See `into`.
    pub collection: Option<CollectionID>,
    /// The notice that offers to move the ones before.
    pub(crate) offer: Option<u64>,
    pub(crate) tray: Vec<Kept>,
    pub(crate) kept_tiles: HashMap<TileID, PictureID>,
    pub picker: Option<Picker>,
    /// Counts up when what the tiles show changes, so it has to be drawn again.
    pub(crate) revision: usize,
    /// The next `arrive` finds the wall as it is.
    pub stays_put: bool,
    pub dice: Dice,
    pub painter: Entity<WallPainter>,
    /// One picture after the other instead of walls of twelve. See `deal`.
    pub(crate) is_single: bool,
    pub(crate) ahead: VecDeque<WallTile>,
    pub(crate) answers: Vec<Answer>,
    /// Loads the dice when one picture comes after the other.
    pub(crate) taste: Taste,
    /// The drums lie open.
    pub(crate) has_drums: bool,
    _heard: Subscription,
}

struct Pair {
    model: WeakEntity<WallpaperModel>,
    free: Entity<ShuffleWall>,
    photo: Entity<ShuffleWall>,
}

#[derive(Default)]
struct Pairs(Vec<Pair>);

impl Global for Pairs {}

impl ShuffleWall {
    pub const REMEMBERED: usize = 40;

    pub fn new(painter: Entity<WallPainter>, cx: &mut Context<Self>) -> Self {
        let heard = cx.subscribe(&painter, |own, _, _: &PhotoMissing, cx| {
            own.photo_is_missing = own.photo.is_some();
            cx.notify();
        });
        Self {
            options: ShuffleOptions::default(),
            sheets: Vec::new(),
            index: 0,
            selected: None,
            by_keys: false,
            is_open: false,
            like: None,
            photo: None,
            photo_is_missing: false,
            collection: None,
            offer: None,
            tray: Vec::new(),
            kept_tiles: HashMap::new(),
            picker: None,
            revision: 0,
            stays_put: false,
            dice: Dice::fresh(),
            painter,
            is_single: false,
            ahead: VecDeque::new(),
            answers: Vec::new(),
            taste: Taste::default(),
            has_drums: false,
            _heard: heard,
        }
    }

    /// For the page that shows one picture at a time.
    pub fn single(mut self) -> Self {
        self.is_single = true;
        self
    }

    /// Each model has two: one for fresh pictures, one for the photo in hand.
    pub fn of(model: &Entity<WallpaperModel>, photo: bool, cx: &mut App) -> Entity<Self> {
        let pairs = &mut cx.default_global::<Pairs>().0;
        pairs.retain(|pair| pair.model.upgrade().is_some());
        if let Some(pair) = pairs.iter().find(|pair| pair.model.entity_id() == model.entity_id()) {
            return if photo { pair.photo.clone() } else { pair.free.clone() };
        }
        let mut make = |is_single: bool| {
            let painter = WallPainter::of(model.read(cx));
            let painter = cx.new(|_| painter);
            cx.new(|cx| Self { is_single, ..Self::new(painter, cx) })
        };
        let (free, on_photo) = (make(true), make(false));
        let wall = if photo { on_photo.clone() } else { free.clone() };
        cx.default_global::<Pairs>().0.push(Pair { model: model.downgrade(), free, photo: on_photo });
        wall
    }

    // Walls ---------------------------------------------------------------------------------------------------------

    pub fn sheet(&self) -> Option<&Sheet> {
        self.sheets.get(self.index)
    }

    pub fn tiles(&self) -> &[WallTile] {
        self.sheet().map_or(&[], |sheet| &sheet.tiles)
    }

    pub fn tile(&self) -> Option<&WallTile> {
        self.selected.and_then(|index| self.tiles().get(index))
    }

    pub fn can_go_back(&self) -> bool {
        self.index > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.index + 1 < self.sheets.len()
    }

    pub(crate) fn drawing(&self, tile: &WallTile, cx: &mut App) -> Tile {
        self.painter.update(cx, |painter, _| painter.picture(tile))
    }

    /// Called when the page appears, and when another photo takes the place of the last one.
    pub fn arrive(&mut self, next: Option<PhotoInHand>) {
        let stays = std::mem::take(&mut self.stays_put);
        if stays && self.sheet().is_some() && !self.is_other(next.as_ref()) {
            return;
        }
        self.start_over(next);
        self.shuffle();
    }

    /// The same for a picture from another page: the visit starts with it and eleven more like it.
    pub fn arrive_with(&mut self, tile: WallTile) {
        self.start_over(None);
        self.more_like(&tile);
        self.stays_put = true;
    }

    fn is_other(&self, next: Option<&PhotoInHand>) -> bool {
        next.map(|next| &next.photo.source) != self.photo.as_ref().map(|photo| &photo.photo.source)
    }

    /// The tray and what the last visit kept into are gone.
    fn start_over(&mut self, next: Option<PhotoInHand>) {
        let is_other = self.is_other(next.as_ref());
        self.photo_is_missing = false;
        self.tray.clear();
        self.kept_tiles.clear();
        self.answers.clear();
        (self.like, self.picker) = (None, None);
        self.collection = next.as_ref().and_then(|photo| photo.collection.clone());
        if is_other || next.is_some() {
            self.sheets.clear();
            self.index = 0;
            self.options = ShuffleOptions::default();
        }
        self.photo = next;
    }

    /// Twelve new ones. Earlier walls stay reachable.
    pub fn shuffle(&mut self) {
        if self.is_single {
            return self.deal_anew();
        }
        let tiles: Vec<WallTile> = if let Some(like) = self.like.clone() {
            let original = WallTile::named(like.recipe.clone(), like.name.clone());
            if let Some(kept) = self.kept_tiles.get(&like.id).cloned() {
                self.kept_tiles.insert(original.id, kept);
            }
            let wild = self.options.wild.max(0.5);
            let more = (1..WallGrid::COUNT)
                .map(|_| WallTile::named(variations::like(&like.recipe, wild, &mut self.dice), like.name.clone()))
                .collect::<Vec<_>>();
            [vec![original], more].concat()
        } else if let Some(photo) = &self.photo {
            // The first wall is the hand-picked one; it has no room for filters.
            let is_first = self.sheets.is_empty() && self.options == ShuffleOptions::default();
            let named = if is_first {
                Shuffler::finishes(&photo.photo, None, &mut self.dice)
            } else {
                variations::finishes(&photo.photo, &self.options, &mut self.dice)
            };
            named.into_iter().map(|(name, recipe)| WallTile::named(recipe, name)).collect()
        } else {
            Shuffler::recipes(WallGrid::COUNT, &self.options, &mut self.dice).into_iter().map(WallTile::new).collect()
        };
        self.put_up(tiles);
    }

    pub(crate) fn put_up(&mut self, tiles: Vec<WallTile>) {
        self.sheets.push(Sheet { id: next_id(), tiles });
        let extra = self.sheets.len().saturating_sub(Self::REMEMBERED);
        self.sheets.drain(..extra);
        self.index = self.sheets.len() - 1;
        self.revision += 1;
        self.select(None, false);
    }

    pub fn go(&mut self, step: isize) {
        let next = self.index.saturating_add_signed(step).min(self.sheets.len().saturating_sub(1));
        if next != self.index {
            self.index = next;
            self.revision += 1;
            self.select(None, false);
        }
    }

    /// What the next wall may use. The wall changes right away; the one before is an arrow away.
    pub fn change(&mut self, edit: impl FnOnce(&mut ShuffleOptions)) {
        let mut next = self.options.clone();
        edit(&mut next);
        if next != self.options {
            self.options = next;
            self.shuffle();
        }
    }

    /// Adds an effect to the allowed ones or takes it out. None left means any.
    pub fn toggle(&mut self, effect: EffectKind) {
        self.change(|options| {
            let mut chosen = options.effects.take().unwrap_or_default();
            match chosen.iter().position(|there| *there == effect) {
                Some(index) => drop(chosen.remove(index)),
                None => chosen.push(effect),
            }
            options.effects = Some(chosen).filter(|chosen| !chosen.is_empty());
        });
    }

    pub fn more_like(&mut self, tile: &WallTile) {
        self.like = Some(tile.clone());
        self.picker = None;
        if self.is_single {
            return self.deal_like(tile);
        }
        self.shuffle();
    }

    pub fn stop_like(&mut self) {
        self.like = None;
        if self.is_single {
            return self.look_ahead_anew();
        }
        self.shuffle();
    }

    // Pointing ------------------------------------------------------------------------------------------------------

    pub fn select(&mut self, next: Option<usize>, by_keys: bool) {
        self.by_keys = by_keys && next.is_some();
        self.is_open &= next.is_some();
        self.selected = next;
    }

    /// The pointer moved to a tile or left them.
    pub fn point_at(&mut self, next: Option<usize>) {
        if self.picker.is_none() && !self.is_open && next != self.selected {
            self.select(next, false);
        }
    }

    pub fn pick(&mut self, picker: Option<Picker>) {
        self.picker = picker;
        if picker.is_some() {
            self.select(None, false);
        }
    }

    /// Opens a picker, or closes it again.
    pub fn turn(&mut self, picker: Picker) {
        self.pick(Some(picker).filter(|picker| self.picker != Some(*picker)));
    }

    pub fn open(&mut self, index: usize) {
        if self.picker.take().is_none() {
            self.select(Some(index), self.by_keys);
            self.is_open = self.tile().is_some();
        }
    }

    pub fn close(&mut self) {
        self.is_open = false;
    }

    /// The next picture in the big look, round and round.
    pub fn step(&mut self, by: isize) {
        let count = self.tiles().len() as isize;
        if let Some(selected) = self.selected.filter(|_| count > 0) {
            self.select(Some((selected as isize + by).rem_euclid(count) as usize), self.by_keys);
        }
    }

    /// The wall and its dock lie open, with nothing over them.
    pub(crate) fn is_calm(&self) -> bool {
        self.picker.is_none() && !self.is_open && !self.photo_is_missing
    }

    /// Returns false when the key means nothing here, so the window can have it.
    pub fn press(&mut self, key: Key, model: &Entity<WallpaperModel>, cx: &mut App) -> bool {
        match key {
            Key::Space => {
                self.shuffle();
                model.update(cx, |model, cx| model.know_tip("shuffle/new", cx));
            }
            Key::Escape if self.picker.is_some() => self.picker = None,
            Key::Escape if self.is_open => self.close(),
            Key::Escape if self.selected.is_some() => self.select(None, false),
            Key::Escape => return false,
            Key::Enter => {
                let Some(tile) = self.tile().filter(|_| self.picker.is_none()).cloned() else { return false };
                self.keep(&tile, model, cx);
            }
            Key::Left | Key::Right => {
                let step = if key == Key::Left { -1 } else { 1 };
                match self.selected.filter(|_| self.by_keys) {
                    _ if self.is_open => self.step(step),
                    Some(selected) => self.select(Some(WallGrid::step(selected, step, 0)), true),
                    None => self.go(step),
                }
            }
            Key::Up | Key::Down if !self.is_open => {
                let step = if key == Key::Up { -1 } else { 1 };
                self.picker = None;
                self.select(Some(self.selected.map_or(0, |selected| WallGrid::step(selected, 0, step))), true);
            }
            Key::Up | Key::Down => {}
        }
        true
    }

    // Photo ---------------------------------------------------------------------------------------------------------

    /// Moves the crop on every wall. Pictures that were kept keep theirs.
    pub fn crop(&mut self, edit: impl FnOnce(&mut PhotoBase)) {
        let Some(photo) = &mut self.photo else { return };
        let mut next = photo.photo.clone();
        edit(&mut next);
        next.zoom = next.zoom.clamp(1.0, 3.0);
        next.focus_x = next.focus_x.clamp(0.0, 1.0);
        next.focus_y = next.focus_y.clamp(0.0, 1.0);
        if next == photo.photo {
            return;
        }
        photo.photo = next.clone();
        self.kept_tiles.clear();
        for tile in self.sheets.iter_mut().flat_map(|sheet| &mut sheet.tiles).chain(&mut self.like) {
            tile.recipe.base = Base::Photo(next.clone());
        }
        self.revision += 1;
    }

    pub fn photo_arrived(&mut self) {
        self.photo_is_missing = false;
    }
}
