//! What comes after the picture on top, with its times. A click puts one on now.

use freshcoat_kit::{Rect, Size};
use freshcoat_model::{FilmTile, picture};
use freshcoat_ui::{fg, motion::lerp, picture_edge, sans, tip, touch, wire};
use freshcoat_wall::parts::{pt, sharp};
use gpui::{
    AnyElement, App, Context, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use super::follow;
use crate::{layout::Layout, page::LibraryPage, shown::What};

impl LibraryPage {
    pub(super) fn next_ones(
        &mut self,
        layout: &Layout,
        display: Size,
        moves: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let first = layout.next;
        // Right under a display that is lower than its room, and as wide as it unless that gets too narrow.
        let y = layout.display.y + display.height + first.y - layout.display.max_y();
        let y = follow(&mut self.top.next_down, y.round(), moves, window);
        let wide = if display.width >= layout.display.width * 0.8 { display.width } else { layout.display.width };
        let tile = (wide - Layout::GAP * 4.0) / 5.0;
        let place = |at: usize| {
            let x = first.x + (at as f64 * (tile + Layout::GAP)).round();
            Rect::new(x, 0.0, ((at as f64 * (tile + Layout::GAP) + tile).round() + first.x) - x, first.height)
        };
        let items: Vec<_> = self.shown.next.iter().enumerate().map(|(at, one)| (one.id.clone(), place(at), one.clone())).collect();
        let keys: Vec<_> = items.iter().map(|(key, ..)| key.clone()).collect();
        let is_other = moves && keys != self.top.next_keys;
        self.top.next_keys = keys;
        let is_on = self.shown.what == What::On;
        let seen = self.top.next.follow(items, is_other, window);
        seen.into_iter()
            .map(|one| {
                let (tile, page) = (one.data.clone(), cx.weak_entity());
                let recipe = self.model.read(cx).recipe(&tile.slot);
                let detail = sharp(one.at.size(), &self.model, window, cx);
                let view = picture("picture", &self.model, recipe, detail).radius(9.0).into_any_element();
                let act = move |_: &mut Window, cx: &mut App| {
                    page.update(cx, |own, cx| if is_on { own.go_to(&tile, cx) } else { own.look_at(&tile, cx) }).ok();
                };
                let time = one.data.time.clone().unwrap_or_default();
                let key = ElementId::from(format!("next {}", one.key));
                let words = if is_on { format!("Put {} on now", one.data.title) } else { one.data.title.clone() };
                let is_live = one.index.is_some();
                let button = NextTile { id: key.clone(), view, words, is_live, act: Box::new(act) };
                let label = sans(14.0).mt(px(6.0)).h(px(18.0)).w_full().text_center().whitespace_nowrap().text_color(fg().opacity(0.62));
                div()
                    .id(key)
                    .absolute()
                    .left(pt(one.at.x))
                    .top(pt(y + one.at.y))
                    .w(pt(one.at.width))
                    .opacity(one.shown)
                    .child(div().h(pt(one.at.height)).child(button))
                    .child(label.child(time))
                    .into_any_element()
            })
            .collect()
    }

    fn look_at(&mut self, tile: &FilmTile, cx: &mut Context<Self>) {
        let id = tile.slot.picture.clone();
        self.wall.update(cx, |wall, cx| wall.open_look(&id, false, cx));
    }
}

type Press = Box<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
struct NextTile {
    id: ElementId,
    view: AnyElement,
    words: String,
    is_live: bool,
    act: Press,
}

impl RenderOnce for NextTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), false, false, window, cx);
        // It gives way a little under the mouse, from its middle.
        let by = lerp(0.0, 2.0, now.press) - 2.0 * now.hover * (1.0 - now.press);
        let face = div().relative().size_full().child(self.view).child(picture_edge(9.0, 0.0));
        let light = div().absolute().inset_0().border(px(1.5)).rounded(px(9.0)).border_color(fg().opacity(0.75 * now.hover));
        let el = div().id("face").absolute().inset(px(by)).child(face).child(light);
        let el = wire(el, &own, false);
        let (words, act, is_live) = (self.words, self.act, self.is_live);
        div().relative().size_full().child(el.tooltip(move |_, cx| tip(words.clone()).view(cx)).on_click(move |_, window, cx| {
            if is_live {
                act(window, cx);
            }
        }))
    }
}
