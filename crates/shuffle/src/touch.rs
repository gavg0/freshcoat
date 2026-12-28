//! Things to press that no control of `freshcoat-ui` is: chips with colours in them, a button that says what it did, words.

use std::rc::Rc;

use freshcoat_ui::{fg, ground, look, mix, over, r, squeeze, tipped, touch, wire};
use gpui::{
    AnyElement, App, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

/// The height of everything in the dock.
pub const ROW: f32 = 46.0;

pub type OnClick = Rc<dyn Fn(&mut Window, &mut App)>;
type Fill = Rc<dyn Fn(Hsla, f32) -> AnyElement>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Main,
    Glass,
    /// Lies in the dock.
    Chip,
}

/// A button that is filled by whoever makes it. What is in it gives its sizes in `r`, so it can be squeezed.
#[derive(IntoElement)]
pub struct Plate {
    id: ElementId,
    kind: Kind,
    height: f32,
    pad: f32,
    on: bool,
    rests: bool,
    is_still: bool,
    width: Option<f32>,
    tip: Option<SharedString>,
    fill: Fill,
    on_click: Option<OnClick>,
}

/// `fill` gets the colour to write in and how much the button is on.
pub fn plate<E: IntoElement>(id: impl Into<ElementId>, fill: impl Fn(Hsla, f32) -> E + 'static) -> Plate {
    Plate {
        id: id.into(),
        kind: Kind::Glass,
        height: look::BUTTON,
        pad: 16.0,
        on: false,
        rests: false,
        is_still: false,
        width: None,
        tip: None,
        fill: Rc::new(move |ink, on| fill(ink, on).into_any_element()),
        on_click: None,
    }
}

impl Plate {
    pub fn main(mut self) -> Self {
        self.kind = Kind::Main;
        self
    }
    pub fn chip(mut self, tight: bool) -> Self {
        (self.kind, self.height, self.pad) = (Kind::Chip, ROW, if tight { 10.0 } else { 13.0 });
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
    pub fn pad(mut self, pad: f32) -> Self {
        self.pad = pad;
        self
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    /// It has done what it is there for: `on` takes its colour from it instead of giving it one.
    pub fn rests(mut self) -> Self {
        self.rests = true;
        self
    }
    /// It doesn't answer the pointer.
    pub fn still(mut self, is_still: bool) -> Self {
        self.is_still = is_still;
        self
    }
    /// As wide as this in points, and what has no room in it is cut.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Plate {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), self.on, self.is_still, window, cx);
        let quiet = over(fg().opacity(0.02 + 0.07 * now.hover), ground().opacity(0.62));
        let (fill, line, ink) = match self.kind {
            Kind::Main if self.rests => (
                mix(fg().opacity(0.94 + 0.06 * now.hover), quiet, now.on),
                mix(ground().opacity(0.45), fg().opacity(0.12 + 0.1 * now.hover), now.on),
                mix(ground(), fg().opacity(0.86 + 0.14 * now.hover), now.on),
            ),
            Kind::Glass if self.rests => {
                let rest = over(fg().opacity(0.04 + 0.09 * now.hover), ground().opacity(0.62));
                (mix(rest, quiet, now.on), fg().opacity(0.16 - 0.04 * now.on + 0.1 * now.hover), fg().opacity(1.0 - 0.14 * now.on))
            }
            // The edge keeps it apart from a picture as light as itself.
            Kind::Main => (fg().opacity(0.94 + 0.06 * now.hover), ground().opacity(0.45), ground()),
            Kind::Glass => {
                let rest = over(fg().opacity(0.04 + 0.09 * now.hover), ground().opacity(0.62));
                let on = fg().opacity(0.94 + 0.06 * now.hover);
                (mix(rest, on, now.on), fg().opacity(0.16 + 0.1 * now.hover), mix(fg(), ground(), now.on))
            }
            Kind::Chip => {
                let rest = 0.08 + 0.06 * now.hover;
                (fg().opacity(rest + (0.2 - rest) * now.on), gpui::transparent_black(), fg())
            }
        };
        let (height, pad, width, content) = (self.height, self.pad, self.width, self.fill);
        let body = squeeze(now.scale(), move || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .h(r(height))
                .px(r(pad))
                .when_some(width, |el, width| el.w(r(width)).overflow_hidden())
                .rounded(r(look::RADIUS))
                .border_1()
                .border_color(line)
                .bg(fill)
                .text_color(ink)
                .font_weight(FontWeight::MEDIUM)
                .text_size(r(14.0))
                .line_height(r(18.0))
                .whitespace_nowrap()
                .child(content(ink, now.on))
        });
        let el = div().id(self.id).flex_none().rounded(px(look::RADIUS)).child(body);
        wire(el, &own, self.is_still).when_some(self.tip, tipped).when_some(self.on_click, |el, f| {
            el.on_click(move |_, window, cx| {
                cx.stop_propagation();
                f(window, cx);
            })
        })
    }
}

/// Words that brighten under the pointer.
#[derive(IntoElement)]
pub struct Words {
    id: ElementId,
    rest: f32,
    height: f32,
    child: AnyElement,
    on_click: OnClick,
}

pub fn words(id: impl Into<ElementId>, rest: f32, child: impl IntoElement, on_click: impl Fn(&mut Window, &mut App) + 'static) -> Words {
    Words { id: id.into(), rest, height: ROW, child: child.into_any_element(), on_click: Rc::new(on_click) }
}

impl RenderOnce for Words {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), false, false, window, cx);
        let seen = self.rest + (1.0 - self.rest) * now.hover;
        let f = self.on_click;
        let el = div().id(self.id).flex().flex_none().items_center().h(px(self.height)).opacity(seen * (1.0 - 0.3 * now.press));
        wire(el.child(self.child), &own, false).on_click(move |_, window, cx| f(window, cx))
    }
}
