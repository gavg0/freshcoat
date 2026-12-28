//! The picture that is there, kept: it stays, so the button that kept it can set it.

use freshcoat_model::Draft;
use gpui::{App, Context, Window};

use super::{ShufflePage, side::CAP};
use crate::{
    Verdict, WallTile,
    actions::Around,
    keep_button::{KeepButton, Kept, has_choice, keep_button},
};

impl ShufflePage {
    /// Keeps the picture that is there and leaves it there, so the same button can set it. A kept one goes on to the next.
    pub(super) fn keep(&mut self, cx: &mut Context<Self>) {
        let Some(tile) = self.tile(cx) else { return };
        let model = self.around.model.clone();
        if self.around.wall.read(cx).in_library(&tile, model.read(cx)).is_some() {
            return self.press(Verdict::Keep, cx);
        }
        self.lose_grip();
        self.waits = None;
        self.around.go(cx, |wall, cx| wall.keep(&tile, &model, cx));
        model.update(cx, |model, cx| model.know_tip("one/swipe", cx));
        cx.notify();
    }

    /// "Keep" and what it becomes. `cap`: its key, and whether it lies on a light button.
    pub(super) fn keep_button(&self, id: &'static str, tile: &WallTile, cap: Option<bool>, cx: &mut Context<Self>) -> KeepButton {
        let (model, own) = (&self.around.model, cx.weak_entity());
        let kept = self.around.wall.read(cx).in_library(tile, model.read(cx));
        let button = keep_button(id, kept, model, cx).tip("Into the library (K)");
        let button = button.on_keep(move |_, cx| drop(own.update(cx, |own, cx| own.keep(cx))));
        if let Some(is_light) = cap { button.cap("K", is_light) } else { button }
    }

    /// How wide `keep_button` gets.
    pub(super) fn keep_wide(&self, tile: &WallTile, pad: f32, has_cap: bool, window: &Window, cx: &App) -> f32 {
        let model = self.around.model.read(cx);
        let kept = Kept::of(self.around.wall.read(cx).in_library(tile, model), model);
        KeepButton::width(&kept, has_choice(model), pad, window) + if has_cap && kept == Kept::Not { CAP } else { 0.0 }
    }

    /// What the Studio opens with for the picture that is there: the library's own, once it is in it.
    pub(super) fn draft(around: &Around, tile: &WallTile, cx: &App) -> Draft {
        let wall = around.wall.read(cx);
        match wall.in_library(tile, around.model.read(cx)) {
            Some(kept) => Draft { picture: Some(kept.id.clone()), ..Draft::new(kept.recipe.clone(), kept.name.clone()) },
            None => Draft { collection: wall.collection.clone(), ..Draft::new(tile.recipe.clone(), wall.library_name(tile)) },
        }
    }
}
