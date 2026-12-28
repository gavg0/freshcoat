//! One picture of the wall, as large as the window.

use freshcoat_model::{Detail, picture};
use freshcoat_ui::{Follow, Icon, Motion, button, poster};
use freshcoat_wall::parts::shade;
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels, StatefulInteractiveElement, Styled, Window, div,
    point, px, size,
};

use crate::{page::StylesPage, roll::At, strips::even, words::Fading};

pub struct Look {
    pub tile: u64,
    /// From its place on the wall, 0, to the whole window, 1.
    grown: Follow,
    over: Follow,
    name: Fading,
}

impl StylesPage {
    pub(crate) fn look_at(&mut self, at: At, cx: &mut Context<Self>) {
        let Some(tile) = self.roll.tile(at) else { return };
        let (mut grown, mut over) = (Follow::new(0.0, even(0.38)), Follow::new(0.0, Motion::EaseOut(0.2)));
        grown.to(1.0);
        over.to(1.0);
        self.look = Some(Look { tile: tile.id, grown, over, name: Fading::default() });
        cx.notify();
    }

    /// Whether one is open, and not on its way back.
    pub(crate) fn is_looking(&self) -> bool {
        self.look.as_ref().is_some_and(|look| look.grown.target() == 1.0)
    }

    pub(crate) fn step_look(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(look) = &mut self.look
            && let Some(next) = self.roll.step(look.tile, by)
        {
            look.tile = next.id;
            cx.notify();
        }
    }

    pub(crate) fn turn_look(&mut self, cx: &mut Context<Self>) {
        if let Some(at) = self.look.as_ref().and_then(|look| self.roll.find(look.tile)) {
            self.turn(at, cx);
        }
    }

    pub(crate) fn like_look(&mut self, cx: &mut Context<Self>) {
        if let Some(at) = self.look.take().and_then(|look| self.roll.find(look.tile)) {
            let whole = Bounds::new(point(px(0.0), px(0.0)), size(px(self.sizes.width), px(self.sizes.height)));
            self.like(at, Some(whole), cx);
        }
    }

    /// Back to its place on the wall, which is scrolled to when it is somewhere else.
    pub(crate) fn close_look(&mut self, cx: &mut Context<Self>) {
        let Some(look) = &mut self.look else { return };
        look.grown.to(0.0);
        look.over.to(0.0);
        if let Some(at) = self.roll.find(look.tile) {
            let place = self.roll.place(at, &self.sizes);
            let (top, bottom) = (f32::from(place.top()) - crate::sizes::TOP, f32::from(place.bottom()) + self.sizes.gap);
            let (y, room) = (self.roll.scroll.y() as f32, self.sizes.sight() - self.sizes.tray - crate::sizes::EDGE);
            if top < y || bottom > y + room {
                self.roll.scroll.stop();
                self.roll.scroll.set(f64::from(if top < y { top } else { bottom - room }));
            }
        }
        cx.notify();
    }

    pub(crate) fn large(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sizes = self.sizes;
        let at = self.roll.find(self.look.as_ref()?.tile)?;
        let from = self.on_screen(at);
        let is_in = self.is_taken(at);
        let tile = self.roll.tile(at)?;
        let (recipe, name) = (tile.recipe.clone(), tile.name.clone());
        let look = self.look.as_mut()?;
        let (t, over) = (look.grown.now(window), look.over.now(window));
        if look.grown.target() == 0.0 && !look.grown.is_moving() {
            self.look = None;
            return None;
        }
        look.name.say(name);
        let to: [Pixels; 4] = [px(0.0), px(0.0), px(sizes.width), px(sizes.height)];
        let own = [from.left(), from.top(), from.size.width, from.size.height];
        let [x, y, width, height] = std::array::from_fn(|i| own[i] + (to[i] - own[i]) * t);
        let full = picture("look", &self.model, recipe, Detail::Window).once().radius(12.0 * (1.0 - t));
        let full = div().absolute().left(x).top(y).w(width).h(height).child(full);

        let title = (sizes.title * 0.86).min(sizes.height * 0.11);
        let names = look.name.now(window).into_iter().map(|(name, much)| {
            let name = poster(name, title, sizes.stretch()).fit(sizes.width - 2.0 * sizes.side);
            div().absolute().left_0().right_0().bottom_0().flex().justify_center().opacity(much).child(name)
        });
        let names = div().absolute().left_0().right_0().bottom(px(42.0 + 46.0 + 26.0)).children(names);
        let step = |id: &'static str, about: &'static str, sign: Icon, by: isize| {
            button(id, about).tall().icon(sign).icon_only().on_click(cx.listener(move |own, _, _, cx| own.step_look(by, cx)))
        };
        let like = button("look-like", "More like this").tall().icon(Icon::Grid).on_click(cx.listener(|own, _, _, cx| own.like_look(cx)));
        let add = if is_in { button("look-add", "In it").icon(Icon::Checkmark) } else { button("look-add", "Add").main() };
        let add = add.tall().key("return").on_click(cx.listener(|own, _, _, cx| own.turn_look(cx)));
        let row = div()
            .id("look-row")
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(42.0))
            .flex()
            .justify_center()
            .gap(px(10.0))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(step("look-before", "The one before (←)", Icon::ChevronLeft, -1))
            .child(like)
            .child(add)
            .child(step("look-next", "The next one (→)", Icon::ChevronRight, 1));
        let over = div()
            .absolute()
            .inset_0()
            .opacity(over)
            .child(shade(f64::from(sizes.height * 0.46), 0.9, false))
            .child(shade(140.0, 0.5, true))
            .child(names)
            .child(row);
        let whole = div().id("large").absolute().inset_0().occlude().child(full).child(over);
        // A click beside the buttons goes back, like in the Library.
        Some(whole.on_click(cx.listener(|own, _, _, cx| own.close_look(cx))).into_any_element())
    }
}
