//! What lies at the upper right of an open tool: the Studio's settings, and what comes next in the Library.

use freshcoat_kit::RGB;
use freshcoat_model::{Detail, picture};
use freshcoat_ui::{ROW_GAP, fg, flowing, leading, mix, panel, picture_edge, r, sans, slider, squeeze, tipped, touch, wire};
use gpui::{
    AnyElement, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window,
    div, prelude::FluentBuilder, px, rgb,
};

use super::{
    Frame,
    foot::{Buttons, Fits},
    library::NEXT,
    studio::Studio,
};
use crate::{HomePage, layout::Side};

const PALETTES: usize = 5;

fn hsla(color: RGB) -> Hsla {
    let [r, g, b] = color.bytes().map(u32::from);
    rgb(r << 16 | g << 8 | b).into()
}

fn place(side: Side) -> Div {
    div().absolute().right(px(side.right)).top(px(side.top)).w(px(side.width)).block_mouse_except_scroll()
}

/// Four colours side by side.
fn chip(colors: [RGB; 4], on: f32, hover: f32, scale: f32) -> impl IntoElement {
    squeeze(scale, move || {
        let last = colors.len() - 1;
        let parts = colors.into_iter().enumerate().map(move |(at, color)| {
            let part = div().flex_1().h_full().bg(hsla(color));
            part.when(at == 0, |el| el.rounded_l(r(9.0))).when(at == last, |el| el.rounded_r(r(9.0)))
        });
        div()
            .relative()
            .w_full()
            .h(r(34.0))
            .flex()
            .children(parts)
            .child(div().absolute().inset_0().rounded(r(9.0)).border_1().border_color(fg().opacity(0.14 + 0.3 * hover)))
            .when(on > 0.0, |el| el.child(div().absolute().inset(px(-4.0)).rounded(px(12.0)).border_2().border_color(fg()).opacity(on)))
    })
}

impl HomePage {
    pub(super) fn studio_panel(&self, frame: &Frame, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let side = frame.stage.panel();
        let own = self.own.clone();
        let paint = flowing("studio-paint", self.tools.studio.paint(), false, window, cx);
        let sliders: Vec<_> = Studio::params()
            .iter()
            .map(|param| {
                let is_whole = param.style == freshcoat_kit::ParamStyle::Whole;
                slider(param.id, self.tools.studio.value(param), param.range.clone())
                    .label(param.title)
                    .paint(paint)
                    .standard(param.standard)
                    .step(if is_whole { 1.0 } else { 0.0 })
                    .format(|value| param.text(value))
                    .on_change({
                        let own = own.clone();
                        move |value, phase, _, cx| _ = own.update(cx, |own, cx| own.pull_slider(param, value, phase, cx))
                    })
            })
            .map(|slider| div().flex_1().child(slider))
            .collect();
        let studio = &self.tools.studio;
        let chips: Vec<_> = (0..PALETTES)
            .map(|index| {
                let is_on = studio.palette == index;
                let (own, now) = touch(("palette", index), is_on, false, window, cx);
                let el = div().id(("palette", index)).flex_1().child(chip(studio.chip(index), now.on, now.hover, now.scale()));
                // The new colours run from under the chip.
                let across = side.width / PALETTES as f32 * (index as f32 + 0.5);
                let at = [(frame.stage.open - side.right - side.width + across) / frame.stage.open, side.top / frame.stage.height + 0.2];
                let el = wire(el, &own, false).on_click(cx.listener(move |own, _, _, cx| own.wear(index, at, cx)));
                if index == 0 { tipped(el, "Its own colours") } else { el }
            })
            .collect();
        let chips = div().flex().gap(px(9.0)).children(chips);
        let sliders = if side.is_flat {
            div().flex().gap(px(ROW_GAP)).children(sliders)
        } else {
            div().flex().flex_col().gap(px(ROW_GAP)).children(sliders)
        };
        let body = div().p(px(Side::PAD)).flex().flex_col().gap(px(11.0)).child(sliders).child(chips);
        place(side).child(panel().strong().radius(18.0).child(body)).into_any_element()
    }

    pub(super) fn studio_buttons(&self, window: &Window, cx: &mut Context<Self>) -> Buttons {
        let has_photo = self.tools.studio.photo.is_some();
        let mut buttons = Buttons::default();
        if has_photo {
            let finishes = freshcoat_ui::button("finishes", "Twelve finishes").quiet();
            let finishes = finishes.on_click(cx.listener(|own, _, _, cx| own.open_finishes(cx)));
            buttons.add(finishes, Fits::words(&["Twelve finishes"]), window);
        }
        // With photos of your own they open in their finishes, and another file can still be chosen there.
        let opens = !has_photo && self.model.read(cx).has_own_photos();
        let label = if opens {
            "Your photos"
        } else if has_photo {
            "Another photo"
        } else {
            "Your photo"
        };
        let photo = freshcoat_ui::button("photo", label).disabled(self.tools.studio.coming.is_some());
        let photo = photo.on_click(cx.listener(move |own, _, _, cx| if opens { own.go_to_photos(cx) } else { own.ask_for_photo(cx) }));
        buttons.add(photo, Fits::words(&[label]), window);
        let open = freshcoat_ui::button("open-studio", "Open the Studio").main();
        buttons.add(open.on_click(cx.listener(|own, _, _, cx| own.open_studio(cx))), Fits::words(&["Open the Studio"]), window);
        buttons
    }

    pub(super) fn next_ones(&self, frame: &Frame, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (side, facts) = (frame.stage.next(), &self.tools.library.facts);
        let is_before = facts.next.is_empty();
        let next: Vec<_> = if is_before { facts.before.iter().map(|(_, next)| next.clone()).collect() } else { facts.next.clone() };
        if next.is_empty() {
            return None;
        }
        let (gap, pad) = (Side::GAP, Side::PAD);
        let wide = (side.width - 2.0 * pad - (NEXT - 1) as f32 * gap) / NEXT as f32;
        let high = (wide * 0.625).round();
        let count = next.len() as f32;
        let whole = count * wide + (count - 1.0) * gap + 2.0 * pad;
        let tiles: Vec<_> = next
            .into_iter()
            .enumerate()
            .map(|(index, next)| {
                let (own, now) = touch(("next", index), false, false, window, cx);
                let look = picture(("next-picture", index), &self.model, next.recipe.clone(), Detail::Small);
                let look = look.aspect(f64::from(wide / high)).radius(10.0).once();
                let press = 1.0 - 0.12 * now.press;
                let look = div().relative().w(px(wide)).h(px(high)).opacity(press).child(look).child(picture_edge(10.0, now.hover * 0.9));
                let words = sans(13.0).font_weight(FontWeight::MEDIUM).text_color(mix(fg().opacity(0.72), fg(), now.hover));
                let words = words.h(px(leading(13.0))).truncate().child(next.time.unwrap_or(next.title.clone()));
                let el = div().id(("next", index)).w(px(wide)).flex().flex_col().gap(px(6.0)).cursor_pointer().child(look).child(words);
                let el = wire(el, &own, false).on_click(cx.listener(move |own, _, _, cx| own.put_next_on(index, cx)));
                tipped(el, format!("{}. Put it on {}", next.title, if is_before { "again" } else { "now" }))
            })
            .collect();
        let row = div().p(px(pad)).pb(px(pad - 3.0)).flex().gap(px(gap)).children(tiles);
        // These don't come next.
        let title = is_before.then(|| {
            let words = sans(13.0).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child("Before");
            words.px(px(pad)).pt(px(pad - 1.0)).mb(px(-3.0))
        });
        Some(place(side).w(px(whole)).child(panel().strong().radius(18.0).children(title).child(row)).into_any_element())
    }
}
