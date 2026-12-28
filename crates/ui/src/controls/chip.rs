use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Transformation, Window, div, prelude::FluentBuilder, px, radians,
};

use super::{r, squeeze, tipped, touch, wire};
use crate::{
    icons::{Icon, icon},
    motion::{Follow, SNAPPY},
    theme::{MONO, SANS, fg, ground, look, mix},
};

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A choice in a row of them: "Ground: Glass" of the shuffle, a tab of the studio's tray.
#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    value: Option<SharedString>,
    icon: Option<Icon>,
    count: Option<usize>,
    open: Option<bool>,
    on: bool,
    bright: bool,
    tall: bool,
    disabled: bool,
    tip: Option<SharedString>,
    on_click: Option<OnClick>,
}

pub fn chip(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Chip {
    Chip {
        id: id.into(),
        label: label.into(),
        value: None,
        icon: None,
        count: None,
        open: None,
        on: false,
        bright: false,
        tall: false,
        disabled: false,
        tip: None,
        on_click: None,
    }
}

impl Chip {
    /// What is chosen, behind what is chosen from.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }
    /// It opens something: an arrow that turns with it.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    /// Off-white while it is on.
    pub fn bright(mut self) -> Self {
        self.bright = true;
        self
    }
    /// 46 points high, for a dock at the foot of the window.
    pub fn tall(mut self) -> Self {
        self.tall = true;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = self.open.unwrap_or_default();
        let (own, now) = touch(self.id.clone(), self.on || open, self.disabled, window, cx);
        let turn = window.use_keyed_state(ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "turn".into()), cx, |_, _| {
            Follow::new(f32::from(open), SNAPPY)
        });
        let turn = turn.update(cx, |turn, _| {
            turn.to(f32::from(open));
            turn.now(window)
        });
        let (height, radius, pad, size) = if self.tall { (46.0, look::RADIUS, 13.0, 14.0) } else { (32.0, look::STRIP_RADIUS, 11.0, 13.0) };
        let still = if self.tall { 0.08 } else { 0.0 };
        let rest = fg().opacity(still + 0.06 * now.hover + if self.tall { 0.0 } else { 0.02 * now.hover });
        let (fill, ink) = if self.bright {
            (mix(rest, fg().opacity(0.94 + 0.06 * now.hover), now.on), mix(fg(), ground(), now.on))
        } else {
            (mix(rest, fg().opacity(0.2), now.on), fg())
        };
        let quiet = if self.value.is_some() {
            0.62
        } else if self.tall {
            1.0
        } else {
            0.8 + 0.2 * now.on.max(now.hover)
        };
        let (label, value, symbol, count, has_arrow) = (self.label, self.value, self.icon, self.count, self.open.is_some());
        let body = squeeze(now.scale(), move || {
            div()
                .flex()
                .items_center()
                .gap(r(7.0))
                .h(r(height))
                .px(r(pad))
                .rounded(r(radius))
                .bg(fill)
                .text_color(ink)
                .font_family(SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(r(size))
                .line_height(r(18.0))
                .whitespace_nowrap()
                .children(symbol.map(|name| icon(name, 16.0).text_color(ink)))
                .when(!label.is_empty(), |el| el.child(div().text_color(ink.opacity(quiet)).child(label.clone())))
                .children(value.clone().map(|value| div().font_weight(FontWeight::SEMIBOLD).child(value)))
                .children(
                    count.map(|count| div().font_family(MONO).text_size(r(12.0)).text_color(ink.opacity(0.6)).child(count.to_string())),
                )
                .when(has_arrow, |el| {
                    let turned = Transformation::rotate(radians(turn * std::f32::consts::PI));
                    el.child(icon(Icon::ChevronDown, 13.0).text_color(ink.opacity(0.8)).with_transformation(turned))
                })
        });
        let el = div().id(self.id).flex_none().opacity(now.opacity()).child(body);
        wire(el, &own, self.disabled)
            .when_some(self.tip, tipped)
            .when_some(self.on_click.filter(|_| !self.disabled), |el, f| el.on_click(move |event, window, cx| f(event, window, cx)))
    }
}

/// A colour to pick: a ring while it is chosen.
#[derive(IntoElement)]
pub struct Swatch {
    id: ElementId,
    color: Hsla,
    on: bool,
    dot: Option<f32>,
    width: Option<f32>,
    disabled: bool,
    tip: Option<SharedString>,
    on_click: Option<OnClick>,
}

pub fn swatch(id: impl Into<ElementId>, color: impl Into<Hsla>) -> Swatch {
    Swatch { id: id.into(), color: color.into(), on: false, dot: None, width: Some(34.0), disabled: false, tip: None, on_click: None }
}

impl Swatch {
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    /// Round and that big, for an accent.
    pub fn dot(mut self, size: f32) -> Self {
        self.dot = Some(size);
        self
    }
    /// Shares a row evenly with the others.
    pub fn wide(mut self) -> Self {
        self.width = None;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Swatch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), self.on, self.disabled, window, cx);
        let (height, radius, out) = self.dot.map_or((28.0, 8.0, 4.0), |size| (size, size / 2.0, 4.0));
        let color = self.color;
        let body = squeeze(1.0 - 0.06 * now.press, move || {
            div()
                .relative()
                .h(r(height))
                .w_full()
                .rounded(r(radius))
                .bg(color)
                .border_1()
                .border_color(fg().opacity(0.16 + 0.39 * now.hover))
                .when(now.on > 0.0, |el| {
                    // Its middle is that of the box inside the hairline.
                    el.child(div().absolute().inset(r(-out - 1.0)).rounded(r(radius + out)).border_2().border_color(fg()).opacity(now.on))
                })
        });
        let el = div()
            .id(self.id)
            .opacity(now.opacity())
            .map(|el| match (self.dot, self.width) {
                (Some(size), _) => el.flex_none().w(px(size)),
                (None, Some(width)) => el.flex_none().w(px(width)),
                (None, None) => el.flex_1().min_w_0(),
            })
            .child(body);
        wire(el, &own, self.disabled)
            .when_some(self.tip, tipped)
            .when_some(self.on_click.filter(|_| !self.disabled), |el, f| el.on_click(move |event, window, cx| f(event, window, cx)))
    }
}
