//! A picture of the library with its name: a mark for what is in the collection, and a download's state.

use std::sync::Arc;

use freshcoat_desktop::DownloadState;
use freshcoat_kit::Recipe;
use freshcoat_model::{Detail, picture};
use freshcoat_ui::{Icon, fg, ground, icon, mix, mono, muted, picture_edge, sans, shadow, text};
use gpui::{
    Div, ElementId, FontWeight, IntoElement, ParentElement, PathBuilder, RenderImage, SharedString, Styled, canvas, div, point,
    prelude::FluentBuilder, px,
};

use super::{Model, mac::megabytes};
use crate::{lift::cover, parts::video_sign};

const RADIUS: f32 = 12.0;

/// All a cell is drawn from, so it can be drawn again for every strip of a fading edge.
#[derive(Clone)]
pub(super) struct Cell {
    pub key: SharedString,
    pub name: SharedString,
    pub recipe: Option<Recipe>,
    /// Of the video it came from.
    pub seconds: Option<f32>,
    pub is_mac: bool,
    pub preview: Option<(Arc<RenderImage>, f32)>,
    pub is_dark: bool,
    pub can_add: bool,
    pub badge: Option<Badge>,
    pub over: f32,
    pub on: f32,
    pub there: f32,
}

#[derive(Clone)]
pub(super) enum Badge {
    /// "45 MB"
    Load(String),
    Loading(f32),
    Failed(String),
}

impl Badge {
    /// `size` is None when Apple doesn't offer it any more.
    pub fn new(state: Option<DownloadState>, size: Option<u64>) -> Option<Self> {
        match state {
            Some(DownloadState::Loading(part)) => Some(Self::Loading(part as f32)),
            Some(DownloadState::Failed(why)) => Some(Self::Failed(why)),
            None => size.map(|size| Self::Load(if size > 0 { format!("{} MB", megabytes(size)) } else { "Download".to_owned() })),
        }
    }
}

pub(super) fn cell_el(cell: &Cell, [wide, high]: [f32; 2], model: &Model) -> Div {
    let face = if cell.is_mac {
        let under = div().absolute().inset_0().rounded(px(RADIUS)).bg(fg().opacity(0.07));
        div().absolute().inset_0().child(under).when_some(cell.preview.clone(), |el, (image, shown)| {
            el.child(div().absolute().inset_0().opacity(shown).child(cover(image, RADIUS)))
        })
    } else {
        div()
            .absolute()
            .inset_0()
            .child(picture(ElementId::Name(cell.key.clone()), model, cell.recipe.clone(), Detail::Small).radius(RADIUS))
    };
    let shown = cell.on.max(if cell.can_add { cell.over } else { 0.0 });
    let mark = div()
        .absolute()
        .top(px(8.0))
        .right(px(8.0))
        .size(px(24.0))
        .rounded(px(12.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(mix(ground().opacity(0.62), fg(), cell.on))
        // Off-white on a white picture needs its own edge.
        .shadow(shadow(3.0, 1.0, 0.45 * cell.on))
        .opacity(shown)
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .opacity(1.0 - cell.on)
                .child(icon(Icon::Plus, 14.0).text_color(fg())),
        )
        .child(icon(Icon::Checkmark, 14.0).text_color(ground()).opacity(cell.on));
    let pale = if cell.badge.is_some() { 0.62 } else { 1.0 };
    let name = div()
        .mt(px(8.0))
        .h(px(18.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            sans(text::LABEL).line_height(px(18.0)).font_weight(FontWeight::MEDIUM).flex_1().min_w_0().truncate().child(cell.name.clone()),
        )
        .when(cell.is_dark, |el| el.child(icon(Icon::MoonFill, 11.0).flex_none().text_color(fg().opacity(0.72))));
    div()
        .w(px(wide))
        .opacity(cell.there)
        .child(
            div()
                .relative()
                .h(px(high))
                .child(div().absolute().inset_0().opacity(pale + (1.0 - pale) * cell.over).child(face))
                .child(div().absolute().inset_0().rounded(px(RADIUS)).bg(fg().opacity(0.08 * cell.over)))
                .children(video_sign(cell.seconds, wide))
                .child(picture_edge(RADIUS, 0.0))
                .when(shown > 0.0, |el| el.child(mark))
                .children(cell.badge.as_ref().map(|badge| badge_el(badge, cell.over, wide))),
        )
        .child(name)
}

fn badge_el(badge: &Badge, over: f32, wide: f32) -> Div {
    let pill = || {
        div()
            .absolute()
            .right(px(8.0))
            .bottom(px(8.0))
            .h(px(30.0))
            .px(px(11.0))
            .rounded(px(10.0))
            .flex()
            .items_center()
            .gap(px(7.0))
            .bg(ground().opacity(0.8))
            .border_1()
            .border_color(fg().opacity(0.16 + 0.24 * over))
            .whitespace_nowrap()
    };
    let words = |words: String| sans(text::LABEL).font_weight(FontWeight::MEDIUM).child(words);
    match badge {
        Badge::Load(size) => pill().child(icon(Icon::ArrowDown, 14.0).text_color(fg())).child(words(size.clone())),
        Badge::Loading(part) => pill().child(ring(*part)).child(mono(text::META).child(format!("{} %", (part * 100.0) as i32))),
        Badge::Failed(why) => div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .left(px(8.0))
                    .top(px(8.0))
                    .max_w(px(wide - 16.0))
                    .px(px(9.0))
                    .py(px(5.0))
                    .rounded(px(9.0))
                    .bg(ground().opacity(0.84))
                    .child(sans(text::META).text_color(muted()).line_clamp(2).child(why.clone())),
            )
            .child(pill().child(icon(Icon::ArrowDown, 14.0).text_color(fg())).child(words("Try again".to_owned()))),
    }
}

/// How far a download is.
fn ring(part: f32) -> impl IntoElement {
    const SIZE: f32 = 13.0;
    canvas(
        |_, _, _| (),
        move |room, (), window, _| {
            let arc = |to: f32| {
                let mut line = PathBuilder::stroke(px(2.0));
                for step in 0..=40 {
                    let angle = std::f32::consts::TAU * to * step as f32 / 40.0;
                    let at = room.center() + point(px(angle.sin() * SIZE / 2.0), px(-angle.cos() * SIZE / 2.0));
                    if step == 0 { line.move_to(at) } else { line.line_to(at) }
                }
                line.build().ok()
            };
            if let Some(path) = arc(1.0) {
                window.paint_path(path, fg().opacity(0.25));
            }
            if let Some(path) = arc(part.clamp(0.03, 1.0)) {
                window.paint_path(path, fg());
            }
        },
    )
    .size(px(SIZE))
}
