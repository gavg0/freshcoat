use freshcoat_kit::Recipe;
use freshcoat_model::{Detail, PhotoInHand, Route, Section, picture};
use freshcoat_ui::{Icon, StripHandle, button, drag_strip, fg, look, picture_edge, tipped, touch, wire};
use gpui::{
    App, Context, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, RenderOnce, StatefulInteractiveElement,
    Styled, Window, div, px,
};

use crate::{actions::Around, ask::choose_photo};

/// Your newest photos, one click from their finishes.
pub struct Photos {
    around: Around,
    strip: StripHandle,
}

const WIDTH: f32 = 598.0;
const TILE: (f32, f32) = (142.0, 92.0);
/// The rest is in the Library.
const MOST: usize = 12;

impl Photos {
    pub fn new(around: Around, cx: &mut Context<Self>) -> Self {
        cx.observe(&around.wall, |_, _, cx| cx.notify()).detach();
        cx.observe(&around.model, |_, _, cx| cx.notify()).detach();
        Self { around, strip: StripHandle::default() }
    }
}

impl Render for Photos {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.around.model.read(cx);
        let own = model.own_photos();
        let (count, in_hand) = (own.len(), model.photo_in_hand.clone());
        let is_it = |photo: &PhotoInHand| in_hand.as_ref().is_some_and(|hand| hand.photo.source == photo.photo.source);
        // One that wasn't kept yet is only here.
        let new = in_hand.clone().filter(|_| !own.iter().any(is_it));
        let photos: Vec<_> = new.into_iter().chain(own).take(MOST).map(|photo| (is_it(&photo), photo)).collect();
        let (around, shown) = (self.around.clone(), photos.len());
        let strip = drag_strip("photos").track(&self.strip).gap(10.0).pad(4.0).items(shown, move |at| {
            let (is_on, photo) = photos[at].clone();
            PhotoTile { around: around.clone(), photo, is_on }
        });
        let width = (shown as f32 * (TILE.0 + 10.0) - 10.0).min(WIDTH);
        let (chooses, all) = (self.around.clone(), self.around.navigator.clone());
        let another = button("another", "Choose another").small().icon(Icon::Plus).on_click(move |_, _, cx| choose_photo(&chooses, cx));
        let all = button("all", format!("All {count} photos")).quiet().small().on_click(move |_, _, cx| {
            all.update(cx, |navigator, cx| navigator.open(Route::Library(Section::Photos), cx));
        });
        let foot = div().flex().items_center().gap(px(8.0)).child(another).children((count > 1).then_some(all));
        div().flex().flex_col().gap(px(14.0)).child(div().w(px(width + 8.0)).mx(px(-4.0)).child(strip)).child(foot)
    }
}

#[derive(IntoElement)]
struct PhotoTile {
    around: Around,
    photo: PhotoInHand,
    is_on: bool,
}

impl RenderOnce for PhotoTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { around, photo, is_on } = self;
        let id = ElementId::Name(format!("photo-{:?}", photo.photo.source).into());
        let (own, now) = touch(id.clone(), is_on, false, window, cx);
        let name = div()
            .w(px(TILE.0))
            .truncate()
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font_weight(if is_on { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
            .opacity(0.72 + 0.28 * now.hover.max(now.on))
            .child(photo.name.clone());
        let face = div()
            .relative()
            .w(px(TILE.0))
            .h(px(TILE.1))
            .child(picture("photo", &around.model, Recipe::plain(photo.photo.clone()), Detail::Small).radius(look::RADIUS))
            .child(div().absolute().inset_0().rounded(px(look::RADIUS)).bg(fg().opacity(0.12 * now.hover * (1.0 - now.on))))
            .child(picture_edge(look::RADIUS, now.on));
        let about = format!("{} in twelve finishes", photo.name);
        let el = div().id(id).flex_none().flex().flex_col().gap(px(7.0)).opacity(1.0 - 0.2 * now.press).child(face).child(name);
        wire(tipped(el, about), &own, false).on_click(move |_, _, cx| {
            let photo = photo.clone();
            around.model.update(cx, |model, cx| {
                let last = model.photo_in_hand.replace(photo.clone()).filter(|last| last.photo.source != photo.photo.source);
                model.put_photos_down(last.as_slice(), cx);
                cx.notify();
            });
        })
    }
}
