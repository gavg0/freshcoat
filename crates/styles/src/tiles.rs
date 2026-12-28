//! The wall: pictures to click, each at its place.

use freshcoat_model::{Detail, picture};
use freshcoat_ui::{Icon, button, fg, ground, icon, look, mix, muted, picture_edge, sans, text};
use freshcoat_wall::parts::text_width;
use gpui::{
    AnyElement, Context, FontWeight, HoverListenerMode, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, linear_color_stop, linear_gradient, px,
};

use crate::{page::StylesPage, roll::At};

const RADIUS: f32 = look::TILE_RADIUS;
/// So many screens before and after what is seen have their pictures.
const AROUND: f32 = 1.25;

impl StylesPage {
    /// The picture under the pointer, also when the wall moved and the pointer didn't.
    fn tile_over(&self, window: &Window) -> Option<At> {
        let is_free = (self.over.wall || self.pull.is_some()) && self.look.is_none();
        self.tile_at(window.mouse_position()).filter(|_| is_free)
    }

    pub(crate) fn wall(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let sizes = self.sizes;
        let over = self.tile_over(window).and_then(|at| self.roll.tile(at)).map(|tile| tile.id);
        self.tile_hover.leave_others(over.as_slice(), 0.0);
        if let Some(over) = over {
            self.tile_hover.enter(over, 0.0, 1.0);
        }
        let (scrolled, sight) = (self.roll.scroll.y() as f32, sizes.sight());
        let (from, to) = (scrolled - AROUND * sight, scrolled + (1.0 + AROUND) * sight);
        let last = self.roll.batches.len();
        let mut all = Vec::new();
        for at in 0..last + usize::from(self.roll.ahead.is_some()) {
            let top = self.roll.top(at, &sizes);
            let Some(batch) = self.roll.batches.get(at).or(self.roll.ahead.as_ref()) else { continue };
            if top > to || top + batch.height(&sizes) < from {
                continue;
            }
            if batch.is_named && at < last {
                let name = sans(text::LABEL).font_weight(FontWeight::SEMIBOLD).text_color(muted()).child(batch.style.name.clone());
                all.push(div().absolute().left(px(sizes.side + 1.0)).top(px(top - 32.0)).child(name).into_any_element());
            }
            let count = batch.tiles.len();
            all.extend((0..count).map(|tile| self.tile((at, tile), at == last, window, cx)));
        }
        div()
            .id("roll")
            .absolute()
            .top(px(sizes.tools))
            .left_0()
            .right_0()
            .bottom_0()
            .overflow_y_scroll()
            .track_scroll(&self.roll.scroll.handle)
            .on_scroll(cx.listener(|own, _, _, cx| {
                own.roll.scroll.stop();
                cx.notify();
            }))
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|own, on: &bool, _, cx| {
                own.over.wall = *on;
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|own, event: &gpui::MouseDownEvent, _, cx| own.begin_pull(event.position, cx)))
            .on_mouse_move(cx.listener(|own, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    own.pull_to(event.position, cx)
                } else {
                    own.end_pull(cx)
                }
                cx.notify();
            }))
            .child(div().relative().w_full().h(px(self.roll.height(&sizes))).children(all))
            .into_any_element()
    }

    fn tile(&mut self, at: At, is_ahead: bool, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (sizes, place) = (self.sizes, self.roll.place(at, &self.sizes));
        let batch = if is_ahead { self.roll.ahead.as_mut() } else { self.roll.batches.get_mut(at.0) };
        let Some(tile) = batch.and_then(|batch| batch.tiles.get_mut(at.1)) else { return div().into_any_element() };
        tile.ring.to(f32::from(self.keeping.taken(tile.id, &tile.recipe).is_some()));
        let ring = tile.ring.now(window);
        let hover = self.tile_hover.now(&tile.id, window).unwrap_or_default();
        let own = picture(("tile", tile.id as usize), &self.model, tile.recipe.clone(), Detail::Medium);
        let own = own.once().fade(!self.is_live).radius(RADIUS);
        let name = tile.name.clone();
        let whole = div().absolute().left(place.left()).top(place.top()).w(place.size.width).h(place.size.height).child(own);
        if is_ahead {
            // Drawn already, and not to be seen before somebody asks for it.
            return whole.opacity(0.0).into_any_element();
        }
        let whole = whole.child(picture_edge(RADIUS, ring));
        let whole = if hover > 0.0 { whole.child(self.veil(at, &name, hover, window, cx)) } else { whole };
        let seen = ring.max(hover);
        let check = (seen > 0.0).then(|| {
            div()
                .absolute()
                .right(px(8.0))
                .top(px(8.0))
                .size(px(26.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .border_2()
                .border_color(mix(fg().opacity(0.8), fg(), ring))
                .bg(mix(ground().opacity(0.5), fg(), ring))
                .opacity(seen)
                .child(icon(Icon::Checkmark, if sizes.is_small { 13.0 } else { 14.0 }).text_color(mix(fg(), ground(), ring)))
        });
        whole.children(check).into_any_element()
    }

    /// Its name and what else can be done with it.
    fn veil(&self, at: At, name: &str, seen: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (sizes, tile) = (self.sizes, self.sizes.tile);
        let inset = if sizes.is_small { 8.0 } else { 9.0 };
        let size = if sizes.is_small { text::META } else { text::BODY };
        // Beside the buttons while it is short enough, else over them: a name is never cut.
        let room = tile.0 - 12.0 - 2.0 * look::SMALL_BUTTON - 6.0 - inset - 8.0;
        let is_beside = text_width(name, size, FontWeight::SEMIBOLD, window) as f32 <= room;
        let line = sans(size).absolute().left(px(12.0)).font_weight(FontWeight::SEMIBOLD).truncate().child(name.to_owned());
        let high = look::SMALL_BUTTON;
        let line = if is_beside {
            line.right(px(tile.0 - 12.0 - room)).bottom(px(inset + (high - freshcoat_ui::leading(size)) / 2.0))
        } else {
            line.right(px(12.0)).bottom(px(inset + high + 4.0))
        };
        let like = button("like", "More like this").small().icon(Icon::Grid).icon_only();
        let like = like.on_click(cx.listener(move |own, _, _, cx| {
            let from = own.on_screen(at);
            own.like(at, Some(from), cx);
        }));
        let large = button("large", "Look large").small().icon(Icon::Large).icon_only();
        let large = large.on_click(cx.listener(move |own, _, _, cx| own.look_at(at, cx)));
        // A press on one of them isn't one on the picture.
        let row = div()
            .absolute()
            .right(px(inset))
            .bottom(px(inset))
            .flex()
            .gap(px(6.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(like)
            .child(large);
        let dark = |from: f32, to: f32| {
            linear_gradient(0.0, linear_color_stop(ground().opacity(from), 0.0), linear_color_stop(ground().opacity(to), 1.0))
        };
        let high = if is_beside { 96.0 } else { 122.0_f32 }.min(tile.1);
        div()
            .id(("veil", at.0 * 100 + at.1))
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(high))
            .opacity(seen)
            .child(div().absolute().left_0().right_0().bottom_0().h(px(high)).rounded_b(px(RADIUS)).bg(dark(0.94, 0.0)))
            .child(line)
            .child(row)
            .into_any_element()
    }
}
