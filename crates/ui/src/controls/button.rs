use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::{key_cap, over, panel::CAP, r, squeeze, tipped, touch, wire};
use crate::{
    icons::{Icon, icon},
    theme::{SANS, fg, ground, look, mix},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Off-white: the one thing to do here.
    Main,
    Glass,
    /// Only what it says, until the mouse is over it.
    Quiet,
}

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    small: bool,
    tall: bool,
    on: bool,
    icon: Option<Icon>,
    icon_after: Option<Icon>,
    key: Option<SharedString>,
    icon_only: bool,
    disabled: bool,
    wide: bool,
    tip: Option<SharedString>,
    on_click: Option<OnClick>,
}

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button {
        id: id.into(),
        label: label.into(),
        kind: Kind::Glass,
        small: false,
        tall: false,
        on: false,
        icon: None,
        icon_after: None,
        key: None,
        icon_only: false,
        disabled: false,
        wide: false,
        tip: None,
        on_click: None,
    }
}

impl Button {
    pub fn main(mut self) -> Self {
        self.kind = Kind::Main;
        self
    }
    pub fn quiet(mut self) -> Self {
        self.kind = Kind::Quiet;
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    /// For the few on a large picture.
    pub fn tall(mut self) -> Self {
        self.tall = true;
        self
    }
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// Behind the label.
    pub fn icon_after(mut self, icon: Icon) -> Self {
        self.icon_after = Some(icon);
        self
    }
    /// The key that does the same, as a cap behind the label: "esc", "return".
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }
    /// Square, and the label becomes the tip.
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }
    /// Lit, for a button that stands for something switched on.
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    /// As wide as the room it is in.
    pub fn wide(mut self) -> Self {
        self.wide = true;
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

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), self.on || self.kind == Kind::Main, self.disabled, window, cx);
        let (rest, rest_line) = match self.kind {
            Kind::Quiet => (fg().opacity(0.13 * now.hover), fg().opacity(0.0)),
            _ => (over(fg().opacity(0.04 + 0.09 * now.hover), ground().opacity(0.62)), fg().opacity(0.16 + 0.1 * now.hover)),
        };
        let fill = mix(rest, fg().opacity(0.94 + 0.06 * now.hover), now.on);
        let line = mix(rest_line, fg().opacity(0.0), now.on);
        let ink = mix(fg(), ground(), now.on);

        let (height, radius, size) = match (self.small, self.tall) {
            (true, _) => (look::SMALL_BUTTON, look::STRIP_RADIUS, 13.0),
            (_, true) => (look::TALL_BUTTON, look::TALL_RADIUS, 16.0),
            _ => (look::BUTTON, look::RADIUS, 14.0),
        };
        let pad = if self.kind == Kind::Quiet {
            8.0
        } else if self.small {
            12.0
        } else if self.tall {
            19.0
        } else {
            16.0
        };
        // As far from the edge at the side as above and below.
        let key = self.key.filter(|_| !self.icon_only);
        let pad_end = if key.is_some() { (height - CAP) / 2.0 } else { pad };
        let is_light = now.on > 0.5;
        let (label, before, after, icon_only, wide) = (self.label.clone(), self.icon, self.icon_after, self.icon_only, self.wide);
        let body = squeeze(now.scale(), move || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(r(7.0))
                .h(r(height))
                .when(icon_only, |el| el.w(r(height)))
                .when(!icon_only, |el| el.pl(r(pad)).pr(r(pad_end)))
                .when(wide, |el| el.w_full())
                .rounded(r(radius))
                .border_1()
                .border_color(line)
                .bg(fill)
                .text_color(ink)
                .font_family(SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(r(size))
                .line_height(r(18.0))
                .whitespace_nowrap()
                .children(before.map(|name| icon(name, 16.0).text_color(ink)))
                .when(!icon_only, |el| el.child(label.clone()))
                .children(after.map(|name| icon(name, 15.0).text_color(ink)))
                .children(key.clone().map(|key| {
                    let cap = key_cap(key);
                    div().ml(r(2.0)).child(if is_light { cap.on_light() } else { cap })
                }))
        });
        let tip = self.tip.or(self.icon_only.then_some(self.label).filter(|label| !label.is_empty()));
        let el = div().id(self.id).flex_none().opacity(now.opacity()).rounded(px(radius)).when(self.wide, |el| el.w_full()).child(body);
        wire(el, &own, self.disabled)
            .when_some(tip, tipped)
            .when_some(self.on_click.filter(|_| !self.disabled), |el, f| el.on_click(move |event, window, cx| f(event, window, cx)))
    }
}
