use freshcoat_ui::{Icon, SANS, fg, ground, icon, key_cap, look, over, r, squeeze, touch, wire};
use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::cross::{From, cross, mono_width, width_of};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A button's words, with the key that does the same or a sign before them.
#[derive(Clone, PartialEq)]
pub struct Words {
    pub text: SharedString,
    pub key: Option<&'static str>,
    pub sign: Option<Icon>,
}

impl Words {
    pub fn key(text: impl Into<SharedString>, key: &'static str) -> Self {
        Self { text: text.into(), key: Some(key), sign: None }
    }

    pub fn width(&self, window: &Window) -> f32 {
        let cap = self.key.map_or(4.0, |key| 8.0 + (mono_width(key, 12.0, window) + 12.0).max(21.0));
        let sign = self.sign.map_or(0.0, |_| 23.0);
        width_of(&self.text, 14.0, FontWeight::MEDIUM, window) + cap + sign + 28.0
    }
}

/// Looks like `freshcoat_ui::button`. Its width is given, so that it can glide while its words fade over into others.
#[derive(IntoElement)]
pub struct KeyButton {
    pub id: &'static str,
    pub words: Words,
    pub width: f32,
    pub is_main: bool,
    pub on_click: OnClick,
}

impl RenderOnce for KeyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id, false, false, window, cx);
        let (hover, press) = (now.hover, now.press);
        let is_main = self.is_main;
        let (fill, line, ink) = if is_main {
            (fg().opacity(0.94 + 0.06 * hover), fg().opacity(0.0), ground())
        } else {
            (over(fg().opacity(0.04 + 0.09 * hover), ground().opacity(0.62)), fg().opacity(0.16 + 0.1 * hover), fg())
        };
        let width = self.width;
        let plate = squeeze(now.scale(), move || {
            div().w(r(width)).h(r(look::BUTTON)).rounded(r(look::RADIUS)).border_1().border_color(line).bg(fill)
        });
        let words = |words: &Words| {
            let cap = words.key.map(|key| if is_main { key_cap(key).on_light() } else { key_cap(key) });
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .whitespace_nowrap()
                .children(words.sign.map(|sign| icon(sign, 15.0).flex_none().text_color(ink)))
                .child(words.text.clone())
                .children(cap)
        };
        let words = cross(ElementId::from(self.id), self.words, From::Left, words, window, cx);
        let label = div()
            .absolute()
            .inset_0()
            .pl(px(16.0))
            .flex()
            .items_center()
            .overflow_hidden()
            .font_family(SANS)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(14.0))
            .line_height(px(18.0))
            .text_color(ink)
            .child(words);
        let el = div().id(self.id).relative().flex_none().w(px(width)).h(px(look::BUTTON)).rounded(px(look::RADIUS));
        let on_click = self.on_click;
        wire(el.opacity(1.0 - 0.12 * press).child(plate).child(label), &own, false)
            .on_click(move |event, window, cx| on_click(event, window, cx))
    }
}
