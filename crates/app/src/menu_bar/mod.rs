//! Freshcoat in the menu bar: what is on, Back, Stay and Skip, the collections to switch to.

mod board;
mod glyph;
mod item;
mod look;
mod piece;
mod thumb;

use std::{collections::HashMap, time::Duration};

use freshcoat_kit::{PictureSlot, PixelSize, Showing, WallpaperCollection};
use freshcoat_model::{HomeText, Moving, OnNow, Route, Section, WallpaperModel};
use freshcoat_render::{Drawn, Pending, Priority};
use gpui::{App, AppContext, Context, Entity, Task};

pub use board::Board;
pub use glyph::photograph;
pub use item::{Entry, Row};
pub use look::photograph as photograph_board;

use crate::ask::{Ask, Asks};

/// In pixels: twice what they take in the menu.
const CARD: (u32, u32) = (546, 276);
const TILE: (u32, u32) = (174, 104);
const SMALL: (u32, u32) = (60, 40);
const TILES: usize = 6;

/// A picture in one of the three sizes.
type Small = (PictureSlot, (u32, u32));
type Pictures = HashMap<Small, Drawn>;

pub struct MenuBar {
    model: Entity<WallpaperModel>,
    asks: Asks,
    /// None while it is switched off in Settings.
    item: Option<item::MenuBarItem>,
    pictures: Pictures,
    soon: Option<Task<()>>,
    /// Waits for the pictures that are missing.
    loading: Option<Task<()>>,
    /// Something changed since, so there may be others to wait for.
    again: bool,
}

impl MenuBar {
    pub fn new(model: Entity<WallpaperModel>, asks: Asks, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            cx.observe(&model, |own: &mut Self, _, cx| own.renew(cx)).detach();
            let mut own = Self { model, asks, item: None, pictures: HashMap::new(), soon: None, loading: None, again: false };
            own.renew(cx);
            own
        })
    }

    /// Soon, once for everything that changes in one go.
    fn renew(&mut self, cx: &mut Context<Self>) {
        if !self.model.read(cx).has_menu_bar_item() {
            (self.item, self.soon, self.loading) = (None, None, None);
            self.pictures.clear();
            return;
        }
        if self.item.is_none() {
            let asks = self.asks.clone();
            self.item = item::MenuBarItem::new(move |ask| asks.tell(ask));
        }
        if self.soon.is_some() {
            return;
        }
        self.soon = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(150)).await;
            this.update(cx, |own, cx| {
                own.soon = None;
                own.show(cx);
                own.load(cx);
            })
            .ok();
        }));
        self.show(cx);
    }

    fn show(&self, cx: &App) {
        if let Some(item) = &self.item {
            item.show(entries(self.model.read(cx), &self.pictures));
        }
    }

    /// The text never waits for this.
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading.is_some() {
            self.again = true;
            return;
        }
        let wanted = self.wanted(cx);
        if wanted.is_empty() {
            return;
        }
        self.loading = Some(cx.spawn(async move |this, cx| {
            for (key, picture) in wanted {
                if let Ok(drawn) = picture.get().await
                    && this.update(cx, |own, _| own.pictures.insert(key, drawn)).is_err()
                {
                    return;
                }
            }
            this.update(cx, |own, cx| {
                own.loading = None;
                own.show(cx);
                if std::mem::take(&mut own.again) {
                    own.load(cx);
                }
            })
            .ok();
        }));
    }

    /// The small pictures the menu shows and doesn't have yet. Ones it no longer shows go.
    fn wanted(&mut self, cx: &App) -> Vec<(Small, Pending)> {
        let model = self.model.read(cx);
        let slots = slots(model);
        self.pictures.retain(|key, _| slots.contains(key));
        let missing = slots.into_iter().filter(|key| !self.pictures.contains_key(key));
        missing
            .filter_map(|key| {
                let recipe = model.recipe(&key.0)?;
                let size = PixelSize::new(key.1.0, key.1.1);
                Some((key, model.pool.thumbnail(&recipe, size, false, Priority::Visible)))
            })
            .collect()
    }
}

fn slots(model: &WallpaperModel) -> Vec<Small> {
    let on = model.on_now();
    let screens = model.displays().iter().filter_map(|display| model.showing(Some(&display.id))).map(|now| (now.slot, CARD));
    let sets = tiles(model, &on).into_iter().filter_map(|set| Some((model.slot_now(set)?, TILE)));
    let recent = model.recent().into_iter().map(|recent| (PictureSlot::new(recent.picture), SMALL));
    let mut all: Vec<_> = screens.chain(sets).chain(recent).collect();
    // What Skip and Back lead to is there before somebody presses them: the menu stays open.
    let next = on.now.as_ref().and_then(|now| now.next.clone());
    let back = model.back().map(|to| PictureSlot::new(to.picture));
    all.extend(on.now.map(|now| now.slot).into_iter().chain(next).chain(back).map(|slot| (slot, CARD)));
    let mut seen = std::collections::HashSet::new();
    all.retain(|key| seen.insert(key.clone()));
    all
}

/// The menu, from the top.
pub fn entries(model: &WallpaperModel, pictures: &Pictures) -> Vec<Entry> {
    let on = model.on_now();
    let sets = model.collections_in_order();
    let all = (sets.len() > TILES).then(|| Row::new(format!("All {}", sets.len()), Ask::Go(Route::Library(Section::Collections))));
    let mut entries = vec![Entry::Board(Board {
        cards: cards(model, &on, pictures),
        buttons: buttons(model, &on),
        tiles: tiles(model, &on).into_iter().map(|set| tile(model, set, &on, pictures)).collect(),
        all,
    })];
    entries.extend(more_about_it(model, pictures));
    entries.extend(model.moving().map(|moving| Entry::Row(moving_row(&moving))));
    entries.push(Entry::Line);
    entries.push(Entry::Row(Row::new("Open Freshcoat", Ask::Open)));
    if let Some(version) = model.newer_version() {
        entries.push(Entry::Row(Row::new(format!("Freshcoat {version} is here…"), Ask::LookForUpdates)));
    }
    entries.push(Entry::Row(Row::new("Settings…", Ask::Go(Route::Settings))));
    entries.push(Entry::Line);
    entries.push(Entry::Row(Row::new("Quit Completely", Ask::Quit)));
    entries
}

/// What is on: one card, or one for each display while they differ.
fn cards(model: &WallpaperModel, on: &OnNow, pictures: &Pictures) -> Vec<Row> {
    let drawn = |slot: Option<PictureSlot>| pictures.get(&(slot?, CARD)).cloned();
    let page = |showing: Option<&Showing>| match showing {
        Some(Showing::Collection(id)) => Ask::Go(Route::Collection(id.clone())),
        _ => Ask::Open,
    };
    if !model.state().separate || model.displays().len() < 2 {
        let text = model.bar_text(on);
        let mut row = Row::new(text.title, page(on.showing.as_ref().filter(|_| on.is_set)));
        row.detail = Some(text.line);
        row.picture = drawn(on.now.as_ref().filter(|_| on.is_set).map(|now| now.slot.clone()));
        return vec![row];
    }
    // The buttons are about the main one, so it comes first.
    let main = model.main_display().id;
    let mut displays: Vec<_> = model.displays().iter().collect();
    displays.sort_by_key(|display| display.id != main);
    let card = |display: &freshcoat_kit::DisplayInfo| {
        let text = freshcoat_model::words::ScreenText::new(&display.id, model);
        let running = model.running(Some(&display.id));
        let title = running.map_or("Your own wallpaper".into(), |_| text.title.clone());
        let mut row = Row::new(title, page(running.map(|running| &running.showing)));
        let what = text.problem.or(text.next).unwrap_or(text.rhythm);
        row.detail = Some(format!("{}\n{what}", HomeText::short(&display.name, 20)));
        row.picture = drawn(running.and(model.showing(Some(&display.id))).map(|now| now.slot));
        row
    };
    displays.into_iter().map(card).collect()
}

/// Back, Stay and Skip keep their places. What would change nothing can't be pressed.
fn buttons(model: &WallpaperModel, on: &OnNow) -> Vec<Row> {
    let button = |title: &str, symbol, detail: String, act| Row { symbol: Some(symbol), detail: Some(detail), ..Row::new(title, act) };
    let home = model.home_display();
    let home = home.as_deref();
    let to = model.back();
    let says = to.as_ref().map_or("Back".into(), |to| format!("Back to {}", HomeText::short(&model.back_name(to), 30)));
    let back = button("Back", "arrow.uturn.backward", says, to.map(Ask::GoBack));
    let go_on = |name: &str| button("Go on", "play.fill", format!("Go on with {}", HomeText::short(name, 30)), Some(Ask::GoOn));
    let middle = if model.stays(home) {
        Row { is_on: true, ..go_on(on.showing.as_ref().and_then(|showing| model.title_of(showing)).unwrap_or_default()) }
    } else if let Some(name) = model.left_name().filter(|_| !on.is_set) {
        go_on(name)
    } else {
        button("Stay", "pin", "Stay with this one".into(), model.can_stay(home).then_some(Ask::Stay))
    };
    let can_skip = on.is_set && model.skipped(home).is_some();
    let skip = button("Skip", "forward.end.fill", HomeText::skip(model.skip_target(on).as_deref()), can_skip.then_some(Ask::Skip));
    let all = vec![back, middle, skip];
    if all.iter().any(|row| row.act.is_some()) { all } else { Vec::new() }
}

/// The first collections, and always the one that is on.
fn tiles<'a>(model: &'a WallpaperModel, on: &OnNow) -> Vec<&'a WallpaperCollection> {
    let mut sets = model.collections_in_order();
    let is_on = |set: &WallpaperCollection| on.is_set && matches!(&on.showing, Some(Showing::Collection(id)) if *id == set.id);
    if let Some(at) = sets.iter().position(|set| is_on(set)).filter(|at| *at >= TILES) {
        sets.swap(at, TILES - 1);
    }
    sets.truncate(TILES);
    sets
}

fn tile(model: &WallpaperModel, set: &WallpaperCollection, on: &OnNow, pictures: &Pictures) -> Row {
    let showing = Showing::Collection(set.id.clone());
    let slot = model.slot_now(set);
    let mut row = Row::new(set.name.clone(), slot.is_some().then(|| Ask::Set(showing.clone())));
    row.is_on = on.is_set && on.showing.as_ref() == Some(&showing);
    row.picture = slot.and_then(|slot| pictures.get(&(slot, TILE)).cloned());
    row
}

fn more_about_it(model: &WallpaperModel, pictures: &Pictures) -> Vec<Entry> {
    let mut all = Vec::new();
    if model.light_of_day(model.home_display().as_deref()).is_some() {
        all.push(Entry::Row(Row { symbol: Some("sun.max"), ..Row::new("Back to now", Ask::BackToNow) }));
    }
    let recent = model.recent();
    if recent.len() > 1 {
        let rows = recent.into_iter().filter_map(|recent| {
            let detail = recent.collection.as_ref().and_then(|id| model.collection(id)).map(|own| HomeText::short(&own.name, 40));
            let picture = pictures.get(&(PictureSlot::new(recent.picture.clone()), SMALL)).cloned();
            Some(Row { detail, picture, ..Row::new(model.picture(&recent.picture)?.name.clone(), Ask::GoBack(recent)) })
        });
        all.push(Entry::More(Row { symbol: Some("clock.arrow.circlepath"), ..Row::new("Recent", None) }, rows.collect()));
    }
    all
}

/// How the picture gets to move on the lock screen, or that it doesn't. Settings has the rest.
fn moving_row(moving: &Moving) -> Row {
    let title = moving.words()[0].clone();
    let (detail, symbol) = match moving {
        Moving::Soon { share: None, .. } => ("Its video is made first".to_owned(), "lock"),
        Moving::Soon { .. } => (format!("{} of its video is ready", moving.much().unwrap_or_default()), "lock"),
        Moving::Waits { .. } => ("Its video is made then".to_owned(), "lock"),
        Moving::Now { .. } => ("Lock your Mac to see it".to_owned(), "lock"),
        Moving::Stands(_) => ("Settings says what helps".to_owned(), "exclamationmark.triangle"),
    };
    Row { detail: Some(detail), symbol: Some(symbol), ..Row::new(title, Ask::Go(Route::Settings)) }
}
