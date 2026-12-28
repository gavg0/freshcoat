use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{
    App, Context, Div, ElementId, Entity, HoverListenerMode, Hsla, InteractiveElement, MouseButton, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, canvas,
};

use crate::{
    motion::{FADE, Follow, HOVER, Motion, PRESS},
    sound::{self, Sound},
};

/// So many square points, and a button sounds as deep as they get.
const LARGE: f32 = 9000.0;

/// What something to press remembers between frames.
pub struct Touch {
    pub hover: Follow,
    pub press: Follow,
    pub on: Follow,
    pub off: Follow,
    is_over: bool,
    is_down: bool,
}

/// The state of one frame: how much it is hovered, pressed, on and disabled, each from 0 to 1.
#[derive(Clone, Copy, Debug, Default)]
pub struct Touched {
    pub hover: f32,
    pub press: f32,
    pub on: f32,
    pub off: f32,
}

impl Touched {
    /// What it gives way when it is pressed, for `squeeze`.
    pub fn scale(&self) -> f32 {
        1.0 - 0.03 * self.press
    }
    pub fn opacity(&self) -> f32 {
        1.0 - 0.6 * self.off
    }
}

impl Touch {
    /// The mouse is over it or left it. `wire` says so by itself.
    pub fn point(&mut self, is_over: bool, cx: &mut Context<Self>) {
        self.is_over = is_over;
        cx.notify();
    }

    pub fn hold(&mut self, is_down: bool, cx: &mut Context<Self>) {
        if self.is_down != is_down {
            self.is_down = is_down;
            cx.notify();
        }
    }

    pub fn is_over(&self) -> bool {
        self.is_over
    }

    pub fn is_down(&self) -> bool {
        self.is_down
    }

    fn aim(&mut self, on: f32, disabled: bool) {
        self.is_down &= !disabled;
        // gpui takes the hover away as soon as a mouse that is down moves.
        self.hover.to(f32::from((self.is_over || self.is_down) && !disabled));
        self.press.to(f32::from(self.is_down));
        self.on.to(on);
        self.off.to(f32::from(disabled));
    }
}

/// An id for a part of what `id` names.
pub fn child_id(id: &ElementId, part: impl Into<SharedString>) -> ElementId {
    ElementId::NamedChild(Arc::new(id.clone()), part.into())
}

/// How far `id` is touched in this frame, and what to `wire` its element to. `on` is a bool, or a share from 0 to 1.
pub fn touch(id: impl Into<ElementId>, on: impl Into<f32>, disabled: bool, window: &mut Window, cx: &mut App) -> (Entity<Touch>, Touched) {
    touch_with(id, on, disabled, FADE, window, cx)
}

/// `touch`, with a motion of its own for being switched on and off.
pub fn touch_with(
    id: impl Into<ElementId>,
    on: impl Into<f32>,
    disabled: bool,
    motion: Motion,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<Touch>, Touched) {
    let on = on.into();
    let own = window.use_keyed_state(child_id(&id.into(), "touch"), cx, |_, _| Touch {
        hover: Follow::new(0.0, HOVER),
        press: Follow::new(0.0, PRESS),
        on: Follow::new(on, motion),
        off: Follow::new(f32::from(disabled), FADE),
        is_over: false,
        is_down: false,
    });
    let now = own.update(cx, |own, _| {
        own.aim(on, disabled);
        Touched { hover: own.hover.now(window), press: own.press.now(window), on: own.on.now(window), off: own.off.now(window) }
    });
    (own, now)
}

/// Tells `own` about the mouse over `el`, and lets a press be heard.
pub fn wire(el: Stateful<Div>, own: &Entity<Touch>, disabled: bool) -> Stateful<Div> {
    wire_with(el, own, disabled, |_, _, _| ())
}

/// `wire` for what is no button: a row, a handle, or something with a sound of its own.
pub fn wire_silent(el: Stateful<Div>, own: &Entity<Touch>, disabled: bool) -> Stateful<Div> {
    hovered(pressed(woken(el), own, disabled), own, |_, _, _| ())
}

/// `hovers` hears about the mouse too: gpui takes one hover listener for an element.
pub fn wire_with(
    el: Stateful<Div>,
    own: &Entity<Touch>,
    disabled: bool,
    hovers: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    hovered(wire_press(el, own, disabled), own, hovers)
}

fn hovered(el: Stateful<Div>, own: &Entity<Touch>, hovers: impl Fn(bool, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    let own = own.clone();
    // Otherwise any key takes the mouse off it until it moves again.
    el.hover_listener_mode(HoverListenerMode::InputModalityIndependent).on_hover(move |on, window, cx| {
        own.update(cx, |own, cx| own.point(*on, cx));
        hovers(*on, window, cx);
    })
}

/// Only presses, for what listens to the pointer itself and calls `Touch::point`.
pub fn wire_press(el: Stateful<Div>, own: &Entity<Touch>, disabled: bool) -> Stateful<Div> {
    let el = pressed(el, own, disabled);
    if disabled { el } else { heard(el) }
}

fn pressed(el: Stateful<Div>, own: &Entity<Touch>, disabled: bool) -> Stateful<Div> {
    let hold = |is_down: bool| {
        let own = own.clone();
        move |cx: &mut App| own.update(cx, |own, cx| own.hold(is_down, cx))
    };
    let (down, up, out) = (hold(!disabled), hold(false), hold(false));
    el.on_mouse_down(MouseButton::Left, move |_, _, cx| down(cx))
        .on_mouse_up(MouseButton::Left, move |_, _, cx| up(cx))
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| out(cx))
}

/// Once the mouse is there, somebody may be about to press.
fn woken(el: Stateful<Div>) -> Stateful<Div> {
    el.on_mouse_move(|_, _, cx| sound::wake(cx))
}

/// A finger on it clicks, and once more when it lets go. The larger it is, the deeper.
pub fn heard(el: Stateful<Div>) -> Stateful<Div> {
    let size = Rc::new(Cell::new(0.0));
    let own_size = size.clone();
    let measure = canvas(
        move |place, _, _| own_size.set((f32::from(place.size.width) * f32::from(place.size.height) / LARGE).min(1.0)),
        |_, (), _, _| (),
    );
    woken(el)
        .child(measure.absolute().inset_0())
        .on_mouse_down(MouseButton::Left, move |_, _, cx| _ = sound::play(Sound::Press(size.get()), cx))
        .on_mouse_up(MouseButton::Left, |_, _, cx| sound::release(cx))
        .on_mouse_up_out(MouseButton::Left, |_, _, cx| sound::release(cx))
}

/// One colour laid over another, as one colour.
pub fn over(top: Hsla, bottom: Hsla) -> Hsla {
    let (t, b) = (top.to_rgb(), bottom.to_rgb());
    let a = t.a + b.a * (1.0 - t.a);
    if a <= 0.0 {
        return gpui::transparent_black();
    }
    let at = |t_: f32, b_: f32| (t_ * t.a + b_ * b.a * (1.0 - t.a)) / a;
    gpui::Rgba { r: at(t.r, b.r), g: at(t.g, b.g), b: at(t.b, b.b), a }.into()
}
