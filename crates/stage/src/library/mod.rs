//! Add pictures: everything a collection can be filled with, over the timeline. A click puts it in or takes it out, a drag
//! puts it at its place.

mod grid;
mod mac;
mod tile;

use std::{collections::HashMap, sync::Arc};

use freshcoat_desktop::{DefaultWallpaper, DefaultWallpaperScan};
use freshcoat_kit::{
    Dice, Mode, PhotoBaseSource, Picture, PictureID, PictureKind, PictureSlot, Recipe, ShuffleOptions, Shuffler, SunLight,
};
use freshcoat_model::{Draft, RingItem, Route, WallpaperModel};
use freshcoat_ui::{
    FADE, Follow, HOVER, Icon, Many, Presence, SNAPPY, button, context_menu, fade::fade, fg, motion::smoothstep, muted, poster, sans,
    segment, segmented, text,
};
use gpui::{
    AnyElement, App, Axis, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels,
    Point, ScrollEvent, StatefulInteractiveElement, Styled, Task, Window, div, point, prelude::FluentBuilder, px,
};

use crate::{
    frame::{INSET, PAD, ROW},
    hand::{Face, Held, Hold, Place},
    page::{Scene, StagePage},
    parts::{swap, video_seconds},
};
use grid::{GAP, Grid, UNDER_HEAD};
use mac::Preview;
pub use mac::{load_mac, mac_state};
use tile::{Badge, Cell, cell_el};

pub(crate) struct Library {
    pub open: Presence,
    tab: PictureKind,
    tabs: Many<PictureKind>,
    scan: Option<Arc<DefaultWallpaperScan>>,
    looking: Option<Task<()>>,
    /// As many photos had come in when `scan` was taken over.
    arrivals: usize,
    previews: HashMap<String, Preview>,
    scrolls: [Follow; 3],
    pub mouse: Option<Point<Pixels>>,
    over: Many<RingItem>,
    on: Many<RingItem>,
    lifted: Many<RingItem>,
    /// Column and row of each picture, so they glide when one comes or goes before them.
    across: Many<(PictureKind, RingItem)>,
    down: Many<(PictureKind, RingItem)>,
}

impl Library {
    pub fn new(is_open: bool) -> Self {
        let mut tabs = Many::new(FADE);
        tabs.snap(PictureKind::Drawn, 1.0);
        Self {
            open: Presence::new(is_open, SNAPPY),
            tab: PictureKind::Drawn,
            tabs,
            scan: None,
            looking: None,
            arrivals: 0,
            previews: HashMap::new(),
            scrolls: [Follow::new(0.0, SNAPPY); 3],
            mouse: None,
            over: Many::new(HOVER),
            on: Many::new(FADE),
            lifted: Many::new(FADE),
            across: Many::new(SNAPPY),
            down: Many::new(SNAPPY),
        }
    }

    pub fn scan(&self) -> Option<&Arc<DefaultWallpaperScan>> {
        self.scan.as_ref()
    }
}

/// What one place of the grid holds.
struct Entry {
    item: RingItem,
    name: String,
    picture: Option<PictureID>,
    recipe: Option<Recipe>,
    mac: Option<DefaultWallpaper>,
    /// Its file is on this Mac.
    is_here: bool,
}

impl StagePage {
    pub(crate) fn open_library(&mut self, open: bool, cx: &mut Context<Self>) {
        self.library.open.show(open);
        if open {
            self.unfold(false, cx);
            let model = self.model.clone();
            self.library.look(&model, cx);
        }
        cx.notify();
    }

    /// Photos came in that you should see.
    pub(crate) fn show_photos(&mut self, cx: &mut Context<Self>) {
        self.library.tab = PictureKind::Photo;
        self.open_library(true, cx);
    }

    fn entries(&self, kind: PictureKind, cx: &App) -> Vec<Entry> {
        let model = self.model.read(cx);
        let own = |picture: &Picture| Entry {
            item: RingItem::Picture(picture.id.clone()),
            name: picture.name.clone(),
            picture: Some(picture.id.clone()),
            recipe: Some(picture.recipe.clone()),
            mac: None,
            is_here: true,
        };
        if kind != PictureKind::Mac {
            return model.pictures_of(kind).into_iter().map(own).collect();
        }
        // The ones with something on them. As they are, they appear as macOS's own.
        let is_plain = |picture: &Picture| picture.recipe.photo().is_some_and(|photo| picture.recipe == Recipe::plain(photo.clone()));
        let of_mac = model.pictures_of(kind);
        let plain = |id: &str| {
            let is_it = |photo: &freshcoat_kit::PhotoBase| matches!(&photo.source, PhotoBaseSource::Mac(other) if other == id);
            of_mac.iter().find(|picture| is_plain(picture) && picture.recipe.photo().is_some_and(is_it))
        };
        let mut all: Vec<Entry> = of_mac.iter().filter(|picture| !is_plain(picture)).map(|picture| own(picture)).collect();
        let Some(scan) = &self.library.scan else { return all };
        all.extend(scan.items.iter().map(|mac| {
            let kept = plain(&mac.id);
            Entry {
                item: RingItem::Mac(mac.id.clone()),
                name: kept.map_or_else(|| mac.title.clone(), |kept| kept.name.clone()),
                picture: kept.map(|kept| kept.id.clone()),
                recipe: None,
                is_here: scan.file(mac).is_some(),
                mac: Some(mac.clone()),
            }
        }));
        all
    }

    /// Whether the collection shows it.
    fn uses(&self, scene: &Scene, id: &PictureID) -> bool {
        if !scene.is_sun() {
            return scene.all.pictures.contains(id);
        }
        SunLight::ALL.into_iter().any(|light| scene.all.sun_slot(light).is_some_and(|slot| slot.picture == *id))
    }

    /// The part of the panel over its first row.
    pub(crate) fn shelf(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let frame = scene.frame;
        if frame.open <= 0.001 {
            self.library.mouse = None;
            return None;
        }
        let tab = self.library.tab;
        self.library.tabs.to(tab, 1.0);
        self.library.tabs.leave_others(&[tab], 0.0);
        let grid = Grid::new(&frame);
        let head = self.shelf_head(scene, cx);
        let kinds: Vec<PictureKind> = self.library.tabs.keys().copied().collect();
        let mut sheets = Vec::new();
        for kind in kinds {
            let much = smoothstep(0.35, 1.0, self.library.tabs.now(&kind, window).unwrap_or(0.0));
            if much > 0.0 || kind == tab {
                sheets.push(self.sheet(kind, much, &grid, scene, window, cx));
            }
        }
        let much = smoothstep(0.25, 0.9, frame.open);
        let el = div()
            .absolute()
            .left(px(INSET + 1.0))
            .top(px(frame.top() + 1.0))
            .w(px(frame.wide - 2.0 * INSET - 2.0))
            .h(px(frame.shelf()))
            .overflow_hidden()
            .opacity(much)
            .child(head)
            .children(sheets);
        Some(el.into_any_element())
    }

    fn shelf_head(&mut self, scene: &Scene, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.library.tab;
        let count = |kind: PictureKind| self.entries(kind, cx).len();
        let page = cx.entity();
        let tabs = PictureKind::ALL.map(|kind| {
            let part = segment(kind.title());
            if kind == PictureKind::Mac && self.library.scan.is_none() { part } else { part.count(count(kind)) }
        });
        let pick = move |at: usize, _: &mut Window, cx: &mut App| {
            page.update(cx, |own, cx| {
                own.library.tab = PictureKind::ALL[at];
                cx.notify();
            })
        };
        let hint = match (scene.is_sun(), self.light) {
            _ if self.files.is_some() => "Let go to add them".to_owned(),
            _ if tab == PictureKind::Photo && !scene.is_sun() => "Drop photos or videos anywhere on the window".to_owned(),
            (true, Some(light)) => format!("Click a picture for {}, or drag one onto any light", light.title()),
            (true, None) => "Click a picture to show it in six lights, or drag it onto one light".to_owned(),
            (false, _) if scene.all.mode == Mode::Single => "Click one to put it up, or drag it to its place".to_owned(),
            (false, _) => "Click to add or take out, or drag one to its place".to_owned(),
        };
        let make = |el: gpui::Div| {
            el.child(sans(text::BODY).whitespace_nowrap().text_color(muted()).child("Make a picture"))
                .child(button("shuffle", "Shuffle").small().icon(Icon::Shuffle).on_click(cx.listener(|own, _, _, cx| {
                    own.navigator.update(cx, |navigator, cx| navigator.open(Route::Shuffle, cx));
                })))
                .child(button("studio", "Studio").small().icon(Icon::Pencil).on_click(cx.listener(|own, _, _, cx| own.new_in_studio(cx))))
        };
        let choose = |el: gpui::Div| {
            el.child(
                button("choose", "Choose photos or videos")
                    .small()
                    .icon(Icon::PhotoPlus)
                    .on_click(cx.listener(|own, _, _, cx| own.choose_photos(cx))),
            )
        };
        let room = scene.frame.wide >= 1240.0;
        div()
            .absolute()
            .left(px(PAD - 1.0))
            .right(px(PAD - 1.0))
            .top(px(PAD - 1.0))
            .h(px(ROW))
            .flex()
            .items_center()
            .gap(px(20.0))
            .child(segmented("shelf-tabs", tabs, PictureKind::ALL.iter().position(|kind| *kind == tab).unwrap_or(0), pick))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .when(room, |el| el.child(sans(text::BODY).text_color(fg().opacity(0.72)).child(swap("shelf-hint", hint)))),
            )
            .child(div().flex().flex_none().items_center().gap(px(10.0)).map(|el| match tab {
                // The empty sheet has the button in its middle.
                PictureKind::Photo if count(tab) == 0 => el,
                PictureKind::Photo => choose(el),
                _ => make(el),
            }))
            .into_any_element()
    }

    fn sheet(
        &mut self,
        kind: PictureKind,
        much: f32,
        grid: &Grid,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entries = self.entries(kind, cx);
        let is_tab = kind == self.library.tab;
        let most = grid.most(entries.len());
        let at = PictureKind::ALL.iter().position(|other| *other == kind).unwrap_or(0);
        let scroll = &mut self.library.scrolls[at];
        if scroll.target() > most {
            scroll.to(most);
        }
        let scroll = scroll.now(window);
        let over = self.library.mouse.filter(|_| is_tab && !self.is_dragging()).and_then(|at| grid.index_at(at, scroll));
        let beyond = [scroll.max(0.0), (most - scroll).max(0.0)];
        let mut cells = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let key = (kind, entry.item.clone());
            let library = &mut self.library;
            library.across.to(key.clone(), (index % grid.columns) as f32);
            library.down.to(key.clone(), (index / grid.columns) as f32);
            let column = library.across.now(&key, window).unwrap_or(0.0);
            let y = library.down.now(&key, window).unwrap_or(0.0) * grid.pitch() - scroll;
            if y > grid.high + grid.pitch() * 0.6 || y + grid.pitch() < -grid.pitch() * 0.6 {
                library.previews.remove(match &entry.item {
                    RingItem::Mac(id) | RingItem::Picture(id) => id,
                });
                continue;
            }
            let cell = self.cell(entry, over == Some(index), scene, window, cx);
            let model = self.model.clone();
            let size = [grid.wide, grid.picture()];
            let el = fade(Axis::Vertical, beyond, move || cell_el(&cell, size, &model));
            let x = PAD - 1.0 + column * (grid.wide + GAP);
            cells.push(div().absolute().left(px(x)).top(px(y)).w(px(grid.wide)).child(el));
        }
        if is_tab {
            self.library.previews.retain(|id, _| entries.iter().any(|entry| entry.item == RingItem::Mac(id.clone())));
        }
        let page = cx.entity();
        let empty = entries.is_empty().then(|| self.nothing(kind, grid, scene.is_sun(), cx));
        let hears = div()
            .id(("sheet", at))
            .relative()
            .w(px(scene.frame.wide - 2.0 * INSET - 2.0))
            .h(px(grid.high))
            .overflow_hidden()
            .cursor_pointer()
            .on_hover(cx.listener(|own, on: &bool, _, cx| {
                if !*on {
                    own.library.mouse = None;
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|own, event: &MouseMoveEvent, _, cx| {
                own.library.mouse = Some(event.position);
                cx.notify();
            }))
            .on_scroll(cx.listener(move |own, event: &ScrollEvent, window, cx| {
                let by = f32::from(event.delta.pixel_delta(window.line_height()).y);
                let scroll = &mut own.library.scrolls[at];
                scroll.snap((scroll.target() - by).clamp(0.0, most));
                own.library.mouse = Some(event.position);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|own, event: &MouseDownEvent, window, cx| own.press_shelf(event, window, cx)))
            .children(cells)
            .children(empty);
        let menu = context_menu(("sheet-menu", at), hears).items(move |window, cx| StagePage::shelf_items(&page, window, cx));
        div().absolute().occlude().left_0().top(px(PAD - 1.0 + ROW + UNDER_HEAD)).opacity(much).child(menu).into_any_element()
    }

    fn cell(&mut self, entry: &Entry, over: bool, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> Cell {
        let is_on = entry.picture.as_ref().is_some_and(|id| self.uses(scene, id));
        let is_held = self.is_held(&entry.item);
        let preview = entry.mac.as_ref().and_then(|mac| self.preview(mac, window, cx));
        let model = self.model.read(cx);
        let is_dark = entry.picture.as_ref().is_some_and(|id| model.slot_is_dark(&PictureSlot::new(id.clone())) == Some(true));
        let seconds = entry.recipe.as_ref().and_then(|recipe| video_seconds(model, recipe));
        let badge = entry
            .mac
            .as_ref()
            .filter(|_| !entry.is_here)
            .and_then(|mac| Badge::new(mac_state(model, &mac.id, cx), mac.download.as_ref().map(|asset| asset.download_size)));
        let item = &entry.item;
        let library = &mut self.library;
        library.over.to(item.clone(), f32::from(over));
        library.on.to(item.clone(), f32::from(is_on));
        library.lifted.to(item.clone(), f32::from(is_held));
        let [over, on, lifted] =
            [&mut library.over, &mut library.on, &mut library.lifted].map(|many| many.now(item, window).unwrap_or(0.0));
        Cell {
            key: match item {
                RingItem::Picture(id) => format!("shelf-{id}").into(),
                RingItem::Mac(id) => format!("shelf-mac-{id}").into(),
            },
            name: entry.name.clone().into(),
            seconds,
            recipe: entry.recipe.clone(),
            is_mac: entry.mac.is_some(),
            preview,
            is_dark,
            can_add: entry.is_here,
            badge,
            over,
            on,
            there: 1.0 - 0.7 * lifted,
        }
    }

    fn entry_at(&self, at: Point<Pixels>, scene: &Scene, cx: &App) -> Option<(Entry, Place)> {
        let (grid, tab) = (Grid::new(&scene.frame), self.library.tab);
        let scroll = self.library.scrolls[PictureKind::ALL.iter().position(|kind| *kind == tab)?].at();
        let index = grid.index_at(at, scroll)?;
        Some((self.entries(tab, cx).into_iter().nth(index)?, grid.place(index, scroll)))
    }

    fn press_shelf(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(scene) = self.scene() else { return };
        let Some((entry, place)) = self.entry_at(event.position, &scene, cx) else { return };
        let face = match (&entry.recipe, &entry.item) {
            (Some(recipe), _) => Face::Recipe(Box::new(recipe.clone())),
            (None, RingItem::Mac(id)) => self.library.previews.get(id).and_then(Preview::image).map_or(Face::Empty, Face::Image),
            _ => Face::Empty,
        };
        self.hold(Hold::new(Held::Library { item: entry.item, face, is_here: entry.is_here }, event.position, place), cx);
    }

    pub(crate) fn click_shelf(&mut self, item: RingItem, _: &mut Window, cx: &mut Context<Self>) {
        let missing = match (&item, &self.library.scan) {
            (RingItem::Mac(id), Some(scan)) => scan.items.iter().find(|mac| mac.id == *id && scan.file(mac).is_none()).cloned(),
            _ => None,
        };
        match missing {
            Some(mac) => self.download(&mac, cx),
            None if self.library.open.is_shown() => self.use_item(&item, self.light, cx),
            None => self.click_spare(&item, cx),
        }
        cx.notify();
    }

    fn shelf_items(page: &gpui::Entity<Self>, window: &mut Window, cx: &mut App) -> Vec<freshcoat_ui::Item> {
        let own = page.read(cx);
        let Some(scene) = own.scene() else { return Vec::new() };
        let Some((entry, place)) = own.entry_at(window.mouse_position(), &scene, cx) else { return Vec::new() };
        let over = point(px(place[0] + place[2] / 2.0), px(place[1] + place[3]));
        match (&entry.mac, &entry.picture) {
            (Some(mac), kept) => Self::mac_items(page, &mac.id, &entry.name, kept.as_ref(), entry.is_here, cx),
            (None, Some(id)) => Self::picture_items(page, id, over, cx),
            (None, None) => Vec::new(),
        }
    }

    /// While a tab has nothing: what it is for.
    fn nothing(&mut self, kind: PictureKind, grid: &Grid, is_sun: bool, cx: &mut Context<Self>) -> AnyElement {
        let place = div().absolute().left(px(PAD - 1.0)).top_0().w(px(grid.wide * grid.columns as f32 + GAP * (grid.columns - 1) as f32));
        let place = place.h(px(grid.high)).flex().flex_col().items_center().justify_center();
        let is_held = self.files.is_some();
        match kind {
            PictureKind::Photo => place
                .rounded(px(12.0))
                .border_1()
                .border_dashed()
                .border_color(fg().opacity(if is_held { 0.8 } else { 0.3 }))
                .bg(fg().opacity(if is_held { 0.14 } else { 0.04 }))
                .child(poster(if is_held { "Let go" } else { "Photos or videos" }, 44.0, 118.0))
                .child(sans(text::BODY).mt(px(12.0)).text_color(fg().opacity(0.78)).child(if is_sun {
                    "Drop them here, then give one a light of the day. Freshcoat keeps its own copy."
                } else {
                    "Drop them here and they join the collection. Freshcoat keeps its own copy."
                }))
                .child(
                    div()
                        .mt(px(18.0))
                        .child(button("choose-first", "Choose files").main().on_click(cx.listener(|own, _, _, cx| own.choose_photos(cx)))),
                )
                .into_any_element(),
            PictureKind::Mac if self.library.scan.is_none() => {
                place.child(sans(text::BODY).text_color(muted()).child("Looking for macOS's wallpapers…")).into_any_element()
            }
            PictureKind::Mac => {
                place.child(sans(text::BODY).text_color(muted()).child("macOS's wallpapers aren't on this Mac.")).into_any_element()
            }
            PictureKind::Drawn => place
                .child(sans(text::BODY).text_color(muted()).child("Nothing made yet. Shuffle shows you a wall of new ones."))
                .into_any_element(),
        }
    }

    /// Something new to start from, and it comes back into this collection.
    fn new_in_studio(&mut self, cx: &mut Context<Self>) {
        let recipe = Shuffler::recipe(&ShuffleOptions::default(), &mut Dice::fresh());
        let name = Shuffler::name(&recipe, None);
        let draft = Draft { collection: Some(self.id.clone()), ..Draft::new(recipe, name) };
        self.model.update(cx, |model, _| model.draft = Some(draft));
        self.navigator.update(cx, |navigator, cx| navigator.open(Route::Studio, cx));
    }

    fn choose_photos(&mut self, cx: &mut Context<Self>) {
        let chosen = self.model.read(cx).choose_photos();
        cx.spawn(async move |this, cx| {
            let files = chosen.await;
            if !files.is_empty() {
                this.update(cx, |own, cx| own.bring(files, None, None, cx)).ok();
            }
        })
        .detach();
    }
}

pub(crate) type Model = gpui::Entity<WallpaperModel>;
