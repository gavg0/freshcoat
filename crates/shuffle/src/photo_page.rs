use std::{sync::Arc, time::Duration};

use freshcoat_kit::{PhotoBaseSource, Recipe};
use freshcoat_model::{Movement, Navigator, PageFrame, PhotoPeek, Route, WallpaperModel, page_frame, paint, tip_on};
use freshcoat_render::{MacPhotos, PhotoSource};
use freshcoat_ui::{FADE, Follow, Paint, Presence, SNAPPY, fg, flowing, ground, page, panel, sans};
use gpui::{
    App, Context, Div, Entity, ExternalPaths, FocusHandle, FontWeight, HoverListenerMode, InteractiveElement, IntoElement, KeyDownEvent,
    MouseMoveEvent, ParentElement, Pixels, Point, Render, StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder,
    px,
};

use crate::{
    Key, Picker, ShuffleWall, WallGrid, WallPainter, WallTile,
    actions::Around,
    ask::{ask_for_photo, drop_here, take},
    big_look::BigLook,
    cells::{Cell, Wants, pixels},
    dock::{DockPlace, Places, REACH},
    flow::Stand,
    paint::shade,
    pickers::Pickers,
};

/// What a drawing was asked for: anything else needs another one.
type Asked = (usize, u64, f32, u32);

/// The photo in hand in twelve finishes.
pub struct PhotoPage {
    around: Around,
    focus: FocusHandle,
    cells: Vec<Cell>,
    grid: Option<WallGrid>,
    big: BigLook,
    dock: DockPlace,
    /// The photo's own colours, for what fills with them, and whose they are.
    paint: Paint,
    painted_for: Option<(PhotoBaseSource, i64, Task<()>)>,
    pickers: Pickers,
    places: Places,
    /// Over everything while there is no photo, or its file is missing. With the name it was missing under.
    ask: Presence,
    missing: Option<String>,
    drop: Presence,
    /// What a video does here.
    film: Presence,
    /// How far up the notices sit.
    lift: Follow,
    pointer: Option<Point<Pixels>>,
    aiming: Option<(Option<usize>, Task<()>)>,
    painted: Option<(Asked, Task<()>)>,
    finer: Option<(Asked, Task<()>)>,
    waits: Option<Task<()>>,
}

impl PhotoPage {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let wall = ShuffleWall::of(&model, true, cx);
        let in_hand = model.read(cx).photo_in_hand.clone();
        let is_open_door = in_hand.is_none();
        // Nobody brought one: the page opens with the newest, and the others beside it.
        let photo = in_hand.or_else(|| model.read(cx).own_photos().into_iter().next());
        let is_asking = photo.is_none();
        if !is_asking {
            model.update(cx, |model, _| model.photo_in_hand.clone_from(&photo));
            wall.update(cx, |wall, _| {
                wall.arrive(photo);
                wall.pick(is_open_door.then_some(Picker::Photos));
            });
        }
        cx.observe(&model, |own, _, cx| {
            own.follow_photo(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&navigator, |_, _, cx| cx.notify()).detach();
        cx.observe(&wall, |_, _, cx| cx.notify()).detach();
        let painter = wall.read(cx).painter.clone();
        cx.observe(&painter, |_, _, cx| cx.notify()).detach();
        // A new visit may already show this wall when the page before it goes.
        cx.on_release(move |own, cx| {
            own.cells.clear();
            painter.update(cx, |painter, _| painter.tidy());
            own.put_photo_down(cx);
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            around: Around { wall, model, navigator },
            focus,
            cells: (0..WallGrid::COUNT).map(Cell::new).collect(),
            grid: None,
            big: BigLook::new(),
            dock: DockPlace::new(),
            paint: Paint::quiet(),
            painted_for: None,
            pickers: Pickers::default(),
            places: Places::default(),
            ask: Presence::new(is_asking, FADE),
            missing: None,
            drop: Presence::new(false, FADE),
            film: Presence::new(false, FADE),
            lift: Follow::new(REACH, SNAPPY),
            pointer: None,
            aiming: None,
            painted: None,
            finer: None,
            waits: None,
        }
    }

    /// The wall is closed, not only covered: a video that wasn't kept is no longer prepared.
    fn put_photo_down(&self, cx: &mut App) {
        let is_open = self.around.navigator.read(cx).pages().iter().any(|page| page.route == Route::Photo);
        let Some(photo) = self.around.wall.read(cx).photo.clone().filter(|_| !is_open) else { return };
        self.around.model.update(cx, |model, cx| {
            if model.photo_in_hand.as_ref().is_some_and(|own| own.photo.source == photo.photo.source) {
                model.photo_in_hand = None;
            }
            model.put_photos_down(&[photo], cx);
        });
    }

    /// Another photo took the place of the last one.
    fn follow_photo(&mut self, cx: &mut Context<Self>) {
        let next = self.around.model.read(cx).photo_in_hand.clone();
        let there = self.around.wall.read(cx).photo.as_ref().map(|photo| photo.photo.source.clone());
        if next.is_some() && next.as_ref().map(|next| &next.photo.source) != there.as_ref() {
            self.aiming = None;
            self.around.go(cx, |wall, _| {
                // Somebody who looks through them goes on doing so.
                let picker = wall.picker.filter(|picker| *picker == Picker::Photos);
                wall.arrive(next);
                wall.pick(picker);
            });
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let key = match stroke.key.as_str() {
            "space" => Key::Space,
            "left" => Key::Left,
            "right" => Key::Right,
            "up" => Key::Up,
            "down" => Key::Down,
            "enter" => Key::Enter,
            "escape" => Key::Escape,
            _ => return,
        };
        // A text field has them otherwise.
        if stroke.modifiers.modified() || !self.focus.is_focused(window) || self.ask.is_shown() {
            return;
        }
        // Holding space down would leave a trail of walls nobody looked at.
        let is_held = event.is_held && matches!(key, Key::Space | Key::Enter);
        // The pointer was on its way to a tile of the wall before, or to another one than the keys choose now.
        self.aiming = None;
        let model = self.around.model.clone();
        if is_held || self.around.go(cx, |wall, cx| wall.press(key, &model, cx)) {
            cx.stop_propagation();
        }
    }

    // Pointing ------------------------------------------------------------------------------------------------------

    fn on_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        // A new wall under a resting pointer stays whole until the pointer moves.
        let is_resting = self.pointer.is_some_and(|before| (event.position - before).magnitude() < 1.0);
        let Some(grid) = self.grid.filter(|_| !is_resting) else { return };
        self.pointer = Some(event.position);
        let wall = self.around.wall.read(cx);
        let holding = wall.selected.filter(|_| !wall.by_keys);
        self.aim(grid.index_at(event.position, holding), cx);
    }

    /// A short rest first, so crossing the wall doesn't make every tile jump.
    fn aim(&mut self, at: Option<usize>, cx: &mut Context<Self>) {
        let wall = self.around.wall.read(cx);
        // Between the tiles the pointer has no say in what the keys chose.
        if at == wall.selected || (at.is_none() && wall.by_keys) {
            return self.aiming = None;
        }
        // Its time goes on while the pointer moves within the tile.
        if self.aiming.as_ref().is_some_and(|(aimed, _)| *aimed == at) {
            return;
        }
        let rest = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(35)).await;
            this.update(cx, |this, cx| {
                this.aiming = None;
                this.around.go(cx, |wall, _| wall.point_at(at));
            })
            .ok();
        });
        self.aiming = Some((at, rest));
    }

    /// Out of the window, or onto the dock.
    fn leave(&mut self, cx: &mut Context<Self>) {
        (self.pointer, self.aiming) = (None, None);
        if !self.around.wall.read(cx).by_keys {
            self.around.go(cx, |wall, _| wall.point_at(None));
        }
    }

    fn on_click(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(grid) = self.grid else { return };
        let wall = self.around.wall.read(cx);
        if let Some(index) = grid.index_at(at, wall.selected).filter(|_| !wall.is_open) {
            self.aiming = None;
            self.around.go(cx, |wall, _| wall.open(index));
            self.around.model.update(cx, |model, cx| model.know_tip("shuffle/like", cx));
        }
    }

    // Drawing -------------------------------------------------------------------------------------------------------

    /// Has everything drawn that is seen, and the pointed tile finer.
    fn paint(&mut self, grid: &WallGrid, scale: f32, cx: &mut Context<Self>) {
        let wall = self.around.wall.read(cx);
        let (painter, revision, sheet) = (wall.painter.clone(), wall.revision, wall.sheet().map_or(0, |sheet| sheet.id));
        let sharp = WallPainter::height(pixels(grid.cell(0), grid.aspect, scale));
        let revision = revision + self.around.model.read(cx).shape_changes();
        let asked = (revision, sheet, grid.aspect, sharp);
        if self.painted.as_ref().is_none_or(|(there, _)| *there != asked) {
            let tiles = wall.tiles().to_vec();
            let job = painter.update(cx, |painter, cx| painter.paint(&tiles, f64::from(grid.aspect), sharp, cx));
            self.painted = Some((asked, job));
        }
        let wall = self.around.wall.read(cx);
        let Some((index, tile)) = wall.selected.zip(wall.tile().cloned()) else { return self.finer = None };
        let is_open = wall.is_open;
        let height = if is_open {
            pixels(grid.window(), grid.aspect, scale).round().min(5120.0) as u32
        } else {
            WallPainter::height(pixels(grid.grown(index), grid.aspect, scale))
        };
        let asked = (revision, tile.id, grid.aspect, height);
        if self.finer.as_ref().is_some_and(|(there, _)| *there == asked) {
            return;
        }
        let aspect = f64::from(grid.aspect);
        let job = cx.spawn(async move |_, cx| {
            if !is_open {
                cx.background_executor().timer(Duration::from_millis(120)).await;
            }
            painter.update(cx, |painter, cx| painter.paint_one(&tile, aspect, height, cx)).await;
        });
        self.finer = Some((asked, job));
    }

    /// The colours of the photo that is there. Until they are known the last ones stay.
    fn dress(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Paint {
        let wall = self.around.wall.read(cx);
        if let Some(photo) = wall.photo.as_ref().filter(|_| !wall.photo_is_missing).map(|photo| photo.photo.clone()) {
            let is_known = self.painted_for.as_ref().is_some_and(|(source, frame, _)| (source, *frame) == (&photo.source, photo.frame));
            if !is_known {
                let peek = PhotoPeek::load(&self.around.model, &photo, 160, cx);
                let reads = cx.spawn(async move |this, cx| {
                    let Some(peek) = peek.await else { return };
                    this.update(cx, |this, cx| {
                        this.paint = paint(peek.colors);
                        cx.notify();
                    })
                    .ok();
                });
                self.painted_for = Some((photo.source, photo.frame, reads));
            }
        }
        flowing("dock-paint", self.paint, false, window, cx)
    }

    /// The file may still come back.
    fn wait_for_photo(&mut self, cx: &mut Context<Self>) {
        let wall = self.around.wall.read(cx);
        let Some(source) = wall.photo.as_ref().filter(|_| wall.photo_is_missing).map(|photo| photo.photo.source.clone()) else {
            return self.waits = None;
        };
        if self.waits.is_some() {
            return;
        }
        let model = self.around.model.read(cx);
        let (shelf, mac) = (model.cache().shelf.clone(), model.mac.clone());
        self.waits = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(4)).await;
                let (shelf, mac, source) = (shelf.clone(), Arc::clone(&mac), source.clone());
                let look = cx.background_executor().spawn(async move {
                    if matches!(source, PhotoBaseSource::Mac(_)) {
                        MacPhotos::files(&*mac, true);
                    }
                    shelf.file(&source).is_some()
                });
                if look.await {
                    break;
                }
            }
            this.update(cx, |this, cx| {
                this.around.go(cx, |wall, _| {
                    wall.photo_arrived();
                    wall.shuffle();
                })
            })
            .ok();
        }));
    }
}

impl Render for PhotoPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_current = *self.around.navigator.read(cx).current() == Route::Photo;
        // A text field that was left has let go of the keys.
        if is_current && window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
        // Back from the Studio this page was still there. The next visit begins anew.
        if is_current && self.around.wall.read(cx).stays_put {
            self.around.wall.update(cx, |wall, _| wall.stays_put = false);
        }
        let model = self.around.model.read(cx);
        let grid = WallGrid::new(window.viewport_size(), model.main_display().size.aspect() as f32);
        let has_photo = model.photo_in_hand.is_some();
        let wall = self.around.wall.read(cx);
        let (selected, is_open, picker) = (wall.selected, wall.is_open, wall.picker);
        let tiles: Vec<WallTile> = wall.tiles().to_vec();
        if has_photo {
            self.missing = wall.photo.as_ref().filter(|_| wall.photo_is_missing).map(|photo| photo.name.clone()).or(self.missing.take());
        }
        self.ask.show(!has_photo || wall.photo_is_missing);
        let photo = wall.photo.as_ref().filter(|_| !wall.photo_is_missing);
        self.film.show(photo.is_some_and(|photo| matches!(model.movement(&Recipe::plain(photo.photo.clone())), Movement::Video(_))));
        self.wait_for_photo(cx);
        let ask = self.ask.now(window).min(1.0);
        if self.ask.is_gone() {
            self.missing = None;
        }

        let mut frame = page_frame(&self.around.model, &self.around.navigator, cx).wash(None);
        let dress = self.dress(window, cx);
        let panel = self.places.panel.get().filter(|_| picker.is_some()).map_or(0.0, |panel| f32::from(panel.size.height) + 10.0);
        self.lift.to(match () {
            () if self.ask.is_shown() => 14.0,
            () if is_open => BigLook::foot(window.viewport_size().width.into()),
            () => REACH + panel,
        });
        frame = frame.notice_inset(self.lift.now(window));
        if ask < 1.0 && has_photo {
            self.paint(&grid, window.scale_factor(), cx);
            frame = frame.child(self.wall(grid, tiles, selected, is_open, window, cx));
            frame = frame.children(film_line(self.film.now(window)));
            let pickers = self.pickers.render(picker, &self.around, &self.places, |_| Stand::Over(REACH + 10.0), window, cx);
            frame = frame
                .when(picker.is_some(), |el| {
                    let around = self.around.clone();
                    el.child(
                        div().id("leave-picker").absolute().inset_0().on_click(move |_, _, cx| around.go(cx, |wall, _| wall.pick(None))),
                    )
                })
                .children(self.dock.render(is_open, &self.around, &self.places, dress, window, cx))
                .children(pickers);
        }
        if ask > 0.0 {
            frame = frame.child(ask_for_photo(self.missing.as_deref(), &self.around, window).opacity(ask));
        }
        if !cx.has_active_drag() {
            self.drop.show(false);
        }
        let held = self.drop.now(window).min(1.0);
        let around = self.around.clone();
        let drop = move |files: &ExternalPaths, _: &mut Window, cx: &mut gpui::App| {
            take(files.paths().to_vec(), &around.model, &around.navigator, cx);
        };
        page()
            .id("photo-page")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_drag_move::<ExternalPaths>(cx.listener(|own, _, _, cx| {
                own.drop.show(true);
                cx.notify();
            }))
            .on_drop::<ExternalPaths>(drop.clone())
            // Also on top: the dock and the page that asks for a photo would keep the files from the page itself.
            .child(frame.when(held > 0.0, |el| el.child(drop_here(held, window).on_drop::<ExternalPaths>(drop))))
    }
}

/// At the top, between the way back and the gear.
fn film_line(seen: f32) -> Option<Div> {
    let words = "Kept as it is, your video keeps moving. The other finishes are drawn from its first frame.";
    let (top, height) = PageFrame::BAR;
    let row = div().absolute().left_0().right_0().top(px(top)).h(px(height)).flex().items_center().justify_center();
    let words = sans(13.0).font_weight(FontWeight::MEDIUM).text_color(fg().opacity(0.92)).whitespace_nowrap().child(words);
    let pill = panel().radius(17.0).h(px(34.0)).px(px(16.0)).flex().items_center().child(words);
    (seen > 0.0).then(|| row.opacity(seen.min(1.0)).child(pill))
}

impl PhotoPage {
    fn wall(
        &mut self,
        grid: WallGrid,
        tiles: Vec<WallTile>,
        selected: Option<usize>,
        is_open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let jumps = self.grid.replace(grid) != Some(grid);
        let is_covered = self.big.covers(is_open, window);
        let around = self.around.clone();
        let open = selected.and_then(|index| tiles.get(index)).filter(|_| is_open);
        let mut places: Vec<_> = self
            .cells
            .iter_mut()
            .enumerate()
            .map(|(index, cell)| {
                let is_pointed = selected == Some(index);
                let wants = Wants { tile: tiles.get(index).cloned(), is_pointed, is_open, jumps: jumps || is_covered };
                let drawn = cell.render(&grid, wants.clone(), &around, window, cx);
                // Asked after drawing, which is what starts its way back.
                (cell.level(&wants), drawn)
            })
            .collect();
        places.sort_by_key(|(level, _)| *level);
        let height = pixels(grid.window(), grid.aspect, window.scale_factor()).round().min(5120.0) as u32;
        // One in the middle, with room for a word beside it.
        let (tile, page) = (WallGrid::COLUMNS + 1, (&around.model, &around.navigator));
        let place = if selected == Some(tile) { grid.grown(tile) } else { grid.cell(tile) };
        let place = div().absolute().left(place.left()).top(place.top()).w(place.size.width).h(place.size.height);
        let like = tip_on("shuffle/like", page, place).shown(around.wall.read(cx).is_calm());
        let picture = open.filter(|_| is_covered).map(|tile| self.big.picture(&around, tile, height, window, cx));
        div()
            .id("wall")
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(ground())
            .on_mouse_move(cx.listener(Self::on_move))
            // Otherwise any key takes the pointer off its tile.
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|own, is_over: &bool, _, cx| {
                if !is_over {
                    own.leave(cx);
                }
            }))
            .on_click(cx.listener(|own, event: &gpui::ClickEvent, _, cx| own.on_click(event.position(), cx)))
            .children(places.into_iter().map(|(_, cell)| cell))
            .child(like)
            .children(picture.map(|picture| div().absolute().inset_0().children(picture)))
            .child(div().absolute().top_0().left_0().right_0().h(px(150.0)).child(shade(true, 0.6, 0.0)))
            .children(self.big.render(open, &grid, &around, window, cx))
    }
}

#[cfg(test)]
#[path = "tests/drop.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/pointing.rs"]
mod pointing;

#[cfg(test)]
#[path = "tests/photos.rs"]
mod photos;
