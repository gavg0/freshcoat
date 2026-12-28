//! The pictures of a sun collection that no light uses. A quiet line under the hours counts them and opens them as small
//! tiles, to drag onto a light or to click for the chosen one.

use freshcoat_kit::{PictureID, SunLight, WallpaperCollection};
use freshcoat_model::{Detail, RingItem, picture};
use freshcoat_ui::{
    FADE, Follow, HOVER, Icon, Many, Presence, SNAPPY, context_menu, fade::fade, fg, icon, mono, motion::smoothstep, muted, picture_edge,
    text, touch, wire,
};
use gpui::{
    AnyElement, Axis, Context, ElementId, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement,
    Pixels, Point, ScrollEvent, StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px,
};

use crate::{
    frame::{INSET, LABELS, OVER_LABELS, PAD},
    hand::{Face, Held, Hold, Place},
    page::{Scene, StagePage},
    pointing::Look,
};

/// Under the hours: the line, and the tiles under it.
const OVER: f32 = 10.0;
const LINE: f32 = 18.0;
/// The line hears clicks a little over and under itself.
const REACH: f32 = 5.0;
const UNDER: f32 = 10.0;
const HIGH: f32 = 50.0;
const WIDE: f32 = 80.0;
const GAP: f32 = 6.0;
const RADIUS: f32 = 7.0;
const RING: f32 = 6.0;

pub(crate) struct Spare {
    there: Presence,
    pub open: Presence,
    slots: Many<PictureID>,
    seen: Many<PictureID>,
    over: Many<PictureID>,
    held: Many<PictureID>,
    scroll: Follow,
    pub mouse: Option<Point<Pixels>>,
    /// How many there were last, while the line goes.
    count: usize,
}

impl Default for Spare {
    fn default() -> Self {
        Self {
            there: Presence::new(false, SNAPPY),
            open: Presence::new(false, SNAPPY),
            slots: Many::new(SNAPPY),
            seen: Many::new(FADE),
            over: Many::new(HOVER),
            held: Many::new(FADE),
            scroll: Follow::new(0.0, SNAPPY),
            mouse: None,
            count: 0,
        }
    }
}

pub(crate) fn unused(all: &WallpaperCollection) -> Vec<PictureID> {
    let used: Vec<PictureID> = SunLight::ALL.into_iter().filter_map(|light| all.sun_slot(light)).map(|slot| slot.picture).collect();
    if used.is_empty() { Vec::new() } else { all.pictures.iter().filter(|id| !used.contains(id)).cloned().collect() }
}

impl Spare {
    /// The room it takes in this frame.
    pub fn under(&mut self, count: usize, is_free: bool, window: &Window) -> f32 {
        if count > 0 {
            self.count = count;
        } else {
            self.open.show(false);
        }
        self.there.show(count > 0 && is_free);
        let (there, open) = (self.there.now(window).max(0.0), self.open.now(window).max(0.0));
        there * (OVER + LINE + open * (UNDER + HIGH))
    }

    fn length(count: usize) -> f32 {
        (count as f32 * (WIDE + GAP) - GAP).max(0.0)
    }

    /// Where the first one lies: in the middle as long as all of them fit.
    fn left(&self, scene: &Scene) -> f32 {
        let free = scene.frame.room() - Self::length(scene.spares.len());
        scene.frame.left() + (free / 2.0).max(0.0) - self.scroll.at()
    }

    fn top(scene: &Scene) -> f32 {
        scene.frame.floor() + OVER_LABELS + LABELS + OVER + LINE + UNDER
    }

    fn most(scene: &Scene) -> f32 {
        (Self::length(scene.spares.len()) - scene.frame.room()).max(0.0)
    }

    fn at(&self, at: Point<Pixels>, scene: &Scene) -> Option<(PictureID, Place)> {
        let (x, y) = (f32::from(at.x) - self.left(scene), f32::from(at.y) - Self::top(scene));
        let slot = (x / (WIDE + GAP)).floor();
        let is_on = x >= 0.0 && (0.0..HIGH).contains(&y) && x - slot * (WIDE + GAP) <= WIDE && self.open.is_shown();
        let id = scene.spares.get(slot as usize).filter(|_| is_on)?;
        Some((id.clone(), [self.left(scene) + slot * (WIDE + GAP), Self::top(scene), WIDE, HIGH]))
    }
}

impl StagePage {
    /// The one under the mouse.
    pub(crate) fn spare_at(&self, scene: &Scene) -> Option<Look> {
        let at = self.spare.mouse.filter(|_| !self.is_dragging())?;
        self.spare.at(at, scene).map(|(id, _)| Look::Picture(id))
    }

    pub(crate) fn spares(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let there = self.spare.there.now(window).clamp(0.0, 1.0);
        if there <= 0.0 {
            self.spare.mouse = None;
            return None;
        }
        let frame = scene.frame;
        let line_top = frame.floor() + OVER_LABELS + LABELS + OVER;
        let line = self.spare_line(window, cx);
        let line = div()
            .absolute()
            .left(px(frame.left()))
            .w(px(frame.room()))
            .top(px(line_top - REACH))
            .h(px(LINE + 2.0 * REACH))
            .flex()
            .justify_center()
            .child(line);
        let open = smoothstep(0.25, 1.0, self.spare.open.now(window));
        let tiles = (open > 0.0).then(|| self.spare_tiles(scene, open, window, cx));
        Some(div().absolute().inset_0().opacity(there).child(line).children(tiles).into_any_element())
    }

    fn spare_line(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_open = self.spare.open.is_shown();
        let turn = self.spare.open.now(window).clamp(0.0, 1.0);
        let (own, now) = touch("spare-line", is_open, false, window, cx);
        let ink = freshcoat_ui::mix(muted(), fg(), now.hover.max(now.on)).opacity(1.0 - 0.25 * now.press);
        let sign = |name: Icon, much: f32| {
            div().absolute().inset_0().flex().items_center().justify_center().opacity(much).child(icon(name, 13.0).text_color(ink))
        };
        let el = div()
            .id("spare-line")
            .occlude()
            .cursor_pointer()
            .h_full()
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(5.0))
            .child(mono(text::META).whitespace_nowrap().text_color(ink).child(format!("{} more in here", self.spare.count)))
            .child(div().relative().size(px(13.0)).child(sign(Icon::ChevronDown, turn)).child(sign(Icon::ChevronUp, 1.0 - turn)))
            .on_click(cx.listener(|own, _, _, cx| {
                own.spare.open.toggle();
                cx.notify();
            }));
        wire(el, &own, false).into_any_element()
    }

    fn spare_tiles(&mut self, scene: &Scene, much: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let frame = scene.frame;
        let most = Spare::most(scene);
        if self.spare.scroll.target() > most {
            self.spare.scroll.to(most);
        }
        let scroll = self.spare.scroll.now(window);
        let over = self.spare_at(scene);
        for (slot, id) in scene.spares.iter().enumerate() {
            self.spare.slots.to(id.clone(), slot as f32);
            self.spare.seen.enter(id.clone(), 0.0, 1.0);
        }
        self.spare.seen.leave_others(&scene.spares, 0.0);
        let ids: Vec<PictureID> = self.spare.seen.keys().cloned().collect();
        let corner = [INSET + 1.0, Spare::top(scene) - RING];
        let (first, wide) = (self.spare.left(scene) - corner[0], frame.wide - 2.0 * corner[0]);
        let beyond = [scroll.max(0.0), (most - scroll).max(0.0)];
        let mut tiles = Vec::new();
        for id in ids {
            let is_held = self.is_held(&RingItem::Picture(id.clone()));
            let own = &mut self.spare;
            own.over.to(id.clone(), f32::from(over == Some(Look::Picture(id.clone()))));
            own.held.to(id.clone(), f32::from(is_held));
            let [over, held] = [&mut own.over, &mut own.held].map(|many| many.now(&id, window).unwrap_or(0.0));
            let (Some(slot), Some(seen)) = (own.slots.now(&id, window), own.seen.now(&id, window)) else {
                own.slots.remove(&id);
                continue;
            };
            let x = first + slot * (WIDE + GAP);
            if x + WIDE < 0.0 || x > wide {
                continue;
            }
            let (recipe, model) = (self.model.read(cx).picture(&id).map(|picture| picture.recipe.clone()), self.model.clone());
            let there = seen * (1.0 - 0.7 * held);
            let el = fade(Axis::Horizontal, beyond, move || {
                let key = ElementId::Name(format!("spare-{id}").into());
                div()
                    .relative()
                    .w(px(WIDE))
                    .h(px(HIGH))
                    .opacity(there)
                    .child(picture(key, &model, recipe.clone(), Detail::Small).radius(RADIUS))
                    .when(over > 0.0, |el| el.child(div().absolute().inset_0().rounded(px(RADIUS)).bg(fg().opacity(0.1 * over))))
                    .child(picture_edge(RADIUS, over))
            });
            tiles.push(div().absolute().left(px(x)).top(px(RING)).child(el));
        }
        let page = cx.entity();
        // It comes up with the panel's lower edge, and nothing hangs out of that.
        let high = (HIGH + 2.0 * RING).min(frame.high - INSET - 1.0 - corner[1]).max(0.0);
        let hears = div()
            .id("spares")
            .w(px(wide))
            .h(px(high))
            .overflow_hidden()
            .cursor_pointer()
            .on_hover(cx.listener(|own, on: &bool, _, cx| {
                if !*on {
                    own.spare.mouse = None;
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|own, event: &MouseMoveEvent, _, cx| {
                own.spare.mouse = Some(event.position);
                cx.notify();
            }))
            .on_scroll(cx.listener(move |own, event: &ScrollEvent, window, cx| {
                let by = event.delta.pixel_delta(window.line_height());
                let by = if by.x.abs() > by.y.abs() { by.x } else { by.y };
                own.spare.scroll.snap((own.spare.scroll.target() - f32::from(by)).clamp(0.0, most));
                own.spare.mouse = Some(event.position);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_spare))
            .children(tiles);
        let menu = context_menu("spare-menu", hears).items(move |window, cx| {
            let own = page.read(cx);
            let Some(scene) = own.scene() else { return Vec::new() };
            let Some((id, place)) = own.spare.at(window.mouse_position(), &scene) else { return Vec::new() };
            let over = point(px(place[0] + place[2] / 2.0), px(place[1]));
            Self::picture_items(&page, &id, over, cx)
        });
        div().absolute().occlude().left(px(corner[0])).top(px(corner[1])).opacity(much).child(menu).into_any_element()
    }

    fn press_spare(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(scene) = self.scene() else { return };
        let Some((id, place)) = self.spare.at(event.position, &scene) else { return };
        let Some(recipe) = self.model.read(cx).picture(&id).map(|picture| picture.recipe.clone()) else { return };
        let what = Held::Library { item: RingItem::Picture(id), face: Face::Recipe(Box::new(recipe)), is_here: true };
        self.hold(Hold::new(what, event.position, place), cx);
    }

    /// For the chosen light. Without one it says how a light gets it.
    pub(crate) fn click_spare(&mut self, item: &RingItem, cx: &mut Context<Self>) {
        match self.light {
            Some(light) => self.use_item(item, Some(light), cx),
            None => self.model.update(cx, |model, cx| model.show("Drag it onto a light, or click a light first", cx)),
        }
    }
}

const _: () = assert!(RING < PAD);

#[cfg(test)]
#[path = "tests/lights.rs"]
mod tests;
