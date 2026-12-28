//! Draws the timeline of Interval and Single and hears the mouse over it.

use freshcoat_kit::{Mode, PictureID, PictureKind};
use freshcoat_model::tip_on;
use freshcoat_ui::{Icon, button, context_menu, fade::fade, fg, motion::smoothstep, sans, text};
use gpui::{
    AnyElement, Axis, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Point,
    ScrollEvent, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    frame::{INSET, LABELS, OVER_LABELS, PAD},
    hand::{Held, Hold},
    page::{Scene, StagePage},
    parts::video_seconds,
    pointing::Look,
    tile::{RADIUS, Tile, tile_el},
    tiles::{Hands, RING},
};

/// How much lies beyond an edge before what is cut there fades all the way.
const ENOUGH: f32 = 6.0;

impl StagePage {
    pub(crate) fn row(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let frame = scene.frame;
        let shown = self.on_stage(scene, cx).map(|slot| slot.picture);
        let landing = self.lift.as_ref().and_then(|lift| lift.landing()).cloned();
        let (lifted, looked) = (self.lifted_ids(), self.looked_at().cloned());
        let hands = Hands { lifted: &lifted, gap: self.gap, shown: shown.as_ref(), looked: looked.as_ref(), picked: self.chosen.ids() };
        self.tiles.settle(scene, &hands);
        if self.tiles.is_waving() {
            window.request_animation_frame();
        }
        for follow in [&mut self.tiles.count, &mut self.tiles.scroll, &mut self.tiles.sheet_scroll] {
            follow.now(window);
        }
        let over = self.tiles.mouse.and_then(|at| self.tile_at(at, scene)).filter(|_| !self.is_dragging());
        if !scene.is_sun() {
            self.point_at(over.clone().map(Look::Picture), cx);
        }

        let labels = self.labels(scene, cx);
        let ids: Vec<PictureID> = self.tiles.there.keys().cloned().collect();
        let model = self.model.clone();
        for id in &ids {
            if let Some(picture) = model.read(cx).picture(id).filter(|picture| self.tiles.recipes.get(id) != Some(&picture.recipe)) {
                self.tiles.recipes.insert(id.clone(), picture.recipe.clone());
            }
        }
        self.tiles.recipes.retain(|id, _| ids.contains(id));
        let (axis, beyond) = self.beyond(scene);
        // From the window's corner to the one of what is drawn here.
        let corner = [INSET + 1.0, frame.ceiling() - RING];
        let (wide, high) = (frame.wide - 2.0 * corner[0], frame.floor() + OVER_LABELS + LABELS - corner[1]);
        let mut tiles = Vec::new();
        for id in ids {
            let own = &mut self.tiles;
            own.over.to(id.clone(), f32::from(over.as_ref() == Some(&id)));
            let Some(([left, top, tile_wide, tile_high], there)) = own.step(&id, scene, window) else { continue };
            let [chosen, picked, waits, over] =
                [&mut own.chosen, &mut own.picked, &mut own.waits, &mut own.over].map(|many| many.now(&id, window).unwrap_or(0.0));
            let (x, y) = (left - corner[0], top - corner[1]);
            let is_outside = x + tile_wide < -RING || x > wide + RING || y > high || y + tile_high + OVER_LABELS + LABELS < 0.0;
            if there <= 0.0 || landing.as_ref() == Some(&id) || is_outside {
                continue;
            }
            let (label, is_bright) = labels.get(&id).cloned().unwrap_or_default();
            let tile = Tile {
                key: format!("tile-{id}").into(),
                recipe: own.recipes.get(&id).cloned(),
                seconds: own.recipes.get(&id).and_then(|recipe| video_seconds(model.read(cx), recipe)),
                label,
                is_bright,
                words: 1.0 - smoothstep(0.0, 0.2, scene.unfolded) + smoothstep(0.75, 1.0, scene.unfolded),
                size: [tile_wide, tile_high],
                there,
                chosen,
                picked,
                waits,
                over,
            };
            let model = model.clone();
            let el = fade(axis, beyond, move || tile_el(&tile, &model));
            tiles.push(div().absolute().left(px(x)).top(px(y)).w(px(tile_wide)).child(el));
        }
        let landing = self.gap.filter(|_| self.lift.is_none() && !scene.all.pictures.is_empty()).map(|gap| {
            let [left, top, wide, high] = self.tiles.gap_place(gap, scene);
            div()
                .absolute()
                .left(px(left - corner[0]))
                .top(px(top - corner[1]))
                .w(px(wide))
                .h(px(high))
                .rounded(px(RADIUS))
                .border_1()
                .border_dashed()
                .border_color(fg().opacity(0.6))
                .bg(fg().opacity(0.1))
                .flex()
                .items_center()
                .justify_center()
                .child(freshcoat_ui::icon(Icon::Plus, 18.0).text_color(fg()))
        });
        let place = self.empty_place(scene, window, cx);
        let page = cx.entity();
        let hears = div()
            .id("row")
            .w(px(wide))
            .h(px(high))
            .overflow_hidden()
            .on_hover(cx.listener(|own, on: &bool, _, cx| {
                if !*on {
                    own.tiles.mouse = None;
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|own, event: &MouseMoveEvent, _, cx| {
                own.tiles.mouse = Some(event.position);
                cx.notify();
            }))
            .on_scroll(cx.listener(|own, event: &ScrollEvent, window, cx| {
                let Some(scene) = own.scene() else { return };
                own.tiles.scroll_by(event.delta.pixel_delta(window.line_height()), &scene);
                own.tiles.mouse = Some(event.position);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_row))
            .children(place)
            .children(landing)
            .children(tiles);
        let menu = context_menu("row-menu", hears).items(move |window, cx| StagePage::tile_items(&page, window, cx));
        let on_top = div().absolute().inset_0().overflow_hidden().children(self.tile_buttons(scene, corner, window, cx));
        let edge = self.way_back(scene, shown.as_ref(), corner, window, cx);
        let seen = div().absolute().top(px(RING)).left(px(PAD - 1.0)).w(px(frame.room())).h(px(frame.tile));
        let seen = tip_on("stage/row", (&self.model, &self.navigator), seen).aim(self.free_tile(scene));
        let seen = seen.shown(!scene.is_sun() && scene.all.pictures.len() > 1 && self.is_calm(scene));
        div()
            .absolute()
            .occlude()
            .left(px(corner[0]))
            .top(px(corner[1]))
            .child(menu)
            .child(on_top)
            .children(edge)
            .child(seen)
            .into_any_element()
    }

    /// Where the tiles go on. Half way between the row and the sheet nothing fades.
    fn beyond(&self, scene: &Scene) -> (Axis, [f32; 2]) {
        let much = scene.unfolded.clamp(0.0, 1.0);
        let (axis, at, most) = if much < 0.5 {
            (Axis::Horizontal, self.tiles.scroll.at(), self.tiles.most(scene))
        } else {
            (Axis::Vertical, self.tiles.sheet_scroll.at(), scene.sheet.most())
        };
        let share = (much * 2.0 - 1.0).abs();
        (axis, [at, most - at].map(|beyond| beyond.clamp(0.0, ENOUGH) * share))
    }

    /// Left of the buttons, where the tray is empty, and over a tile rather than a gap.
    fn free_tile(&self, scene: &Scene) -> f32 {
        let (row, scroll) = (self.tiles.row(scene), self.tiles.scroll.at());
        let free = scene.frame.room() - 272.0 + scroll;
        let tile = row.left(row.gap_at(free) as f32);
        scene.frame.left() - scroll + free.clamp(tile + 16.0, tile + row.width - 16.0)
    }

    fn press_row(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(scene) = self.scene() else { return };
        let Some(id) = self.tile_at(event.position, &scene) else {
            if self.chosen.clear() {
                cx.notify();
            }
            return;
        };
        let place = self.tiles.place(&id, &scene).unwrap_or_default();
        self.hold(Hold::new(Held::Tile(id), event.position, place).clicked(event.click_count, event.modifiers), cx);
    }

    /// The picture whose tile lies there. Between two there is none.
    pub(crate) fn tile_at(&self, at: Point<Pixels>, scene: &Scene) -> Option<PictureID> {
        let slot = self.tiles.slot_at(at, scene).filter(|_| !scene.is_sun())?;
        scene.all.pictures.get(slot).cloned()
    }

    pub(crate) fn unfold(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.tiles.sheet.is_shown() == open {
            return;
        }
        let shown = self.scene().and_then(|scene| self.on_stage(&scene, cx));
        self.tiles.sheet.show(open);
        if open && self.library.open.is_shown() {
            self.open_library(false, cx);
        }
        if let Some(slot) = shown {
            self.tiles.reveal(&slot.picture);
        }
        cx.notify();
    }

    /// Whether the row has more than fits. It counts what will be there, not what is on its way.
    pub(crate) fn has_more(&self, scene: &Scene) -> bool {
        let room = crate::row::Row::new(scene.all.pictures.len(), scene.frame.room(), scene.frame.tile);
        !scene.is_sun() && room.length() > scene.frame.room() + 1.0
    }

    /// What is left of the row while there are only a few: a place that says what to do.
    fn empty_place(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (frame, count, row) = (scene.frame, scene.all.pictures.len(), self.tiles.row(scene));
        let from = if self.tiles.count.at() > 0.01 { row.pitch() * self.tiles.count.at().max(0.0) } else { 0.0 };
        let left = frame.room() - from;
        let is_held = self.is_dragging();
        self.tiles.empty.to(f32::from(left > 150.0));
        let much = self.tiles.empty.now(window);
        if much <= 0.0 || left < 60.0 {
            return None;
        }
        let words = match (is_held, left > 420.0) {
            (true, _) => "Let go to add it",
            (false, true) => "Drop pictures here or click them in the library",
            (false, false) => "Add pictures",
        };
        let offer: Vec<PictureID> = if count == 0 && !is_held {
            self.model.read(cx).pictures_of(PictureKind::Drawn).iter().take(8).map(|picture| picture.id.clone()).collect()
        } else {
            Vec::new()
        };
        let use_them = (offer.len() > 1).then(|| {
            button("use-these", format!("Use these {}", offer.len())).small().on_click(cx.listener(move |own, _, _, cx| {
                let (id, offer) = (own.id.clone(), offer.clone());
                own.model.update(cx, |model, cx| model.add(&offer, &id, None, cx));
            }))
        });
        let el = div()
            .id("empty-place")
            .absolute()
            .left(px(PAD - 1.0 + from))
            .top(px(RING + frame.rise))
            .w(px(left))
            .h(px(frame.tile))
            .rounded(px(RADIUS))
            .border_1()
            .border_dashed()
            .border_color(fg().opacity(if is_held { 0.7 } else { 0.26 }))
            .bg(fg().opacity(if is_held { 0.1 } else { 0.03 }))
            .opacity(much)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(16.0))
            .hover(|el| el.bg(fg().opacity(0.07)))
            .on_click(cx.listener(|own, _, _, cx| own.open_library(true, cx)))
            .when(use_them.is_none() && !is_held, |el| el.child(freshcoat_ui::icon(Icon::Plus, 15.0).text_color(fg().opacity(0.7))))
            .child(sans(text::BODY).whitespace_nowrap().text_color(fg().opacity(0.72)).child(words))
            .children(use_them);
        Some(el.into_any_element())
    }

    /// The tile the window shows because you walked there or clicked it, while it isn't up.
    pub(crate) fn kept_tile(&self, scene: &Scene, cx: &gpui::App) -> Option<PictureID> {
        let kept = self.pinned.clone().filter(|_| scene.all.mode != Mode::Sun && self.chosen.is_empty() && !self.is_dragging())?;
        (!self.is_up(&Look::Picture(kept.clone()), scene, cx)).then_some(kept)
    }
}

#[cfg(test)]
#[path = "tests/choosing.rs"]
mod tests;
