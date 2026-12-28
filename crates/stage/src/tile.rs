//! One picture of the timeline, with what stands under it.

use freshcoat_kit::Recipe;
use freshcoat_model::{Detail, WallpaperModel, picture};
use freshcoat_ui::{Icon, fg, ground, icon, mono, muted, picture_edge, shadow, text};
use gpui::{Div, ElementId, Entity, ParentElement, SharedString, Styled, div, prelude::FluentBuilder, px};

use crate::{
    frame::{LABELS, OVER_LABELS},
    parts::video_sign,
};

pub(crate) const RADIUS: f32 = 9.0;
const MARK: f32 = 22.0;

/// All a tile is drawn from, so it can be drawn again for every strip of a fading edge.
#[derive(Clone)]
pub(crate) struct Tile {
    pub key: SharedString,
    pub recipe: Option<Recipe>,
    pub seconds: Option<f32>,
    pub label: SharedString,
    pub is_bright: bool,
    /// How much of what stands under it is seen.
    pub words: f32,
    pub size: [f32; 2],
    pub there: f32,
    pub chosen: f32,
    /// One of several a click with a key chose.
    pub picked: f32,
    pub waits: f32,
    pub over: f32,
}

pub(crate) fn tile_el(tile: &Tile, model: &Entity<WallpaperModel>) -> Div {
    let [wide, high] = tile.size;
    // It comes and goes a little smaller.
    let less = 0.06 * (1.0 - tile.there);
    let detail = if wide > 240.0 { Detail::Medium } else { Detail::Small };
    let face = div()
        .absolute()
        .left(px(wide * less))
        .top(px(high * less))
        .w(px(wide * (1.0 - 2.0 * less)))
        .h(px(high * (1.0 - 2.0 * less)))
        .child(picture(ElementId::Name(tile.key.clone()), model, tile.recipe.clone(), detail).radius(RADIUS).waits(tile.waits))
        .children(video_sign(tile.seconds, wide).map(|sign| sign.opacity(1.0 - 0.45 * tile.waits)))
        .when(tile.over > 0.0, |el| el.child(div().absolute().inset_0().rounded(px(RADIUS)).bg(fg().opacity(0.08 * tile.over))))
        .when(tile.picked > 0.0, |el| el.child(mark(tile.picked)))
        .child(picture_edge(RADIUS, tile.chosen));
    let color = if tile.is_bright { fg() } else { muted() };
    div().relative().w(px(wide)).h(px(high + OVER_LABELS + LABELS)).opacity(tile.there).child(face).child(
        mono(text::META)
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(LABELS))
            .line_height(px(LABELS))
            .flex()
            .justify_center()
            .text_color(color.opacity(1.0 - 0.45 * tile.waits))
            .opacity(tile.words)
            .child(div().truncate().child(tile.label.clone())),
    )
}

/// As on the pictures of the library that are in.
fn mark(much: f32) -> Div {
    div().absolute().inset_0().rounded(px(RADIUS)).bg(ground().opacity(0.3 * much)).child(
        div()
            .absolute()
            .top(px(7.0))
            .right(px(7.0))
            .size(px(MARK))
            .rounded(px(MARK / 2.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(fg())
            .shadow(shadow(3.0, 1.0, 0.45))
            .opacity(much)
            .child(icon(Icon::Checkmark, 13.0).text_color(ground())),
    )
}
