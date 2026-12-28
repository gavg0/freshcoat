//! What is dragged: one picture, or several as a pile with their number. Out of the window they go as images.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use freshcoat_kit::{PictureID, PictureSlot, PixelSize, Recipe, Rect};
use freshcoat_model::{Detail, DraggedOut, WallpaperDrag, WallpaperModel, picture};
use freshcoat_render::{Drawn, Priority};
use freshcoat_ui::{FADE, Follow, SNAPPY, fg, ground, look, picture_edge, sans, shadow, text};
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, ExternalDragPayload, FontWeight, IntoElement, ParentElement, Pixels, Point, Render,
    RenderImage, Styled, Task, WeakEntity, Window, canvas, div, px, size,
};
use image::{Frame, RgbaImage};

use crate::{missing::last_seen, moving::Moving, parts::pt, wall::Wall};

pub(crate) const WIDE: f32 = 192.0;
pub(crate) const HIGH: f32 = 120.0;

/// How far the ones below are turned, the upper one first.
const TURNS: [f32; 2] = [8.0, -10.0];
/// And moved out from under the first, by its height.
const ASIDE: [[f32; 2]; 2] = [[0.05, 0.06], [-0.05, -0.05]];
/// Room around a card for its turned corners, by its height.
const AROUND: f32 = 0.24;
const BADGE: f32 = 26.0;

struct Card {
    image: Option<Arc<RenderImage>>,
    shown: Follow,
    _drawing: Task<()>,
}

/// The view under the mouse.
pub(crate) struct Held {
    model: Entity<WallpaperModel>,
    first: Recipe,
    count: usize,
    under: Vec<Card>,
    /// Where it was taken hold of, from the corner of what was dragged.
    grip: Point<Pixels>,
    up: Follow,
}

impl Held {
    /// `under` are the ones below the first.
    pub fn new(
        first: Recipe,
        under: Vec<Recipe>,
        count: usize,
        grip: Point<Pixels>,
        model: &Entity<WallpaperModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut up = Follow::new(0.0, SNAPPY);
        up.to(1.0);
        cx.on_release(|own, cx| own.under.drain(..).filter_map(|card| card.image).for_each(|image| cx.drop_image(image, None))).detach();
        let under = {
            let known = model.read(cx);
            let high = 2 * HIGH as u32;
            let size = PixelSize::new((known.main_display().size.aspect() * f64::from(high)) as u32, high);
            let cards = under.into_iter().zip(TURNS).enumerate().map(|(index, (recipe, turn))| {
                let pending = known.pool.thumbnail(&recipe, size, true, Priority::default());
                let drawing = cx.spawn(async move |this, cx| {
                    let Ok(drawn) = pending.get().await else { return };
                    let made = cx.background_executor().spawn(async move { turned(&drawn, turn) }).await;
                    this.update(cx, |own: &mut Self, cx| {
                        own.under[index].image = Some(made);
                        own.under[index].shown.to(1.0);
                        cx.notify();
                    })
                    .ok();
                });
                Card { image: None, shown: Follow::new(0.0, FADE), _drawing: drawing }
            });
            cards.collect()
        };
        Self { model: model.clone(), first, count, under, grip, up }
    }
}

impl Render for Held {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let up = self.up.now(window);
        let much = up.clamp(0.0, 1.0);
        let around = HIGH * AROUND;
        let cards = self.under.iter_mut().zip(ASIDE).rev().filter_map(|(card, aside)| {
            let (image, shown) = (card.image.clone()?, card.shown.now(window));
            let paints = move |room, (), window: &mut Window, _: &mut App| {
                window.paint_image(room, room, px(0.0).into(), image.clone(), 0, false).ok();
            };
            let [x, y] = aside.map(|by| by * HIGH * up - around);
            let el = div().absolute().left(px(x)).top(px(y)).w(px(WIDE + 2.0 * around)).h(px(HIGH + 2.0 * around));
            Some(el.opacity(shown * much).child(canvas(|_, _, _| (), paints).size_full()))
        });
        let cards: Vec<_> = cards.collect();
        let is_missing = self.model.read(cx).is_missing(&self.first);
        div().child(
            div()
                .absolute()
                .left(self.grip.x - px(WIDE / 2.0))
                .top(self.grip.y - px(HIGH / 2.0) - px(4.0 * (up - 1.0)))
                .w(px(WIDE))
                .h(px(HIGH))
                .children(cards)
                .child(div().absolute().inset_0().rounded(px(look::TILE_RADIUS)).shadow(shadow(26.0, 12.0, 0.7 * much)))
                .child(face(&self.first, is_missing, &self.model).opacity(0.5 + 0.5 * much))
                .child(picture_edge(look::TILE_RADIUS, 0.0))
                .children((self.count > 1).then(|| badge(self.count).opacity(much))),
        )
    }
}

fn face(recipe: &Recipe, is_missing: bool, model: &Entity<WallpaperModel>) -> Div {
    let place = div().absolute().inset_0();
    if is_missing {
        return place.child(last_seen("held", model, recipe.clone()).radius(look::TILE_RADIUS));
    }
    place.child(picture("held", model, recipe.clone(), Detail::Small).radius(look::TILE_RADIUS))
}

fn badge(count: usize) -> Div {
    let words = sans(text::LABEL).font_weight(FontWeight::SEMIBOLD).text_color(ground()).child(count.to_string());
    div()
        .absolute()
        .top(px(-BADGE * 0.4))
        .right(px(-BADGE * 0.4))
        .h(px(BADGE))
        .min_w(px(BADGE))
        .px(px(7.0))
        .rounded(px(BADGE / 2.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(fg())
        .shadow(shadow(6.0, 2.0, 0.5))
        .child(words)
}

/// The picture as a card with round corners, turned by some degrees, with nothing around it. gpui can't turn one.
fn turned(drawn: &Drawn, degrees: f32) -> Arc<RenderImage> {
    let (half_wide, half_high, round) = (WIDE, HIGH, 2.0 * look::TILE_RADIUS);
    let around = 2.0 * HIGH * AROUND;
    let whole = size((2.0 * (half_wide + around)) as u32, (2.0 * (half_high + around)) as u32);
    let (sin, cos) = degrees.to_radians().sin_cos();
    // The picture covers the card.
    let scale = (drawn.width as f32 / (2.0 * half_wide)).min(drawn.height as f32 / (2.0 * half_high));
    let pixels = RgbaImage::from_fn(whole.width, whole.height, |x, y| {
        let (x, y) = (x as f32 + 0.5 - whole.width as f32 / 2.0, y as f32 + 0.5 - whole.height as f32 / 2.0);
        let (x, y) = (x * cos + y * sin, y * cos - x * sin);
        let (dx, dy) = ((x.abs() - half_wide + round).max(0.0), (y.abs() - half_high + round).max(0.0));
        let much = (0.5 - (dx.hypot(dy) - round)).clamp(0.0, 1.0);
        if much <= 0.0 {
            return image::Rgba([0; 4]);
        }
        let [b, g, r] = mixed(drawn, x * scale + drawn.width as f32 / 2.0, y * scale + drawn.height as f32 / 2.0);
        image::Rgba([b, g, r, (much * 255.0) as u8])
    });
    Arc::new(RenderImage::new([Frame::new(pixels)]))
}

/// The colour between four pixels.
fn mixed(drawn: &Drawn, x: f32, y: f32) -> [u8; 3] {
    let (x, y) = ((x - 0.5).clamp(0.0, drawn.width as f32 - 1.0), (y - 0.5).clamp(0.0, drawn.height as f32 - 1.0));
    let (left, top) = (x as usize, y as usize);
    let (right, bottom) = ((left + 1).min(drawn.width - 1), (top + 1).min(drawn.height - 1));
    let [a, b, c, d] = [(left, top), (right, top), (left, bottom), (right, bottom)].map(|(x, y)| drawn.pixel(x, y));
    std::array::from_fn(|at| {
        let [a, b, c, d] = [a, b, c, d].map(|pixel| f32::from(pixel[at]));
        let (upper, lower) = (a + (b - a) * x.fract(), c + (d - c) * x.fract());
        (upper + (lower - upper) * y.fract()) as u8
    })
}

/// A drag of a picture. gpui asks for its view when it begins and for its files when it leaves the window; the images are drawn
/// from the first on, so they are there for the second.
#[derive(Clone)]
pub(crate) struct Lifts {
    wall: WeakEntity<Wall>,
    id: PictureID,
    recipe: Recipe,
    /// Also when it is one of the chosen ones.
    is_alone: bool,
    out: Rc<RefCell<DraggedOut>>,
}

impl Lifts {
    pub fn new(id: &str, recipe: &Recipe, wall: WeakEntity<Wall>) -> Self {
        Self { wall, id: id.to_owned(), recipe: recipe.clone(), is_alone: false, out: Rc::default() }
    }

    pub fn alone(self) -> Self {
        Self { is_alone: true, ..self }
    }

    pub fn drag(&self) -> WallpaperDrag {
        WallpaperDrag::Picture(self.id.clone())
    }

    /// For `on_drag`.
    pub fn begin(&self, grip: Point<Pixels>, cx: &mut App) -> Entity<Held> {
        let wall = self.wall.upgrade().expect("it is on screen");
        let ids = wall.update(cx, |wall, cx| wall.lift(&self.id, self.is_alone, cx));
        let model = wall.read(cx).model.clone();
        let slots: Vec<PictureSlot> = ids.iter().cloned().map(PictureSlot::new).collect();
        *self.out.borrow_mut() = DraggedOut::new(&slots, &model, cx);
        let known = model.read(cx);
        let under = ids.iter().skip(1).filter_map(|id| Some(known.picture(id)?.recipe.clone())).take(TURNS.len()).collect();
        cx.new(|cx| Held::new(self.recipe.clone(), under, ids.len(), grip, &model, cx))
    }

    /// For `external_drag_payload`.
    pub fn payload(&self) -> Option<ExternalDragPayload> {
        self.out.borrow().payload()
    }
}

/// On its way from the hand back to where it was.
pub(crate) struct Flight {
    recipe: Recipe,
    at: Moving,
    shown: Follow,
}

/// What is in the hand, for as long as it is.
#[derive(Default)]
pub(crate) struct Hand {
    /// The pictures a collection would get.
    pub ids: Vec<PictureID>,
    /// A picture is, not a collection.
    pub is_picture: bool,
    /// Escape was pressed.
    pub lets_go: bool,
    pub flight: Option<Flight>,
}

impl Wall {
    /// The picture that is dragged first, and with it all the chosen ones when it is one of them.
    pub(crate) fn lift(&mut self, id: &str, is_alone: bool, cx: &mut Context<Self>) -> Vec<PictureID> {
        let mut ids = if !is_alone && self.memory.selection.has(id) { self.memory.chosen() } else { vec![id.to_owned()] };
        if let Some(at) = ids.iter().position(|other| other == id) {
            ids[..=at].rotate_right(1);
        }
        self.hand = Hand { ids: ids.clone(), is_picture: true, ..Hand::default() };
        cx.notify();
        ids
    }

    pub(crate) fn is_in_hand(&self, id: &str, cx: &App) -> bool {
        let flies = self.hand.flight.is_some() && self.hand.ids.first().is_some_and(|first| first == id);
        flies || self.hand.is_picture && cx.has_active_drag() && self.hand.ids.iter().any(|other| other == id)
    }

    /// What is held under the mouse, from the wall's corner.
    pub(crate) fn under_mouse(&self, window: &Window) -> Rect {
        let at = window.mouse_position();
        let (x, y) = (f64::from(f32::from(at.x)) - self.sight.at.0, f64::from(f32::from(at.y)) - self.sight.at.1);
        Rect::new(x - f64::from(WIDE) / 2.0, y - f64::from(HIGH) / 2.0, WIDE.into(), HIGH.into())
    }

    /// Escape during a drag: whatever is held goes back. True when there was something.
    pub(crate) fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !std::mem::take(&mut self.hand.lets_go) || !cx.stop_active_drag(window) {
            return false;
        }
        if self.hand.is_picture
            && let Some(id) = self.hand.ids.first()
            && let Some(recipe) = self.model.read(cx).picture(id).map(|picture| picture.recipe.clone())
        {
            let from = self.under_mouse(window);
            let home = self.hung.place(&freshcoat_kit::Showing::Picture(id.clone())).filter(|_| !self.is_covered());
            let mut at = Moving::new(from);
            at.to(home.unwrap_or(Rect::new(from.x + 20.0, from.y + 12.0, from.width - 40.0, from.height - 24.0)));
            let mut shown = Follow::new(1.0, FADE);
            shown.to(if home.is_some() { 1.0 } else { 0.0 });
            self.hand.flight = Some(Flight { recipe, at, shown });
        }
        true
    }

    pub(crate) fn flight(&mut self, window: &Window, cx: &App) -> Option<AnyElement> {
        let flight = self.hand.flight.as_mut()?;
        let (at, shown) = (flight.at.now(window), flight.shown.now(window));
        if !flight.at.is_moving() && !flight.shown.is_moving() {
            self.hand.flight = None;
            return None;
        }
        let is_missing = self.model.read(cx).is_missing(&flight.recipe);
        let place = div().absolute().left(pt(at.x)).top(pt(at.y)).w(pt(at.width)).h(pt(at.height)).opacity(shown);
        Some(place.child(face(&flight.recipe, is_missing, &self.model)).child(picture_edge(look::TILE_RADIUS, 0.0)).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_card_has_its_colours_in_the_middle_and_nothing_at_its_corners() {
        let pixels: Vec<u8> = [10, 20, 30, 255].repeat(384 * 240);
        let card = turned(&Drawn::new(384, 240, pixels.into()), 8.0);
        let (bytes, size) = (card.as_bytes(0).unwrap(), card.size(0));
        let (wide, high) = (size.width.0 as usize, size.height.0 as usize);
        let at = |x: usize, y: usize| &bytes[(y * wide + x) * 4..][..4];
        assert_eq!(at(wide / 2, high / 2), [10, 20, 30, 255]);
        assert_eq!((at(0, 0)[3], at(wide - 1, high - 1)[3]), (0, 0));
    }
}
