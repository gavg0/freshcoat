use std::rc::Rc;

use freshcoat_kit::{Dice, Picture, Recipe, ShuffleOptions, ShuffleText, Shuffler, WallpaperCollection};
use freshcoat_model::{Detail, WallpaperModel, picture};
use freshcoat_ui::{FADE, Follow, Icon, Touched, clip, fg, ground, icon, mix, theme, tip, touch, wire};
use gpui::{
    App, ClickEvent, Context, Div, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, RenderOnce,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{parts::pt, plan::INNER};

/// Pictures nobody has seen before. With a seed they are always the same.
pub fn fresh(count: usize, seed: Option<u64>) -> Vec<Recipe> {
    let options = ShuffleOptions { text: ShuffleText::Off, ..Default::default() };
    Shuffler::recipes(count, &options, &mut seed.map_or_else(Dice::fresh, Dice::new))
}

/// One of them. A click puts it in, the next one takes it out again.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub recipe: Recipe,
    /// What it became in the library.
    taken: Option<Picture>,
}

impl Offer {
    pub fn new(recipe: Recipe) -> Self {
        Self { recipe, taken: None }
    }

    /// An Undo can have taken it out as well.
    pub fn is_in(&self, collection: &WallpaperCollection) -> bool {
        self.taken.as_ref().is_some_and(|taken| collection.pictures.contains(&taken.id))
    }

    pub fn turn(&mut self, into: &str, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
        let Some(collection) = model.collection(into) else { return };
        if !self.is_in(collection) || self.taken.as_ref().is_none_or(|taken| model.picture(&taken.id).is_none()) {
            let kept = model.keep(&self.recipe, None, Some(into), cx);
            self.taken = model.picture(&kept.id).cloned();
            return;
        }
        let Some(taken) = self.taken.as_ref().and_then(|taken| model.picture(&taken.id)).cloned() else { return };
        model.remove(&taken.id, into, cx);
        // Nobody else has it by now, so it is as if it had never been kept.
        let is_elsewhere = model.collections().iter().any(|other| other.pictures.contains(&taken.id));
        if !is_elsewhere && !model.is_showing(&freshcoat_kit::Showing::Picture(taken.id.clone())) {
            model.save_picture(&Picture { deleted_at: Some(taken.created_at), ..taken }, cx);
        }
        self.taken = None;
    }
}

/// With the place in the strip.
pub type Take = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Fresh pictures where a collection's own will be, those that are in it with a check.
pub fn strip(offers: &[(Recipe, bool)], model: &Entity<WallpaperModel>, take: &Take) -> Div {
    let tile = |(index, (recipe, is_in)): (usize, &(Recipe, bool))| OfferTile {
        index,
        recipe: recipe.clone(),
        is_in: *is_in,
        model: model.clone(),
        take: take.clone(),
    };
    div().absolute().inset_0().flex().gap(pt(INNER)).bg(theme::panel()).children(offers.iter().enumerate().map(tile))
}

#[derive(IntoElement)]
struct OfferTile {
    index: usize,
    recipe: Recipe,
    is_in: bool,
    model: Entity<WallpaperModel>,
    take: Take,
}

impl RenderOnce for OfferTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { index, is_in, take, .. } = self;
        let id = gpui::ElementId::from(("offer", index));
        let (own, Touched { hover, press, .. }) = touch(id.clone(), false, false, window, cx);
        let state = window.use_keyed_state(gpui::ElementId::from(("offer in", index)), cx, |_, _| Follow::new(f32::from(is_in), FADE));
        let inside = state.update(cx, |inside, _| {
            inside.to(f32::from(is_in));
            inside.now(window)
        });
        let name = Shuffler::name(&self.recipe, None);
        let words = if is_in { format!("Take {name} out") } else { format!("Put {name} in") };
        let lit = hover.max(inside);
        let sign = |sign: Icon, shown: f32| {
            let place = div().absolute().inset_0().flex().items_center().justify_center().opacity(shown);
            place.child(icon(sign, 18.0).text_color(mix(fg(), ground(), lit)))
        };
        let round = div()
            .relative()
            .size(px(38.0 - 2.0 * press))
            .rounded_full()
            .bg(mix(ground().opacity(0.6), fg(), lit))
            .child(sign(Icon::Plus, 1.0 - inside))
            .child(sign(Icon::Checkmark, inside));
        let el = div()
            .id(id)
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(clip(0.0, div().size_full().child(picture("picture", &self.model, self.recipe, Detail::Medium).once())))
            .child(div().absolute().inset_0().bg(ground().opacity(0.42 * (1.0 - lit))))
            .child(div().absolute().inset_0().flex().items_center().justify_center().child(round));
        // Before `wire`, so that hears the press first.
        wire(el.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()), &own, false)
            .tooltip(move |_, cx| tip(words.clone()).view(cx))
            .on_click(move |event: &ClickEvent, window, cx| {
                cx.stop_propagation();
                // The second half of a double click would take it out again.
                if event.click_count() < 2 {
                    take(index, window, cx);
                }
            })
    }
}
