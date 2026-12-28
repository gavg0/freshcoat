//! What stands in the lower row of the panel: the pictures to flip through, or the collections one can go into.

use freshcoat_kit::Recipe;
use freshcoat_model::{Detail, WallpaperModel, picture};
use freshcoat_ui::{Icon, fg, icon, motion::lerp, sans, tipped, touch, wire};
use gpui::{
    App, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use crate::pictures::picture_row;

/// A tile, the chosen one, and the row with the chosen one's ring.
pub const TILE: (f32, f32) = (84.0, 52.0);
pub const LARGE: (f32, f32) = (130.0, 82.0);
pub const ROW: f32 = 90.0;
/// What the ring of the chosen one takes on both sides.
pub const RING: f32 = 4.0;
/// A collection with the room for its ring.
pub const COLLECTION: f32 = 182.0;

type OnPick = std::rc::Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct LookTile {
    pub index: usize,
    pub name: SharedString,
    pub recipe: Recipe,
    /// 1 for the one that is up. A spring, so it can be a little more.
    pub on: f32,
    pub model: Entity<WallpaperModel>,
    pub on_pick: OnPick,
}

impl RenderOnce for LookTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(("look", self.index), false, false, window, cx);
        let on = self.on.clamp(0.0, 1.0);
        let hover = now.hover * (1.0 - on);
        let (width, height) = (lerp(TILE.0, LARGE.0, self.on), lerp(TILE.1, LARGE.1, self.on));
        let radius = lerp(7.0, 10.0, on);
        let (index, name, on_pick) = (self.index, self.name, self.on_pick);
        let tile = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .child(picture("picture", &self.model, self.recipe, Detail::Small).radius(radius))
            .child(div().absolute().inset_0().rounded(px(radius)).bg(fg().opacity(0.14 * hover)))
            .child(
                div().absolute().inset_0().rounded(px(radius)).border_1().border_color(fg().opacity(lerp(0.12, 0.4, hover) * (1.0 - on))),
            )
            .child(div().absolute().inset(px(-2.0)).rounded(px(radius + 2.0)).border_2().border_color(fg().opacity(on)));
        let el = div().id(("look", index)).w_full().h(px(ROW)).flex().items_center().justify_center().child(tile);
        tipped(wire(el, &own, false), name).on_click(move |_, window, cx| on_pick(index, window, cx))
    }
}

#[derive(IntoElement)]
pub struct CollectionTile {
    pub index: usize,
    pub title: SharedString,
    pub note: Option<SharedString>,
    /// Empty: a new one.
    pub slots: Vec<Option<Recipe>>,
    pub on: f32,
    pub model: Entity<WallpaperModel>,
    pub on_pick: OnPick,
}

impl RenderOnce for CollectionTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(("into", self.index), false, false, window, cx);
        let on = self.on.clamp(0.0, 1.0);
        let (width, height) = (COLLECTION - 6.0, 52.0);
        let plate = || div().absolute().inset_0().rounded(px(8.0));
        let shown = if self.slots.is_empty() {
            let plus = icon(Icon::Plus, 18.0).text_color(fg());
            plate().bg(fg().opacity(0.08)).flex().items_center().justify_center().child(plus)
        } else {
            picture_row("cell", &self.slots, (width, height), 8.0, false, &self.model)
        };
        let row = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .child(shown)
            .child(plate().bg(fg().opacity(0.12 * now.hover * (1.0 - on))))
            .child(div().absolute().inset(px(-2.0)).rounded(px(10.0)).border_2().border_color(fg().opacity(on)));
        let (index, on_pick) = (self.index, self.on_pick);
        let caption = div()
            .w(px(width))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(sans(13.0).flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(self.title))
            .children(self.note.map(|note| sans(12.0).flex_none().text_color(fg().opacity(0.6)).child(note)));
        let el = div().id(("into", index)).p(px(3.0)).flex().flex_col().gap(px(7.0)).child(row).child(caption);
        wire(el, &own, false).on_click(move |_, window, cx| on_pick(index, window, cx))
    }
}
