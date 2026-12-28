use std::{ops::RangeInclusive, rc::Rc, time::Duration};

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement, RenderOnce, Styled, Task, Window, div,
    prelude::FluentBuilder, px,
};

use super::{child_id, over, r, squeeze, touch, wire};
use crate::{
    icons::{Icon, icon},
    motion::{Follow, SNAPPY},
    poster::{BASELINE, CAPITAL, HEIGHT, WIDTH, poster, poster_width},
    theme::{fg, ground},
};

/// How long it is held before it goes on, and how long each step takes from then on.
const WAIT: Duration = Duration::from_millis(420);
const AGAIN: Duration = Duration::from_millis(110);

type OnStep = Rc<dyn Fn(&mut Window, &mut App)>;
type OnChange = Rc<dyn Fn(f32, &mut Window, &mut App)>;
type Format = Rc<dyn Fn(f32) -> String>;
type Next = Rc<dyn Fn(f32, f32) -> f32>;

/// A value in poster type between a minus and a plus. Held down they go on.
#[derive(IntoElement)]
pub struct Stepper {
    id: ElementId,
    value: f32,
    range: RangeInclusive<f32>,
    size: f32,
    next: Next,
    format: Format,
    disabled: bool,
    on_change: Option<OnChange>,
}

pub fn stepper(id: impl Into<ElementId>, value: f32, range: RangeInclusive<f32>) -> Stepper {
    Stepper {
        id: id.into(),
        value,
        range,
        size: 34.0,
        next: Rc::new(|value, way| value + way),
        format: Rc::new(|value| format!("{value:.0}")),
        disabled: false,
        on_change: None,
    }
}

impl Stepper {
    pub fn step(mut self, step: f32) -> Self {
        self.next = Rc::new(move |value, way| value + way * step);
        self
    }
    /// Steps that aren't even: what comes after `value`, for a way of 1 or -1.
    pub fn next(mut self, f: impl Fn(f32, f32) -> f32 + 'static) -> Self {
        self.next = Rc::new(f);
        self
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
    pub fn format(mut self, f: impl Fn(f32) -> String + 'static) -> Self {
        self.format = Rc::new(f);
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn on_change(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Stepper {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let text = (self.format)(self.value);
        let wide = poster_width(&text, self.size, WIDTH);
        let room = window.use_keyed_state(child_id(&self.id, "room"), cx, |_, _| Follow::new(wide, SNAPPY)).update(cx, |room, _| {
            room.to(wide);
            room.now(window)
        });
        let side = |way: f32| {
            let next = (self.next)(self.value, way).clamp(*self.range.start(), *self.range.end());
            let f = self.on_change.clone();
            let (id, symbol) = if way < 0.0 { ("less", Icon::Minus) } else { ("more", Icon::Plus) };
            step(id, symbol, self.disabled || next == self.value, move |window, cx| {
                if let Some(f) = &f {
                    f(next, window, cx);
                }
            })
        };
        let (less, more) = (side(-1.0), side(1.0));
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(18.0))
            .child(less)
            .child(
                div()
                    .w(px(room))
                    .flex()
                    .justify_center()
                    .opacity(if self.disabled { 0.4 } else { 1.0 })
                    // The capitals stand in the middle of the buttons, not the box with its room for descenders.
                    .pt(px(self.size * (HEIGHT - 2.0 * BASELINE + CAPITAL)))
                    .child(poster(text, self.size, WIDTH)),
            )
            .child(more)
    }
}

/// A round glass button that acts as soon as it is pressed and goes on while it is held.
#[derive(IntoElement)]
pub struct Step {
    id: ElementId,
    icon: Icon,
    size: f32,
    disabled: bool,
    on_step: OnStep,
}

pub fn step(id: impl Into<ElementId>, icon: Icon, disabled: bool, on_step: impl Fn(&mut Window, &mut App) + 'static) -> Step {
    Step { id: id.into(), icon, size: 32.0, disabled, on_step: Rc::new(on_step) }
}

impl Step {
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

struct Held {
    /// What a step does as of the last frame: the value has moved on since the press.
    on_step: OnStep,
    going: Option<Task<()>>,
}

impl RenderOnce for Step {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), false, self.disabled, window, cx);
        let on_step = self.on_step;
        let held = window.use_keyed_state(child_id(&self.id, "held"), cx, |_, _| Held { on_step: on_step.clone(), going: None });
        held.update(cx, |held, _| {
            held.on_step = on_step;
            if self.disabled {
                held.going = None;
            }
        });
        let (symbol, size) = (self.icon, self.size);
        let body = squeeze(1.0 - 0.05 * now.press, move || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(r(size))
                .rounded(r(size / 2.0))
                .border_1()
                .border_color(fg().opacity(0.16 + 0.1 * now.hover))
                .bg(over(fg().opacity(0.04 + 0.09 * now.hover), ground().opacity(0.62)))
                .child(icon(symbol, 16.0).text_color(fg()))
        });
        let el = div().id(self.id).flex_none().opacity(now.opacity()).child(body);
        let (up, out) = (held.clone(), held.clone());
        wire(el, &own, self.disabled)
            .when(!self.disabled, |el| {
                el.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    // In a row that fades it is drawn several times, and each of them hears the press.
                    if held.read(cx).going.is_some() {
                        return;
                    }
                    let on_step = held.read(cx).on_step.clone();
                    on_step(window, cx);
                    let weak = held.downgrade();
                    let going = window.spawn(cx, async move |cx| {
                        cx.background_executor().timer(WAIT).await;
                        while let Ok(on_step) = weak.read_with(cx, |held, _| held.on_step.clone()) {
                            if cx.update(|window, cx| on_step(window, cx)).is_err() {
                                return;
                            }
                            cx.background_executor().timer(AGAIN).await;
                        }
                    });
                    held.update(cx, |held, _| held.going = Some(going));
                })
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| up.update(cx, |held, _| held.going = None))
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| out.update(cx, |held, _| held.going = None))
    }
}
