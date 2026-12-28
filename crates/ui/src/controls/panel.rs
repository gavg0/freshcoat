use gpui::{
    AnyElement, App, BoxShadow, Div, FontWeight, IntoElement, ParentElement, Refineable, RenderOnce, SharedString, StyleRefinement, Styled,
    Window, canvas, div, point, prelude::FluentBuilder, px,
};

use super::r;
use crate::theme::{fg, ground, hot, leading, look, mono, sans, text};

/// SwiftUI's `shadow(radius:y:)` in the ground's colour. `radius` is the blur's deviation, there and in gpui's shader.
pub fn shadow(radius: f32, y: f32, alpha: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        offset: point(px(0.0), px(y)),
        blur_radius: px(radius),
        spread_radius: px(0.0),
        color: ground().opacity(alpha),
        inset: false,
    }]
}

/// What is on right now has a red dot, with a dark edge so it is seen on a red picture too.
pub fn dot(size: f32) -> Div {
    div().flex_none().size(px(size)).rounded_full().bg(hot()).shadow(shadow(size * 0.7, 0.0, 0.5))
}

/// A flat, translucent sheet with a hairline. It has no padding of its own; whoever fills it gives the same on every side.
#[derive(IntoElement)]
pub struct Panel {
    style: StyleRefinement,
    children: Vec<AnyElement>,
    radius: f32,
    fill: f32,
}

pub fn panel() -> Panel {
    Panel { style: StyleRefinement::default(), children: Vec::new(), radius: look::PANEL_RADIUS, fill: 0.74 }
}

impl Panel {
    /// Denser, for text that has to be read over a loud picture.
    pub fn strong(mut self) -> Self {
        self.fill = 0.86;
        self
    }
    /// As good as closed: the panels of the studio.
    pub fn studio(mut self) -> Self {
        self.fill = 0.947;
        self
    }
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
}

impl Styled for Panel {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Panel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Panel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let radius = px(self.radius);
        let mut el = div()
            .relative()
            .rounded(radius)
            .bg(ground().opacity(self.fill))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| window.paint_drop_shadows_outside(bounds, radius.into(), &shadow(18.0, 8.0, 0.4)),
                )
                .absolute()
                .inset_0(),
            )
            .children(self.children)
            // Over what is inside, as a line that belongs to the edge.
            .child(div().absolute().inset_0().rounded(radius).border_1().border_color(fg().opacity(0.12)));
        el.style().refine(&self.style);
        el
    }
}

/// A hairline between two parts of a panel.
pub fn divider() -> Div {
    div().flex_none().w_full().h(px(1.0)).bg(fg().opacity(0.12))
}

pub fn panel_title(title: impl Into<SharedString>) -> Div {
    sans(text::LABEL).font_weight(FontWeight::SEMIBOLD).child(title.into())
}

/// The edge of a picture: a hairline, and a ring around it while it is chosen. Goes into the picture's own box, which has
/// to be `relative` and must not clip. `chosen` runs from 0 to 1.
pub fn picture_edge(radius: f32, chosen: f32) -> Div {
    div()
        .absolute()
        .inset_0()
        .child(div().absolute().inset_0().rounded(px(radius)).border_1().border_color(fg().opacity(0.1)))
        .when(chosen > 0.0, |el| {
            el.child(div().absolute().inset(px(-4.0)).rounded(px(radius + 3.0)).border_2().border_color(fg()).opacity(chosen.min(1.0)))
        })
}

/// The height of a key.
pub(crate) const CAP: f32 = 21.0;

/// A key that does what stands beside it.
#[derive(IntoElement)]
pub struct KeyCap {
    key: SharedString,
    light: bool,
}

pub fn key_cap(key: impl Into<SharedString>) -> KeyCap {
    KeyCap { key: key.into(), light: false }
}

impl KeyCap {
    pub const HIGH: f32 = CAP;

    /// On an off-white button.
    pub fn on_light(mut self) -> Self {
        self.light = true;
        self
    }
}

impl RenderOnce for KeyCap {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let ink = if self.light { ground() } else { fg() };
        mono(text::META)
            .text_size(r(text::META))
            .line_height(r(leading(text::META)))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(r(CAP))
            .min_w(r(CAP))
            .px(r(6.0))
            .rounded(r(5.0))
            .bg(ink.opacity(0.13))
            .text_color(ink.opacity(0.8))
            .child(self.key)
    }
}
