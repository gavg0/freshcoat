//! A picture on a wall. A click picks it, or adds it to the chosen ones once there are any; dragging takes it along.

use std::rc::Rc;

use freshcoat_kit::Showing;
use freshcoat_model::{WallpaperDrag, picture};
use freshcoat_ui::{
    FADE, Follow, HOVER, Icon, PLAY_SIGN_INSET, SNAPPY, button, clip, context_menu, fg, ground, icon, look, menu, mix, picture_edge,
    play_sign, sans, shadow, tipped,
};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    hand::Lifts,
    menus::PUT_ON,
    missing::{last_seen, sign},
    moving::Seen,
    parts::{dot, pt, shade, sharp},
    shelf::{Item, Piece},
    text::Words,
    wall::{Did, Wall},
};

/// What a tile remembers between frames.
pub struct TileState {
    is_hovered: bool,
    /// Its menu is open: it stays as if you still pointed at it.
    has_menu: bool,
    is_over_check: bool,
    hover: Follow,
    over_check: Follow,
    chosen: Follow,
    /// The page shows it on top.
    picked: Follow,
    on: Follow,
    /// The button that puts it on.
    can_put_on: Follow,
    /// It is in the hand.
    held: Follow,
    /// Its photo isn't on this Mac.
    missing: Follow,
    /// Its shape isn't here, and what was said about that.
    lacks: Follow,
    lack: Option<String>,
}

impl TileState {
    pub fn is_resting(&self) -> bool {
        !self.is_hovered
            && !self.has_menu
            && self.hover.at() == 0.0
            && ![&self.chosen, &self.picked, &self.on, &self.held].iter().any(|one| one.is_moving())
    }
}

impl Wall {
    fn with_tile(&mut self, id: &str, cx: &mut Context<Self>, change: impl FnOnce(&mut TileState)) {
        if let Some(tile) = self.tiles.get_mut(id) {
            change(tile);
            cx.notify();
        }
    }

    pub(crate) fn render_tile(
        &mut self,
        seen: Seen<Showing, Piece>,
        item: Rc<Item>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Seen { key: showing, at, shown, index, .. } = seen;
        let id = item.id().clone();
        let is_live = index.is_some();
        let is_chosen = self.memory.selection.has(&id);
        let is_choosing = !self.memory.selection.is_empty();
        let is_drawing = self.is_drawing();
        let is_picked = self.picked.as_ref() == Some(&showing);
        let is_separate = self.desk(cx).is_separate(cx);
        let can_put_on = (is_separate || item.on.is_none()) && !is_choosing && !item.is_missing;
        let is_held = self.is_in_hand(&id, cx);
        let tile = self.tiles.entry(id.clone()).or_insert_with(|| TileState {
            is_hovered: false,
            has_menu: false,
            is_over_check: false,
            hover: Follow::new(0.0, HOVER),
            over_check: Follow::new(0.0, HOVER),
            chosen: Follow::new(f32::from(is_chosen), FADE),
            picked: Follow::new(f32::from(is_picked), SNAPPY),
            on: Follow::new(f32::from(item.on.is_some()), FADE),
            can_put_on: Follow::new(f32::from(can_put_on), FADE),
            held: Follow::new(0.0, FADE),
            missing: Follow::new(f32::from(item.is_missing), FADE),
            lacks: Follow::new(f32::from(item.lack.is_some()), FADE),
            lack: None,
        });
        tile.hover.to(f32::from((tile.is_hovered || tile.has_menu) && is_live && !is_drawing));
        tile.over_check.to(f32::from(tile.is_over_check));
        for (follow, to) in [
            (&mut tile.chosen, is_chosen),
            (&mut tile.picked, is_picked),
            (&mut tile.on, item.on.is_some()),
            (&mut tile.can_put_on, can_put_on),
            (&mut tile.held, is_held),
            (&mut tile.missing, item.is_missing),
            (&mut tile.lacks, item.lack.is_some()),
        ] {
            follow.to(f32::from(to));
        }
        let (hover, over, chosen) = (tile.hover.now(window), tile.over_check.now(window), tile.chosen.now(window));
        let (picked, on, put) = (tile.picked.now(window), tile.on.now(window), tile.can_put_on.now(window));
        let (held, missing, lacks) = (tile.held.now(window), tile.missing.now(window), tile.lacks.now(window));
        tile.lack = item.lack.clone().or(tile.lack.take()).filter(|_| lacks > 0.0 || item.lack.is_some());
        let lack = tile.lack.clone().map(|words| div().absolute().inset_0().opacity(lacks).child(sign(Icon::Info, words)));

        let radius = px(look::TILE_RADIUS);
        let words = (hover > 0.0).then(|| {
            let name = sans(14.0).font_weight(FontWeight::SEMIBOLD).pl(px(18.0 * on)).truncate().child(item.picture.name.clone());
            let second = match &item.on {
                _ if item.is_missing => "Its photo is gone".to_owned(),
                on => on.clone().unwrap_or_else(|| Words::homes(&item.homes)),
            };
            let homes = sans(12.0).font_weight(FontWeight::MEDIUM).text_color(fg().opacity(0.82)).truncate().child(second);
            let lines = div().flex_1().min_w_0().flex().flex_col().gap(px(1.0)).child(name).child(homes);
            let moon = (item.is_dark == Some(true) && put == 0.0)
                .then(|| div().flex_none().pb(px(2.0)).child(icon(Icon::Moon, 15.0).text_color(fg())));
            let row = div().absolute().left(px(12.0)).right(px(12.0 + 94.0 * put)).bottom(px(10.0)).flex().items_end().gap(px(8.0));
            let sheet = div().absolute().inset_0().opacity(hover).child(shade(96.0, 0.94, false));
            clip(look::TILE_RADIUS, sheet.child(row.child(lines).children(moon)))
        });
        let put_on = (hover > 0.0 && put > 0.0 && is_live).then(|| {
            let button = self.put_on_button(&showing, is_separate, cx);
            div().absolute().right(px(10.0)).bottom(px(10.0)).opacity(hover * put).child(button)
        });
        // Its name comes in above where the dot was.
        let dot = (on > 0.0).then(|| div().absolute().left(px(12.0)).bottom(px(12.0 + 20.0 * hover)).opacity(on).child(dot(9.0)));
        let recipe = &item.picture.recipe;
        // With something on top it is a drawing of the video's first frame.
        let seconds = self.model.read(cx).video_seconds(recipe).filter(|_| recipe.is_plain_photo() && !item.is_missing);
        let seconds = seconds.map(|seconds| div().absolute().top(px(PLAY_SIGN_INSET)).left(px(PLAY_SIGN_INSET)).child(play_sign(seconds)));
        let detail = sharp(at.size(), &self.model, window, cx);
        let body = div()
            .relative()
            .w(pt(at.width))
            .h(pt(at.height))
            .when(missing < 1.0, |el| el.child(picture("picture", &self.model, recipe.clone(), detail).radius(look::TILE_RADIUS)))
            .when(missing > 0.0, |el| {
                let last = last_seen("last", &self.model, recipe.clone()).radius(look::TILE_RADIUS).mark(true);
                el.child(div().absolute().inset_0().opacity(missing).child(last))
            })
            .children(words)
            .children(dot)
            .children(seconds)
            .children(lack)
            .when(chosen > 0.0, |el| el.child(div().absolute().inset_0().rounded(radius).bg(fg().opacity(0.1 * chosen))))
            .child(picture_edge(look::TILE_RADIUS, chosen))
            .children(ring(look::TILE_RADIUS, picked * (1.0 - chosen)))
            .children(put_on);

        let much = hover.max(chosen);
        let check = (much > 0.0 && is_live).then(|| {
            let (own, over_id) = (id.clone(), id.clone());
            let edge = fg().opacity((0.7 + 0.3 * over) * (1.0 - chosen));
            let mark = div()
                .size(px(26.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(mix(ground().opacity(0.5 + 0.3 * over), fg(), chosen))
                .border(px(1.5))
                .border_color(edge)
                // Off-white on a white picture needs its own edge.
                .when(chosen > 0.0, |el| el.shadow(shadow(3.0, 1.0, 0.45 * chosen)))
                .child(icon(Icon::Checkmark, 14.0).text_color(mix(fg(), ground(), chosen)));
            let check = div()
                .id("check")
                .absolute()
                .top_0()
                .right_0()
                .p(px(8.0))
                .opacity(much)
                .child(mark)
                .on_hover(cx.listener(move |own, on: &bool, _, cx| own.with_tile(&over_id, cx, |tile| tile.is_over_check = *on)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |wall, _, _, cx| {
                    cx.stop_propagation();
                    wall.choose(|selection| selection.toggle(&own), cx);
                }));
            tipped(check, if is_chosen { "Leave out" } else { "Choose (⌘-click)" })
        });

        let desk = self.desk(cx);
        let (menu_id, lit, hovered, clicked, face) = (id.clone(), id.clone(), id.clone(), id.clone(), self.face);
        let lifts = Lifts::new(&id, recipe, cx.weak_entity());
        let leaves = lifts.clone();
        let (page, own) = (cx.weak_entity(), cx.weak_entity());
        let menu = context_menu("menu", body).items(move |_, cx| {
            let chosen = page.upgrade().map(|page| page.read(cx).memory.chosen()).unwrap_or_default();
            if is_live { desk.picture(&menu_id, &chosen, face, cx) } else { Vec::new() }
        });
        let menu = menu.on_open(move |is_open, _, cx| {
            own.update(cx, |own, cx| own.with_tile(&lit, cx, |tile| tile.has_menu = is_open)).ok();
        });
        div()
            .id(ElementId::from(id.clone()))
            .absolute()
            .left(pt(at.x))
            .top(pt(at.y))
            .w(pt(at.width))
            .h(pt(at.height))
            .opacity(shown * (1.0 - 0.6 * held))
            .when(is_live, |el| {
                el.on_hover(cx.listener(move |own, on: &bool, _, cx| own.with_tile(&hovered, cx, |tile| tile.is_hovered = *on)))
                    .on_click(cx.listener(move |own, event: &ClickEvent, _, cx| {
                        let keys = event.modifiers();
                        let order = own.memory.order().to_vec();
                        if own.memory.selection.click(&clicked, keys.platform, keys.shift, &order) {
                            cx.emit(Did::Pick(Showing::Picture(clicked.clone())));
                        }
                        cx.notify();
                    }))
                    .on_drag(lifts.drag(), move |_, grip, _, cx| lifts.begin(grip, cx))
                    .external_drag_payload(move |_: &WallpaperDrag, _, _| leaves.payload())
            })
            .child(menu)
            .children(check)
            .into_any_element()
    }

    /// Puts it on, or asks for the display while each has its own.
    pub(crate) fn put_on_button(&self, showing: &Showing, is_separate: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let desk = self.desk(cx);
        let button = button("put on", PUT_ON).main().small();
        let own = div().id("put on place").on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let (lit, wall) = (showing.clone(), cx.weak_entity());
        if is_separate {
            let showing = showing.clone();
            let menu = menu("put on menu", move |_| button).items(move |_, cx| desk.displays(&showing, cx));
            return own.child(menu.on_open(move |is_open, _, cx| _ = wall.update(cx, |wall, cx| wall.keep_lit(&lit, is_open, cx))));
        }
        let set = desk.go(move |wall, _, cx| wall.put_on(&lit, None, cx));
        own.child(button.on_click(move |_, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            set(window, cx)
        }))
    }

    /// While one of its menus is open.
    pub(crate) fn keep_lit(&mut self, of: &Showing, is_open: bool, cx: &mut Context<Self>) {
        match of {
            Showing::Picture(id) => self.with_tile(id, cx, |tile| tile.has_menu = is_open),
            Showing::Collection(id) => self.with_cover(id, cx, |cover| cover.has_menu = is_open),
        }
    }
}

/// Around what the page shows on top.
pub(crate) fn ring(radius: f32, much: f32) -> Option<Div> {
    let away = 5.0 + 5.0 * (1.0 - much);
    (much > 0.0).then(|| {
        div().absolute().inset(px(-away)).rounded(px(radius + away)).border(px(2.5)).border_color(fg()).opacity(much.clamp(0.0, 1.0))
    })
}
