//! Freshcoat in the menu bar: what is on, Skip, the collections to switch to.

mod glyph;
mod item;
mod thumb;

use std::{collections::HashMap, time::Duration};

use freshcoat_kit::{PictureSlot, PixelSize, Showing};
use freshcoat_model::{HomeText, Moving, OnNow, Route, Section, WallpaperModel};
use freshcoat_render::{Drawn, Pending, Priority};
use gpui::{App, AppContext, Context, Entity, Task};

pub use glyph::photograph;
pub use item::{Entry, Row};

use crate::ask::{Ask, Asks};

/// In pixels: twice what they take in the menu.
const BIG: (u32, u32) = (88, 56);
const SMALL: (u32, u32) = (60, 40);
const MOST: usize = 12;

/// A picture in one of the two sizes.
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
    let screens = model.displays().iter().filter_map(|display| model.showing(Some(&display.id))).map(|now| (now.slot, BIG));
    let sets = model.collections_in_order().into_iter().take(MOST).filter_map(|set| Some((model.slot_now(set)?, SMALL)));
    let recent = model.recent().into_iter().map(|recent| (PictureSlot::new(recent.picture), SMALL));
    let mut all: Vec<_> = screens.chain(sets).chain(recent).collect();
    if let Some(now) = model.on_now().now {
        all.push((now.slot, BIG));
    }
    let mut seen = std::collections::HashSet::new();
    all.retain(|key| seen.insert(key.clone()));
    all
}

/// The menu, from the top.
pub fn entries(model: &WallpaperModel, pictures: &Pictures) -> Vec<Entry> {
    let drawn = |slot: Option<PictureSlot>, size| pictures.get(&(slot?, size)).cloned();
    let page = |showing: Option<&Showing>| match showing {
        Some(Showing::Collection(id)) => Ask::Go(Route::Collection(id.clone())),
        _ => Ask::Open,
    };
    let mut all = Vec::new();
    let each: Vec<_> = model.displays().iter().filter(|_| model.state().separate && model.displays().len() > 1).collect();
    for display in &each {
        let text = freshcoat_model::words::ScreenText::new(&display.id, model);
        let running = model.running(Some(&display.id));
        let mut row =
            Row::new(running.map_or("Your own wallpaper".into(), |_| text.title.clone()), page(running.map(|running| &running.showing)));
        let what = text.problem.or(text.next).unwrap_or(text.rhythm);
        row.detail = Some(format!("{}, {what}", display.name));
        row.picture = drawn(running.and(model.showing(Some(&display.id))).map(|now| now.slot), BIG);
        all.push(Entry::Row(row));
    }
    let on = model.on_now();
    if each.is_empty() {
        let text = model.bar_text(&on);
        let mut row = Row::new(text.title, page(on.showing.as_ref().filter(|_| on.is_set)));
        row.detail = Some(text.line);
        row.picture = drawn(on.now.as_ref().filter(|_| on.is_set).map(|now| now.slot.clone()), BIG);
        all.push(Entry::Row(row));
    }
    all.extend(model.moving().map(|moving| Entry::Row(moving_row(&moving))));
    all.extend(what_it_does(model, &on, pictures));
    let sets = model.collections_in_order();
    if !sets.is_empty() {
        all.push(Entry::Line);
        all.push(Entry::Heading("Collections".into()));
    }
    for set in sets.iter().take(MOST) {
        let showing = Showing::Collection(set.id.clone());
        let slot = model.slot_now(set);
        let mut row = Row::new(set.name.clone(), slot.is_some().then(|| Ask::Set(showing.clone())));
        row.is_on = on.is_set && on.showing.as_ref() == Some(&showing);
        row.picture = drawn(slot, SMALL);
        all.push(Entry::Row(row));
    }
    if sets.len() > MOST {
        all.push(Entry::Row(Row::new("All Collections…", Ask::Go(Route::Library(Section::Collections)))));
    }
    all.push(Entry::Line);
    all.push(Entry::Row(Row::new("Open Freshcoat", Ask::Open)));
    if let Some(version) = model.newer_version() {
        all.push(Entry::Row(Row::new(format!("Freshcoat {version} is here…"), Ask::LookForUpdates)));
    }
    all.push(Entry::Row(Row::new("Settings…", Ask::Go(Route::Settings))));
    all.push(Entry::Line);
    all.push(Entry::Row(Row::new("Quit Completely", Ask::Quit)));
    all
}

/// What the picture that is on can do. Only what changes something.
fn what_it_does(model: &WallpaperModel, on: &OnNow, pictures: &Pictures) -> Vec<Entry> {
    let row = |title: String, symbol, act| Entry::Row(Row { symbol: Some(symbol), ..Row::new(title, act) });
    let home = model.home_display();
    let home = home.as_deref();
    let mut all = Vec::new();
    if on.is_set && model.skipped(home).is_some() {
        all.push(row(HomeText::skip(model.skip_target(on).as_deref()), "forward.end", Ask::Skip));
    }
    if model.stays(home) {
        let name = on.showing.as_ref().and_then(|showing| model.title_of(showing)).unwrap_or_default();
        all.push(row(format!("Go on with {}", HomeText::short(name, 22)), "play", Ask::GoOn));
    } else if model.can_stay(home) {
        all.push(row("Stay with this one".into(), "pin", Ask::Stay));
    } else if let Some(name) = model.left_name().filter(|_| !on.is_set) {
        all.push(row(format!("Go on with {}", HomeText::short(name, 22)), "play", Ask::GoOn));
    }
    if model.light_of_day(home).is_some() {
        all.push(row("Back to now".into(), "sun.max", Ask::BackToNow));
    }
    if let Some(to) = model.back() {
        all.push(row(format!("Back to {}", HomeText::short(&model.back_name(&to), 22)), "arrow.uturn.backward", Ask::GoBack(to)));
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
