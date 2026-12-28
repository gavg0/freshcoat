//! No photo yet, or its file isn't on this Mac: the finishes on a picture of Freshcoat's own, and how to get one of yours.

use std::{path::PathBuf, sync::LazyLock};

use freshcoat_kit::{Dice, EffectKind, PhotoBase, PhotoBaseSource, Recipe, ShapeKind, Shuffler};
use freshcoat_model::{Detail, Navigator, Route, WallpaperModel, picture, side};
use freshcoat_ui::{Icon, button, fg, ground, poster, sans};
use gpui::{App, Div, Entity, InteractiveElement, ParentElement, Styled, Window, div, px};

use crate::{WallGrid, actions::Around};

/// The finishes of a photo, on a shape.
static SAMPLES: LazyLock<Vec<Recipe>> = LazyLock::new(|| {
    let photo = PhotoBase::new(PhotoBaseSource::Mac(String::new()));
    let finishes = Shuffler::finishes(&photo, None, &mut Dice::new(5));
    let sheets = Recipe::shaped(ShapeKind::Sheets, [("count", 7.0), ("angle", 8.0)], [freshcoat_kit::RGB::new(0.0, 0.0, 0.0); 5]);
    finishes
        .into_iter()
        .map(|(_, mut recipe)| {
            recipe.base = sheets.base.clone();
            recipe.seed = 12.0;
            recipe.layers.retain(|layer| layer.kind != EffectKind::Text);
            recipe
        })
        .collect()
});

/// `missing`: the name of the photo that isn't here.
pub fn ask_for_photo(missing: Option<&str>, around: &Around, window: &Window) -> Div {
    let whole = window.viewport_size();
    let (grid, width) = (WallGrid::new(whole, 1.0), f32::from(whole.width));
    let tiles = SAMPLES.iter().take(WallGrid::COUNT).enumerate().map(|(index, recipe)| {
        let cell = grid.cell(index);
        let place = div().absolute().left(cell.left()).top(cell.top()).w(cell.size.width).h(cell.size.height);
        place.child(picture(("sample", index), &around.model, recipe.clone(), Detail::Medium))
    });
    let (title, line, choose) = match missing {
        None => ("Drop a photo or video".to_owned(), "You get it in twelve finishes.", "Choose one"),
        Some(name) => {
            (format!("{name} is missing"), "Its file isn't on this Mac. The wall starts by itself when it's back.", "Use another one")
        }
    };
    let chooses = around.clone();
    let leaves = around.navigator.clone();
    let room = width - 2.0 * side(window);
    let words = div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(22.0))
        .child(poster(title, if width < 1300.0 { 72.0 } else { 104.0 }, 118.0).fit(room))
        .child(sans(17.0).max_w(px(room)).text_center().text_color(fg().opacity(0.86)).child(line))
        .child(
            div()
                .pt(px(6.0))
                .flex()
                .gap(px(8.0))
                .child(button("choose", choose).main().icon(Icon::Photo).on_click(move |_, _, cx| choose_photo(&chooses, cx)))
                .child(
                    button("without", "Shuffle without one")
                        .icon(Icon::Shuffle)
                        .on_click(move |_, _, cx| leaves.update(cx, |navigator, cx| navigator.replace_top(Route::Shuffle, cx))),
                ),
        );
    div()
        .absolute()
        .inset_0()
        .occlude()
        .bg(ground())
        .children(tiles)
        .child(div().absolute().inset_0().bg(ground().opacity(0.66)))
        .child(words)
}

pub fn choose_photo(around: &Around, cx: &mut App) {
    let files = around.model.read(cx).choose_photos();
    let (model, navigator) = (around.model.clone(), around.navigator.clone());
    cx.spawn(async move |cx| {
        let files = files.await;
        if !files.is_empty() {
            cx.update(|cx| take(files, &model, &navigator, cx));
        }
    })
    .detach();
}

/// One photo gets the wall. Several are kept as they are.
pub fn take(files: Vec<PathBuf>, model: &Entity<WallpaperModel>, navigator: &Entity<Navigator>, cx: &mut App) {
    let taken = model.update(cx, |model, cx| model.take_in(files, None, cx));
    let navigator = navigator.clone();
    cx.spawn(async move |cx| {
        if taken.await.is_some() {
            cx.update(|cx| navigator.update(cx, |navigator, cx| navigator.open(Route::Photo, cx)));
        }
    })
    .detach();
}

/// What is said while files are held over the page.
pub fn drop_here(seen: f32, window: &Window) -> Div {
    let room = f32::from(window.viewport_size().width) - 80.0;
    div()
        .absolute()
        .inset_0()
        .opacity(seen)
        .bg(ground().opacity(0.72))
        .child(div().absolute().inset(px(20.0)).rounded(px(24.0)).border_2().border_dashed().border_color(fg().opacity(0.7)))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(20.0))
                .child(poster("Let go", 104.0, 118.0).fit(room))
                .child(sans(17.0).text_color(fg().opacity(0.86)).child("One comes in twelve finishes. Several are kept as they are.")),
        )
}
