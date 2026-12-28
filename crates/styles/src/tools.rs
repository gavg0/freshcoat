//! The row over the wall: more, all of them, how wild, and which colour.

use freshcoat_kit::styles::{Hue, Wish};
use freshcoat_model::paint_of;
use freshcoat_ui::{FADE, HOVER, Paint, Phase, button, flowing, ground, look, slider, swatch, theme::hues};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div,
    linear_color_stop, linear_gradient, px,
};

use crate::{opening::eased, page::StylesPage};

impl StylesPage {
    /// The colours of the newest pictures. While they follow the slider it keeps its own.
    fn dress(&mut self) {
        if !self.is_live {
            let tiles = self.roll.batches.last().map_or(&[][..], |last| &last.tiles);
            let first = tiles.iter().find(|tile| !tile.recipe.shows_photo_colors());
            self.paint = first.map_or_else(Paint::quiet, |tile| paint_of(&tile.recipe, None));
        }
    }

    pub(crate) fn tools(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let sizes = self.sizes;
        let more = button("more", "More pictures").key("space").on_click(cx.listener(|own, _, _, cx| own.more(cx)));
        let count = self.roll.batches.last().map_or(sizes.count(), |last| last.tiles.len());
        let all = button("all", format!("Take all {count}")).quiet().disabled(self.has_all());
        let all = all.on_click(cx.listener(|own, _, _, cx| own.take_all(cx)));

        let page = cx.entity();
        self.dress();
        let paint = flowing("tools-paint", self.paint, false, window, cx);
        let wild = slider("wild", self.wish.wild, 0.0..=1.0).ends("Calm", "Wild").paint(paint).standard(Wish::MIDDLE).high(look::BUTTON);
        let wild = wild.on_change(move |wild, phase, _, cx| {
            page.update(cx, |own, cx| own.set_wild(wild, phase == Phase::Done, cx));
        });
        let wild = div().flex_none().w(px(if sizes.is_small { 164.0 } else { 220.0 })).child(wild);

        let others = 1.0 - 0.55 * eased("one-hue", f32::from(self.wish.hue.is_some()), FADE, window, cx);
        let dot = if sizes.is_small { 18.0 } else { 22.0 };
        let dots: Vec<_> = Hue::ALL
            .into_iter()
            .zip(hues())
            .map(|(hue, color)| {
                let (is_on, is_over) = (self.wish.hue == Some(hue), self.over.hue == Some(hue));
                let much = eased(hue.title(), f32::from(is_on || is_over), HOVER, window, cx);
                let own = swatch(("hue", hue as usize), color).dot(dot).on(is_on).tip(hue.title());
                let own = own.on_click(cx.listener(move |own, _, _, cx| own.set_hue((!is_on).then_some(hue), cx)));
                div()
                    .id(("hue-place", hue as usize))
                    .p(px(6.0))
                    .opacity(others + (1.0 - others) * much)
                    .on_hover(cx.listener(move |own, on: &bool, _, cx| {
                        own.over.hue = if *on { Some(hue) } else { own.over.hue.filter(|over| *over != hue) };
                        cx.notify();
                    }))
                    .child(own)
            })
            .collect();
        let dots = div().flex().ml(px(if sizes.is_small { 4.0 } else { 14.0 })).mr(px(-6.0)).children(dots);

        // Where the wall runs in under them.
        let scrolled = (self.roll.scroll.y() as f32 / 12.0).clamp(0.0, 1.0);
        let edge = linear_gradient(180.0, linear_color_stop(ground(), 0.0), linear_color_stop(ground().opacity(0.0), 1.0));
        let edge = div().absolute().left_0().right_0().top(px(sizes.tools)).h(px(12.0)).bg(edge).opacity(scrolled);
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(sizes.tools))
            .px(px(sizes.side))
            .flex()
            .items_center()
            .gap(px(8.0))
            .bg(ground())
            .child(more)
            .child(all)
            .child(div().flex_1())
            .child(wild)
            .child(dots)
            .child(edge)
            .into_any_element()
    }
}
