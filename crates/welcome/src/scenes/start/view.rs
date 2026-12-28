//! What of it lies in the window besides the film: the wall, the name of what is pointed at, and the two switches.

use std::sync::Arc;

use freshcoat_kit::{PictureSlot, RGB};
use freshcoat_ui::{fg, ground, leading, look, motion::lerp};
use gpui::{
    App, Bounds, BoxShadow, Context, Corners, Div, Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    Pixels, Render, RenderImage, Rgba, StatefulInteractiveElement, Styled, Window, black, canvas, div, fill, linear_color_stop,
    linear_gradient, point, prelude::FluentBuilder, px, quad, size,
};

use super::{
    Start,
    cells::Print,
    offers::Offer,
    wall::{self, Place},
};

/// Of the corners, at 1440 points, and of the rim around the cell the pointer is on.
const ROUND: f32 = 5.0;
const RIM: f32 = 3.0;
/// How much of the light goes from the columns beside the one that is pointed at.
const DIM: f32 = 0.34;

/// The pictures of a collection the wall has room for, from the floor up.
pub fn shown(offer: &Offer) -> impl Iterator<Item = &PictureSlot> {
    wall::some(offer.slots.len(), wall::MOST).into_iter().map(|index| &offer.slots[index])
}

struct Tile {
    room: Bounds<Pixels>,
    print: Print,
    dim: f32,
}

impl Render for Start {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let told = self.told.at();
        let (tiles, over) = self.tiles(window.scale_factor());
        let (open, gone) = (self.dry(), self.cells.gone());
        let (round, rim, much) = ((ROUND * self.scale().unit).max(3.0), RIM * self.scale().unit.max(0.8), self.swell().much);
        let wall = canvas(
            |_, _, _| (),
            move |_, (), window, cx| {
                gone.borrow_mut().drain(..).for_each(|image| cx.drop_image(image, Some(window)));
                for part in open {
                    window.with_content_mask(Some(gpui::ContentMask { bounds: part, corner_radii: Corners::default() }), |window| {
                        tiles.iter().filter(|tile| tile.room.intersects(&part)).for_each(|tile| tile.paint(round, window));
                        if let Some(tile) = &over {
                            tile.paint_over(round, rim, much, window, cx);
                        }
                    });
                }
            },
        );
        // Heard also while nothing can be picked: the button that comes next lies where the hand is.
        let press = cx.listener(|own, press: &MouseDownEvent, _, cx| {
            // Not the click that brings Freshcoat to the front.
            let is_meant = own.hand.press(press.position) && own.is_open() && !press.first_mouse;
            own.pressed = own.place(press.position).filter(|_| is_meant).map(|(_, at)| at.column);
            own.down.to(f32::from(own.pressed.is_some()));
            cx.notify();
        });
        let root = div().id("wall").absolute().inset_0().overflow_hidden().on_mouse_down(MouseButton::Left, press);
        // Up there the window is held and moved, not a picture.
        let bar =
            (!window.is_fullscreen()).then(|| div().absolute().top_0().left_0().w_full().h(px(look::BAR)).block_mouse_except_scroll());
        let names = self.pointed.is_there().then(|| div().absolute().inset_0().opacity(told).children(self.pointed.elements(self.scale())));
        let panel = told * self.panel.at();
        let root = root.child(wall.absolute().inset_0()).children(names).children(bar);
        let root = root.children((panel > 0.0).then(|| self.panel(told, self.panel.at())));
        root.when(self.over.is_some(), |el| el.cursor_pointer()).when(self.is_open(), |el| {
            el.on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|own, _, _, cx| {
                    own.down.to(0.0);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(|own, click: &gpui::ClickEvent, _, cx| {
                own.down.to(0.0);
                // Let go over another one, it was no click on either.
                let pressed = own.pressed.take();
                let column = own.place(click.position()).map(|(_, at)| at.column).filter(|column| pressed == Some(*column));
                if let Some(id) = column.and_then(|column| Some(own.offers.get(column)?.id.clone())) {
                    own.choose(&id, cx);
                }
                cx.notify();
            }))
        })
    }
}

impl Start {
    /// The parts of the window that nothing has flooded.
    fn dry(&self) -> Vec<Bounds<Pixels>> {
        let whole = Bounds::new(point(px(0.0), px(0.0)), self.view);
        let Some(flood) = self.falls.iter().chain(&self.picked).max_by(|a, b| a.much().total_cmp(&b.much())) else { return vec![whole] };
        if flood.is_whole() {
            return Vec::new();
        }
        let [left, right, top] = flood.room();
        let (left, right, top) = (self.view.width * left, self.view.width * right, self.view.height * top);
        let part = |from: Pixels, to: Pixels, down: Pixels| Bounds::from_corners(point(from, px(0.0)), point(to, down));
        let parts = [part(px(0.0), left, self.view.height), part(left, right, top), part(right, self.view.width, self.view.height)];
        parts.into_iter().filter(|part| part.size.width > px(0.0) && part.size.height > px(0.0)).collect()
    }

    /// Everything on the wall, and apart from it the cell the pointer is on, which lies over the others.
    fn tiles(&self, pixels: f32) -> (Vec<Tile>, Option<Tile>) {
        let (count, grown) = (self.offers.len(), self.grown.at().min(self.arrived));
        if self.flooded() >= 1.0 || count == 0 {
            return Default::default();
        }
        let mut slots =
            self.offers.iter().enumerate().flat_map(|(column, offer)| {
                shown(offer).enumerate().map(move |(row, slot)| (Place { column, row }, slot)).collect::<Vec<_>>()
            });
        let (swell, high) = (self.swell(), f32::from(self.view.height));
        let (mut tiles, mut over) = (Vec::new(), None);
        for (place, room) in self.wall.cells(swell) {
            let Some((_, slot)) = slots.by_ref().find(|(own, _)| *own == place) else { continue };
            let up = wall::is_up(place, self.wall.rows(place.column), count, grown);
            let Some(print) = self.cells.print(slot, f32::from(room.size.height) * pixels).filter(|_| up > 0.0) else { continue };
            // Out of the floor.
            let below = (high - f32::from(room.top())) * (1.0 - up);
            let mut room = Bounds::new(room.origin + point(px(0.0), px(below)), room.size);
            let is_over = self.over == Some(place);
            let is_beside = self.over.is_some_and(|over| over.column != place.column);
            if is_over {
                room = room.dilate(px(-3.0 * self.down.at()));
            }
            let tile = Tile { room, print, dim: if is_beside { DIM * swell.much } else { 0.0 } };
            if is_over { over = Some(tile) } else { tiles.push(tile) }
        }
        (tiles, over)
    }

    pub(super) fn panel_top(&self) -> f32 {
        let scale = self.scale();
        let note = leading(scale.note()) + 22.0 * scale.unit;
        scale.below(2, 0.0) + 34.0 * scale.unit + self.lower.at() * note
    }

    pub(super) fn panel_wide(&self) -> f32 {
        (306.0 * self.scale().unit).max(280.0)
    }

    fn panel(&self, told: f32, shown: f32) -> Div {
        let (scale, high) = (self.scale(), self.panel_high.clone());
        let measure = canvas(move |room, _, _| high.set(room.size.height.into()), |_, _, _, _| ());
        div()
            .absolute()
            .left(px(scale.side()))
            .top(px(lerp(self.panel_top() + 10.0 * scale.unit, self.panel_top(), told)))
            .w(px(self.panel_wide()))
            .opacity(told * shown)
            .when(shown > 0.5, |el| el.block_mouse_except_scroll())
            .child(self.switches.clone())
            .child(measure.absolute().inset_0())
    }
}

impl Tile {
    fn paint(&self, round: f32, window: &mut Window) {
        let corners = Corners::all(px(round)).clamp_radii_for_quad_size(self.room.size);
        if let Some(image) = &self.print.image {
            window.paint_image(self.room, covering(self.room, image), corners, image.clone(), 0, false).ok();
        }
        if self.print.shown < 1.0 {
            let [dark, middle, light, ..] = self.print.recipe.lit_colors().map(color);
            let left = 1.0 - self.print.shown;
            let ground = linear_gradient(45.0, linear_color_stop(dark, 0.0), linear_color_stop(middle, 0.6));
            window.paint_quad(fill(self.room, ground.opacity(left)).corner_radii(corners));
            let shine = linear_gradient(45.0, linear_color_stop(light.opacity(0.0), 0.5), linear_color_stop(light, 1.0));
            window.paint_quad(fill(self.room, shine.opacity(left)).corner_radii(corners));
        }
        if self.dim > 0.0 {
            window.paint_quad(fill(self.room, ground().opacity(self.dim)).corner_radii(corners));
        }
    }

    fn paint_over(&self, round: f32, rim: f32, much: f32, window: &mut Window, _: &mut App) {
        let radius = px(round * (1.0 + much));
        let shadow = BoxShadow {
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(26.0),
            spread_radius: px(0.0),
            color: black().opacity(0.5 * much),
            inset: false,
        };
        window.paint_drop_shadows(self.room, Corners::all(radius), &[shadow]);
        self.paint(round * (1.0 + much), window);
        let edge = self.room.dilate(px(rim));
        let rim = quad(edge, radius + px(rim), gpui::transparent_black(), px(rim * much), fg().opacity(much), Default::default());
        window.paint_quad(rim);
    }
}

fn color(color: RGB) -> Hsla {
    Rgba { r: color.r, g: color.g, b: color.b, a: 1.0 }.into()
}

/// Where the whole picture lies so that its middle fills the room.
fn covering(room: Bounds<Pixels>, image: &Arc<RenderImage>) -> Bounds<Pixels> {
    let drawn = image.size(0);
    let aspect = drawn.width.0 as f32 / drawn.height.0.max(1) as f32;
    let high = f32::from(room.size.height).max(f32::from(room.size.width) / aspect);
    let whole = size(px(high * aspect), px(high));
    Bounds::new(room.center() - point(whole.width / 2.0, whole.height / 2.0), whole)
}
