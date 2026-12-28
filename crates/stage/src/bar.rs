//! The round controls at the top right, as high and as round as the way back and the gear.

use std::rc::Rc;

use freshcoat_ui::{Icon, dot, fg, ground, icon, mix, panel, r, sans, squeeze, tipped, touch, wire};
use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

pub(crate) const HEIGHT: f32 = freshcoat_model::PageFrame::BAR.1;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    /// The one thing to do here.
    Main,
    /// It is on the desktop.
    Running,
    /// Only its icon, and the label is the tip.
    More,
}

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub(crate) struct Pill {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    has_menu: bool,
    is_open: bool,
    disabled: bool,
    on_click: Option<OnClick>,
}

pub(crate) fn pill(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: Kind) -> Pill {
    Pill { id: id.into(), label: label.into(), kind, has_menu: false, is_open: false, disabled: false, on_click: None }
}

impl Pill {
    /// It opens a menu, which is there or not.
    pub fn menu(mut self, is_open: bool) -> Self {
        (self.has_menu, self.is_open) = (true, is_open);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Pill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), self.is_open, self.disabled, window, cx);
        let (kind, label, has_menu) = (self.kind, self.label.clone(), self.has_menu);
        let light = fg().opacity(0.94 + 0.06 * now.hover);
        let (fill, ink) = match kind {
            Kind::Main => (light, ground()),
            Kind::Running => (mix(fg().opacity(0.1 * now.hover), light, now.on), mix(fg(), ground(), now.on)),
            Kind::More => (mix(fg().opacity(0.1 * now.hover), light, now.on), mix(fg(), ground(), now.on)),
        };
        let scale = 1.0 - 0.04 * now.press;
        let body = squeeze(scale, move || {
            let inside = div().h(r(HEIGHT)).flex().items_center().justify_center().rounded_full().bg(fill).text_color(ink);
            let words = sans(14.0).text_size(r(14.0)).line_height(r(18.0)).font_weight(FontWeight::MEDIUM).whitespace_nowrap();
            panel().radius(HEIGHT / 2.0 * scale).child(match kind {
                Kind::More => inside.w(r(HEIGHT)).child(icon(Icon::Ellipsis, 18.0)),
                _ => inside
                    .px(r(20.0))
                    .gap(r(9.0))
                    .when(kind == Kind::Running, |el| el.border_1().border_color(fg().opacity(0.16)).child(dot(8.0).size(r(8.0))))
                    .child(words.child(label.clone()))
                    .when(has_menu, |el| el.child(icon(Icon::ChevronDown, 14.0))),
            })
        });
        let el = div().id(self.id).flex_none().occlude().rounded(px(HEIGHT / 2.0)).opacity(now.opacity()).child(body);
        wire(el, &own, self.disabled)
            .when(kind == Kind::More, |el| tipped(el, self.label))
            .when_some(self.on_click.filter(|_| !self.disabled), |el, f| el.on_click(move |event, window, cx| f(event, window, cx)))
    }
}
