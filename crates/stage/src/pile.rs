//! Several pictures in the hand: one or two more look out from under the first, slightly turned, and a badge counts them all.
//! gpui can't turn a picture, so the ones below are drawn turned, in the background.

use std::sync::Arc;

use freshcoat_kit::{PixelSize, Recipe};
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Drawn, Priority};
use freshcoat_ui::{FADE, Follow, fg, ground, sans, shadow, text};
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement, RenderImage, Styled, Task, Window, canvas, div, px, size,
};
use image::{Frame, RgbaImage};

use crate::page::StagePage;

/// How far the ones below are turned, the upper one first.
const TURNS: [f32; 2] = [8.0, -10.0];
/// And moved out from under the first, by its height.
const ASIDE: [[f32; 2]; 2] = [[0.05, 0.06], [-0.05, -0.05]];
const HIGH: u32 = 240;
/// A card's width by its height in the hand.
const SHAPE: f32 = 1.55;
/// Its corners by its height: 9 points of a tile that is 113 high.
const ROUND: f32 = 0.08;
/// Room around a card for its turned corners, by its height.
const AROUND: f32 = 0.24;
const BADGE: f32 = 26.0;

#[derive(Default)]
pub(crate) struct Pile {
    pub count: usize,
    under: Vec<Card>,
}

struct Card {
    image: Option<Arc<RenderImage>>,
    shown: Follow,
    _drawing: Task<()>,
}

impl Pile {
    /// `under` are the ones below the first.
    pub fn new(count: usize, under: Vec<Recipe>, model: &Entity<WallpaperModel>, cx: &mut Context<StagePage>) -> Self {
        let model = model.read(cx);
        let size = PixelSize::new((model.main_display().size.aspect() * f64::from(HIGH)) as u32, HIGH);
        let cards = under.into_iter().zip(TURNS).enumerate().map(|(index, (recipe, turn))| {
            let pending = model.pool.thumbnail(&recipe, size, true, Priority::default());
            Card {
                image: None,
                shown: Follow::new(0.0, FADE),
                _drawing: cx.spawn(async move |page, cx| {
                    let Ok(drawn) = pending.get().await else { return };
                    let made = cx.background_executor().spawn(async move { turned(&drawn, turn) }).await;
                    page.update(cx, |own, cx| {
                        let card = own.lift.as_mut().and_then(|lift| lift.pile.under.get_mut(index));
                        if let (Some(card), Some(image)) = (card, made) {
                            card.image = Some(image);
                            card.shown.to(1.0);
                            cx.notify();
                        }
                    })
                    .ok();
                }),
            }
        });
        Self { count, under: cards.collect() }
    }

    /// Under a picture that wide and high; `up` is how far it is lifted.
    pub fn under(&mut self, wide: f32, high: f32, up: f32, window: &Window) -> Vec<AnyElement> {
        let around = high * AROUND;
        let cards = self.under.iter_mut().zip(ASIDE).rev().filter_map(|(card, aside)| {
            let (image, shown) = (card.image.clone()?, card.shown.now(window));
            let paints = move |room, (), window: &mut Window, _: &mut App| {
                window.paint_image(room, room, px(0.0).into(), image.clone(), 0, false).ok();
            };
            let [x, y] = aside.map(|by| by * high * up - around);
            let el = div().absolute().left(px(x)).top(px(y)).w(px(wide + 2.0 * around)).h(px(high + 2.0 * around));
            Some(el.opacity(shown * up).child(canvas(|_, _, _| (), paints).size_full()).into_any_element())
        });
        cards.collect()
    }

    pub fn badge(&self, up: f32) -> Option<AnyElement> {
        let words = sans(text::LABEL).font_weight(FontWeight::SEMIBOLD).text_color(ground()).child(self.count.to_string());
        let el = div()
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
            .opacity(up)
            .child(words);
        (self.count > 1).then(|| el.into_any_element())
    }

    pub fn put_away(&mut self, window: &mut Window) {
        for image in self.under.drain(..).filter_map(|card| card.image) {
            window.drop_image(image).ok();
        }
    }
}

/// The picture as a card with round corners, turned by some degrees, with nothing around it.
fn turned(drawn: &Drawn, degrees: f32) -> Option<Arc<RenderImage>> {
    let high = HIGH as f32;
    let (half_wide, half_high, round) = (high * SHAPE / 2.0, high / 2.0, high * ROUND);
    let around = high * AROUND;
    let whole = size((high * SHAPE + 2.0 * around) as u32, (high + 2.0 * around) as u32);
    let (sin, cos) = degrees.to_radians().sin_cos();
    // The picture covers the card.
    let scale = (drawn.width as f32 / (2.0 * half_wide)).min(drawn.height as f32 / high);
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
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_card_has_its_colours_in_the_middle_and_nothing_at_its_corners() {
        let pixels: Vec<u8> = [10, 20, 30, 255].repeat(384 * 240);
        let card = turned(&Drawn::new(384, 240, pixels.into()), 5.0).expect("a card");
        let (bytes, size) = (card.as_bytes(0).unwrap(), card.size(0));
        let (wide, high) = (size.width.0 as usize, size.height.0 as usize);
        let at = |x: usize, y: usize| &bytes[(y * wide + x) * 4..][..4];
        assert_eq!(at(wide / 2, high / 2), [10, 20, 30, 255]);
        assert_eq!(at(0, 0)[3], 0);
        assert_eq!(at(wide - 1, high - 1)[3], 0);
    }
}
