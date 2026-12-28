//! What stays at the top edge once the top itself is scrolled out of sight: its picture, name and state, and the same buttons.

use freshcoat_kit::{Rect, Size};
use freshcoat_model::{Detail, Section};
use freshcoat_screens::{DisplayShape, DisplayTile};
use freshcoat_ui::{fg, lights, poster, poster::WIDE, sans, space};
use freshcoat_wall::parts::{dot, fall, pt, text_width};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use crate::{layout::Layout, page::LibraryPage, shown::chosen_display, top::Style};

/// The bar's display.
const SMALL: (f32, f32) = (90.0, 56.0);
/// The name in it, and the line under that.
const NAME: f32 = 28.0;
const LINE: f32 = 14.0;

/// How much of the bar is there: all of it as soon as the last line of the top is under it.
fn shown(scrolled: f64, foot: f64) -> f32 {
    ((scrolled - (foot - Layout::BAR - 70.0)) / 50.0).clamp(0.0, 1.0) as f32
}

/// The page's ground over what is scrolled away, with a soft edge.
fn ground(scrolled: f64) -> Option<Div> {
    let much = ((scrolled - 16.0) / 70.0).clamp(0.0, 1.0) as f32;
    let stops = [(0.0, 1.0), (0.6, 0.985), (0.7, 0.86), (0.8, 0.55), (0.9, 0.2), (1.0, 0.0)];
    (much > 0.0).then(|| fall(stops, 112.0, true).top_0().opacity(much))
}

impl LibraryPage {
    /// Where the bar's display is.
    pub(crate) fn bar_place(&self, window: &Window, cx: &Context<Self>) -> Rect {
        let back = self.navigator.read(cx).back_title(&self.model, cx);
        // Right of the way back, which is as wide as its words.
        let back = back.map_or(0.0, |title| 60.0 + text_width(&title, 14.0, FontWeight::MEDIUM, window).min(260.0) + 20.0);
        let left = f64::from((lights::end(window) + 28.0).max(space::L));
        Rect::new(left + back, f64::from(lights::LINE - SMALL.1 / 2.0), SMALL.0.into(), SMALL.1.into())
    }

    /// How much of the bar is there in this frame.
    pub(crate) fn has_bar(&self, layout: &Layout) -> f32 {
        shown(self.scroll.y(), layout.foot(self.top.high))
    }

    /// The page runs out under the way back and the gear, and under the bar once that is there.
    pub(crate) fn bar(&mut self, layout: &Layout, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut parts: Vec<_> = ground(self.scroll.y()).map(IntoElement::into_any_element).into_iter().collect();
        let much = self.has_bar(layout);
        self.top.bar_place = self.bar_place(window, cx);
        if much == 0.0 {
            return parts;
        }
        let place = self.top.bar_place;
        let end = layout.window.width - 20.0 - 46.0 - 16.0;
        let acts = self.acts(Style::Bar, Some((end - place.x) * 0.5), window, cx);
        let wide = acts.iter().map(|(_, _, width)| width + 8.0).sum::<f64>() - 8.0;
        let display = chosen_display(self.model.read(cx), self.shown.display.as_deref());
        let shape = DisplayShape::fitted(display.size.aspect(), SMALL);
        let sight = self.shown.sight(false);
        self.top.bar_inside.look(&sight, &display, &self.model, cx);
        let recipe = self.shown.recipe.clone().filter(|_| !self.top.bar_inside.replaces());
        let tile = DisplayTile::new("small picture", &display, recipe, shape, &self.model).detail(Detail::Small);
        let inside = self.top.bar_inside.over(&sight, (shape, shape), &display, &self.model, window, cx);
        let left = place.x + f64::from(shape.width) + 16.0;
        let room = (end - wide - 20.0 - left).max(40.0) as f32;

        let names = self.top.bar_title.name.follow(&(self.shown.title.clone(), self.shown.is_sentence), window);
        let names = names
            .into_iter()
            .map(|((name, _), shown)| div().absolute().left_0().top_0().opacity(shown).child(poster(name, NAME, WIDE).fit(room)));
        let states = self.top.bar_title.state.follow(&self.shown.state, window);
        let states = states.into_iter().map(|(state, shown)| {
            let line = sans(LINE).absolute().left_0().top(px(NAME * poster::HEIGHT + 5.0)).w_full().flex().items_center().gap(px(7.0));
            let sign = (state.is_on || state.is_problem).then(|| dot(8.0));
            let words = div().min_w_0().truncate().child(state.line);
            line.text_color(fg().opacity(0.82)).opacity(shown).children(sign).child(words)
        });
        let up = -10.0 * f64::from(1.0 - much);
        let high = f64::from(NAME * poster::HEIGHT + 5.0) + 20.0;
        let whole = div()
            .id("up")
            .absolute()
            .left(pt(place.x))
            .top(pt(up))
            .w(pt(end - wide - 20.0 - place.x))
            .h(pt(Layout::BAR))
            .cursor_pointer()
            .on_click(cx.listener(|own, _, _, cx| own.go(Section::Top, true, cx)))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(pt(place.y + (place.height - f64::from(shape.height)) / 2.0))
                    .w(px(shape.width))
                    .h(px(shape.height))
                    .child(tile)
                    .children(inside),
            )
            .child(
                div()
                    .absolute()
                    .left(pt(left - place.x))
                    .top(pt(place.mid_y() - high / 2.0 + 1.0))
                    .w(px(room))
                    .h(pt(high))
                    .children(names)
                    .children(states),
            );
        let buttons: Vec<_> = acts.into_iter().map(|(act, spec, _)| self.act_button(act, &spec, Style::Bar, true, cx)).collect();
        let row = div().absolute().right(pt(layout.window.width - end)).top(pt(place.mid_y() - 19.0 + up)).flex().gap(px(8.0));
        let bar = div()
            .id("bar")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(pt(Layout::BAR))
            .opacity(much)
            .block_mouse_except_scroll()
            // Nothing is drawn over the wall from here.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(whole)
            .child(row.children(buttons));
        parts.push(bar.into_any_element());
        parts
    }
}

/// How large the page's wall may count as covered at its top.
pub(crate) fn covered(much: f32, window: Size) -> f64 {
    if much > 0.5 { Layout::BAR.min(window.height) } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_comes_when_the_top_goes() {
        assert_eq!(shown(0.0, 552.0), 0.0);
        assert_eq!(shown(300.0, 552.0), 0.0, "its buttons can still be seen");
        assert_eq!(shown(480.0, 552.0), 1.0, "nothing of the top is left");
        assert!((shown(437.0, 552.0) - 0.5).abs() < 0.01);
    }
}
