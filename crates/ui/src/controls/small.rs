use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
    div, prelude::FluentBuilder, px,
};

use super::{child_id, tipped, touch, wire};
use crate::{
    motion::{Follow, Motion, lerp},
    theme::{fg, ground, mix},
};

type OnToggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    on: bool,
    disabled: bool,
    in_vain: bool,
    tip: Option<SharedString>,
    on_change: Option<OnToggle>,
}

pub fn toggle(id: impl Into<ElementId>, on: bool) -> Toggle {
    Toggle { id: id.into(), on, disabled: false, in_vain: false, tip: None, on_change: None }
}

impl Toggle {
    /// It is on, and what it stands for doesn't happen: it no longer shines.
    pub fn in_vain(mut self, in_vain: bool) -> Self {
        self.in_vain = in_vain;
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
    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), self.on, self.disabled, window, cx);
        let on = self.on;
        let slide = window
            .use_keyed_state(child_id(&self.id, "slide"), cx, |_, _| Follow::new(f32::from(on), Motion::EaseOut(0.18)))
            .update(cx, |slide, _| {
                slide.to(f32::from(on));
                slide.now(window)
            });
        let vain = window
            .use_keyed_state(child_id(&self.id, "vain"), cx, |_, _| Follow::new(f32::from(self.in_vain), Motion::EaseOut(0.25)))
            .update(cx, |vain, _| {
                vain.to(f32::from(self.in_vain));
                vain.now(window)
            });
        // Pressed, the knob reaches a little towards where it will go.
        let knob = 20.0 + 3.0 * now.press;
        let left = lerp(3.0, 42.0 - 3.0 - knob, slide);
        let ground_color = mix(fg().opacity(0.18 + 0.07 * now.hover), fg().opacity(lerp(0.92, 0.42, vain) + 0.08 * now.hover), slide);
        let el = div()
            .id(self.id)
            .relative()
            .flex_none()
            .w(px(42.0))
            .h(px(26.0))
            .rounded(px(13.0))
            .opacity(now.opacity())
            .bg(ground_color)
            .child(div().absolute().top(px(3.0)).left(px(left)).w(px(knob)).h(px(20.0)).rounded(px(10.0)).bg(mix(fg(), ground(), slide)));
        wire(el, &own, self.disabled)
            .when_some(self.tip, tipped)
            .when_some(self.on_change.filter(|_| !self.disabled), |el, f| el.on_click(move |_, window, cx| f(!on, window, cx)))
    }
}
