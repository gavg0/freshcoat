//! What is tried on, as small pictures.

use freshcoat_kit::{Mode, Recipe, Showing};
use freshcoat_model::{Detail, WallpaperModel, picture};
use freshcoat_ui::{ground, picture_edge};
use gpui::{Div, Entity, ParentElement, Styled, div, prelude::FluentBuilder, px};

/// Pictures side by side in one frame. `is_open`: something goes on under it, so only its upper corners are round.
pub fn picture_row(
    id: &'static str,
    slots: &[Option<Recipe>],
    (width, height): (f32, f32),
    radius: f32,
    is_open: bool,
    model: &Entity<WallpaperModel>,
) -> Div {
    const GAP: f32 = 2.0;
    let count = slots.len().max(1);
    let cell = (width - GAP * (count - 1) as f32) / count as f32;
    let cells = slots.iter().enumerate().map(|(i, recipe)| {
        let (first, last) = (i == 0, i + 1 == count);
        // gpui rounds all corners or none: the ones that should stay square lie outside and are cut off.
        let (left, right) = (if first { 0.0 } else { radius }, if last { 0.0 } else { radius });
        let is_round = first || last;
        let below = if is_open { radius } else { 0.0 };
        let place = div().absolute().top_0().bottom(px(-below));
        let place = if is_round { place.left(px(-left)).right(px(-right)) } else { place.left_0().right_0() };
        let shown = picture((id, i), model, recipe.clone(), Detail::Small).radius(if is_round { radius } else { 0.0 });
        div().relative().flex_none().w(px(cell)).h_full().overflow_hidden().child(place.child(shown))
    });
    let mut row = Vec::with_capacity(count * 2);
    for (i, el) in cells.enumerate() {
        if i > 0 {
            row.push(div().flex_none().w(px(GAP)).h_full().bg(ground()));
        }
        row.push(el);
    }
    div().relative().w(px(width)).h(px(height)).flex().children(row).when(!is_open, |el| el.child(picture_edge(radius, 0.0)))
}

/// Four pictures of a collection, or the one.
pub fn slots(item: &Showing, model: &WallpaperModel) -> Vec<Option<Recipe>> {
    match item {
        Showing::Picture(id) => vec![model.picture(id).map(|picture| picture.recipe.clone())],
        Showing::Collection(id) => {
            let Some(collection) = model.collection(id) else { return Vec::new() };
            let all = model.strip(collection);
            // Dawn, noon, golden hour and night differ the most.
            let picked = if collection.mode == Mode::Sun && all.len() == 6 { vec![0, 2, 3, 5] } else { (0..all.len().min(4)).collect() };
            picked.into_iter().map(|i| model.recipe(&all[i])).collect()
        }
    }
}
