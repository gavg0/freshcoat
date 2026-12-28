//! The left end of the dock: the photo on the wall and what you kept of it.

use freshcoat_kit::{Picture, Recipe};
use freshcoat_model::{Detail, Draft, PhotoInHand, picture};
use freshcoat_ui::{Icon, fg, ground, icon, look, picture_edge, tipped, touch, wire};
use gpui::{
    App, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement,
    Styled, Window, div, px,
};

use crate::{
    Picker,
    actions::Around,
    dock::{Density, Places, entering},
    flow::{line, tells},
    touch::{ROW, words},
};

/// Fades in when `id` is another one than before.
pub fn arrives(id: impl Into<ElementId>, child: Div) -> Arrives {
    Arrives { id: id.into(), child }
}

#[derive(IntoElement)]
pub struct Arrives {
    id: ElementId,
    child: Div,
}

impl RenderOnce for Arrives {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let seen = entering(window, cx, self.id);
        self.child.opacity(seen)
    }
}

pub fn left(around: &Around, places: &Places, photo: &PhotoInHand, picker: Option<Picker>, density: Density) -> Div {
    let count = Count { around: around.clone(), name: photo.name.clone().into() };
    let opens = around.clone();
    let count = words("kept", 0.86, count, move |_, cx| opens.go(cx, |wall, _| wall.turn(Picker::Kept)));
    let count = div().relative().flex_none().child(count).child(tells(places.chip(Picker::Kept)));
    let crop = CropButton { around: around.clone(), recipe: Recipe::plain(photo.photo.clone()), is_on: picker == Some(Picker::Crop) };
    let crop = div().relative().flex_none().child(crop).child(tells(places.chip(Picker::Crop)));
    let row = div().relative().flex().flex_none().items_center().gap(px(12.0)).pr(px(if density.is_full() { 10.0 } else { 6.0 }));
    row.child(crop).child(count)
}

/// The photo's name, and under it "2 kept", and where to.
#[derive(IntoElement)]
struct Count {
    around: Around,
    name: SharedString,
}

impl RenderOnce for Count {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (wall, model) = (self.around.wall.read(cx), self.around.model.read(cx));
        let count = wall.kept(model).len();
        let kept = match (count, wall.place_of_all(model)) {
            (0, _) => "nothing kept yet".into(),
            (count, None) => format!("{count} kept"),
            (count, Some(place)) => format!("{count} kept in {place}"),
        };
        let name = div().max_w(px(130.0)).truncate().font_weight(FontWeight::SEMIBOLD).child(self.name);
        let kept = div().text_size(px(12.0)).line_height(px(16.0)).opacity(0.62).child(line("photo-count", kept).most(130.0));
        div().flex().flex_col().items_start().child(name).child(kept)
    }
}

/// A kept picture: click opens it in the Studio, × takes it out again.
#[derive(IntoElement)]
pub struct KeptTile {
    around: Around,
    picture: Picture,
    size: (f32, f32),
}

pub fn kept_tile(around: &Around, picture: Picture, size: (f32, f32)) -> KeptTile {
    KeptTile { around: around.clone(), picture, size }
}

impl RenderOnce for KeptTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { around, picture: kept, size: (width, height) } = self;
        let id = ElementId::Name(format!("kept-{}", kept.id).into());
        let (own, now) = touch(id.clone(), false, false, window, cx);
        let takes = {
            let (around, id) = (around.clone(), kept.id.clone());
            move |cx: &mut App| around.go(cx, |wall, cx| wall.take_out(&id, &around.model, cx))
        };
        let mark = div()
            .size(px(18.0))
            .rounded_full()
            .bg(fg())
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Icon::Xmark, 12.0).text_color(ground()));
        let cross =
            div().id("take-out").absolute().top_0().right_0().p(px(4.0)).opacity(now.hover).child(mark).on_click(move |_, _, cx| {
                cx.stop_propagation();
                takes(cx);
            });
        let ring = div().absolute().inset_0().rounded(px(look::RADIUS)).border_2().border_color(fg().opacity(0.9 * now.hover));
        let about = format!("{}: change it in the Studio", kept.name);
        let el = div()
            .id(id)
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .occlude()
            .child(picture("picture", &around.model, kept.recipe.clone(), Detail::Small).radius(look::RADIUS))
            .child(ring)
            .child(tipped(cross, "Take it out"))
            .on_click(move |_, _, cx| {
                let draft = Draft { picture: Some(kept.id.clone()), ..Draft::new(kept.recipe.clone(), kept.name.clone()) };
                around.studio(draft, cx);
            });
        wire(tipped(el, about), &own, false)
    }
}

/// The photo on the wall, small. Opens its crop.
#[derive(IntoElement)]
struct CropButton {
    around: Around,
    recipe: Recipe,
    is_on: bool,
}

impl RenderOnce for CropButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id: ElementId = "crop".into();
        let (own, now) = touch(id.clone(), self.is_on, false, window, cx);
        let around = self.around;
        let sign = div()
            .absolute()
            .inset_0()
            .rounded(px(look::RADIUS))
            .bg(ground().opacity(0.5))
            .flex()
            .items_center()
            .justify_center()
            .opacity(now.hover.max(now.on))
            .child(icon(Icon::Crop, 18.0).text_color(fg()));
        let el = div()
            .id(id)
            .relative()
            .flex_none()
            .w(px(72.0))
            .h(px(ROW))
            .opacity(1.0 - 0.2 * now.press)
            .child(picture("photo", &around.model, self.recipe, Detail::Small).radius(look::RADIUS))
            .child(sign)
            .child(picture_edge(look::RADIUS, 0.0))
            .on_click(move |_, _, cx| around.go(cx, |wall, _| wall.turn(Picker::Crop)));
        wire(tipped(el, "Crop"), &own, false)
    }
}
