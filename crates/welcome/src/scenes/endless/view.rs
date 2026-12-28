//! The big key under the title, the three slots, and what takes a click on the sheets.

use freshcoat_ui::{Icon, fg, ground, icon, mix, poster};
use gpui::{
    BoxShadow, Context, Div, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement, Render, StatefulInteractiveElement,
    Styled, Window, black, div, linear_color_stop, linear_gradient, point, px, rgb, white,
};

use super::{Endless, SLOTS, pile, pile::Home};
use crate::press::{feel, quick};

/// At 1440 points.
const KEY: [f32; 2] = [640.0, 135.0];
const EDGE: f32 = 13.0;
/// How far it lies over what is under it once it is down.
const LEFT: f32 = 3.0;

fn room([left, top, wide, high]: pile::Room) -> Div {
    div().absolute().left(px(left)).top(px(top)).w(px(wide)).h(px(high))
}

impl Endless {
    /// Its top, so that the title stands on it as on another line.
    fn key_top(&self) -> f32 {
        self.scale.name_below() + 41.0 * self.scale.unit
    }

    fn big_key(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (scale, unit) = (self.scale, self.scale.unit);
        let id = ElementId::from("space");
        let (touch, now) = quick(&id, false, window, cx);
        let down = self.key.at();
        let edge = EDGE * unit;
        let sinks = down * (EDGE - LEFT) * unit;
        let [wide, high] = KEY.map(|side| side * unit);
        let radius = 26.0 * unit;
        let shadow = |far: f32, blur: f32, alpha: f32| BoxShadow {
            offset: point(px(0.0), px(far * unit)),
            blur_radius: px(blur * unit),
            spread_radius: px(0.0),
            color: black().opacity(alpha),
            inset: false,
        };
        let side = div().absolute().left_0().w_full().top(px(sinks + edge * 0.5)).bottom_0().rounded(px(radius));
        let side = side.bg(rgb(0x9C9382)).shadow(vec![shadow(16.0 - 9.0 * down, 40.0 - 18.0 * down, 0.42), shadow(2.0, 6.0, 0.3)]);
        let light = |color: gpui::Hsla| mix(mix(color, white(), 0.55 * now.hover), color, down.clamp(0.0, 1.0));
        let cap = linear_gradient(
            180.0,
            linear_color_stop(light(rgb(0xFAF5EA).into()), 0.0),
            linear_color_stop(light(mix(rgb(0xDFD6C6).into(), fg(), 0.25 * down.clamp(0.0, 1.0))), 1.0),
        );
        let size = 100.0 * unit;
        let top = div()
            .absolute()
            .left_0()
            .w_full()
            .top(px(sinks))
            .h(px(high))
            .rounded(px(radius))
            .bg(cap)
            .border_t(px(1.0))
            .border_color(white().opacity(0.7))
            .flex()
            .justify_center()
            .pt(px((high - size * 0.72) / 2.0))
            .child(poster("space", size, 124.0).color(ground()));
        let own = cx.entity();
        let el = room([scale.side(), self.key_top(), wide, high + edge]).id(id).cursor_pointer().child(side).child(top);
        feel(el, &touch).on_mouse_down(MouseButton::Left, move |event, _, cx| {
            if !event.first_mouse {
                own.update(cx, |own, cx| own.press(cx));
            }
        })
    }

    fn slots(&self) -> impl Iterator<Item = Div> + use<> {
        // They lie over the film, and what flies past them is in it.
        let (scale, radius, shown) = (self.scale, 12.0 * self.scale.unit, 1.0 - self.pile.covers());
        let taken: Vec<Home> = self.pile.there().map(|(_, home)| home).collect();
        (0..SLOTS).filter(move |index| !taken.contains(&Home::Slot(*index))).map(move |index| {
            let slot = room(pile::slot(index, scale)).rounded(px(radius)).bg(ground().opacity(0.28));
            slot.border(px((1.5 * scale.unit).max(1.0))).border_dashed().border_color(fg().opacity(0.5)).opacity(shown)
        })
    }

    /// What lies there can be fetched back.
    fn sheets(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<impl IntoElement + use<>> {
        let there: Vec<(usize, Home)> = self.pile.there().collect();
        let sheets = there.into_iter().map(|(index, home)| {
            let id = match home {
                Home::Slot(slot) => ElementId::NamedInteger("kept".into(), slot as u64),
                _ => ElementId::NamedInteger("thrown".into(), index as u64),
            };
            let (touch, now) = quick(&id, false, window, cx);
            self.pile.lift(index, now.hover);
            let own = cx.entity();
            let place = room(self.pile.room(index, self.scale)).id(id).cursor_pointer().occlude();
            let sign = matches!(home, Home::Slot(_)).then(|| {
                let side = 28.0 * self.scale.unit.max(0.75);
                let badge = div().size(px(side)).rounded_full().bg(ground().opacity(0.82)).flex().items_center().justify_center();
                let badge = badge.child(icon(Icon::Undo, side * 0.55).text_color(fg()));
                div().size_full().flex().items_center().justify_center().opacity(now.hover).child(badge)
            });
            feel(place.children(sign), &touch).on_click(move |_, _, cx| own.update(cx, |own, cx| own.fetch(index, cx)))
        });
        sheets.collect()
    }
}

impl Render for Endless {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let told = self.told.at();
        let root = div().absolute().inset_0().overflow_hidden().opacity(told);
        if told <= 0.0 {
            return root;
        }
        root.children(self.slots()).children(self.sheets(window, cx)).child(self.big_key(window, cx))
    }
}
