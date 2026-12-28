use std::array::from_fn;

use gpui::{App, ElementId, Rgba, Window};

use crate::{
    motion::{Follow, Motion},
    theme::fg,
};

/// Other colours come in like this.
const FLOW: Motion = Motion::Ease(0.45);
/// How light each part is at least and at most, from the left to the right end. Above 0.135 the words on it get hard to read.
const DARK: [f32; 2] = [0.02, 0.045];
const MIDDLE: [f32; 2] = [0.045, 0.085];
const LIGHT: [f32; 2] = [0.08, 0.11];
const EDGE: [f32; 2] = [0.42, 1.0];
/// What the mouse adds to it.
const GLOW: f32 = 0.2;

/// What a slider fills with: colours of a picture, from dark to light, held so dark that light words read on all of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub(crate) dark: Rgba,
    pub(crate) middle: Rgba,
    pub(crate) light: Rgba,
    /// The line where it ends.
    pub(crate) edge: Rgba,
}

impl Paint {
    /// From three colours of a picture: where it begins, what it goes through, and its bright end.
    pub fn new(colors: [impl Into<Rgba>; 3]) -> Self {
        let [first, second, third] = colors.map(Into::into);
        Self {
            dark: held(first, DARK),
            middle: held(second, MIDDLE),
            light: held(part(held(second, LIGHT), held(third, LIGHT), 0.5), LIGHT),
            edge: held(third, EDGE),
        }
    }

    /// Without a picture.
    pub fn quiet() -> Self {
        let grey = fg().to_rgb();
        Self { edge: part(gpui::black().to_rgb(), grey, 0.8), ..Self::new([grey; 3]) }
    }

    /// `self` at 0, `to` at 1.
    pub fn mix(&self, to: &Self, t: f32) -> Self {
        Self {
            dark: part(self.dark, to.dark, t),
            middle: part(self.middle, to.middle, t),
            light: part(self.light, to.light, t),
            edge: part(self.edge, to.edge, t),
        }
    }

    /// Under the mouse.
    pub(crate) fn lit(&self, much: f32) -> Self {
        let more = |color: Rgba| from_linear(linear(color).map(|part| part * (1.0 + GLOW * much)));
        Self { dark: more(self.dark), middle: more(self.middle), light: more(self.light), edge: self.edge }
    }
}

/// What the sliders of a page fill with, on its way to `to` when the picture gets other colours. `at_once`: a hand is pulling
/// at a colour.
pub fn flowing(id: impl Into<ElementId>, to: Paint, at_once: bool, window: &mut Window, cx: &mut App) -> Paint {
    let own = window.use_keyed_state(id, cx, |_, _| (to, to, Follow::new(1.0, FLOW)));
    own.update(cx, |(from, target, way), _| {
        if at_once {
            (*from, *target) = (to, to);
            way.snap(1.0);
        } else if *target != to {
            *from = from.mix(target, way.at());
            *target = to;
            way.snap(0.0);
            way.to(1.0);
        }
        from.mix(target, way.now(window))
    })
}

fn linear(color: Rgba) -> [f32; 3] {
    [color.r, color.g, color.b].map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) })
}

fn from_linear(color: [f32; 3]) -> Rgba {
    let [r, g, b] = color.map(|v| v.clamp(0.0, 1.0)).map(|v| if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 });
    Rgba { r, g, b, a: 1.0 }
}

fn brightness([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub(crate) fn part(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let at = |from: f32, to: f32| from + (to - from) * t;
    Rgba { r: at(from.r, to.r), g: at(from.g, to.g), b: at(from.b, to.b), a: at(from.a, to.a) }
}

/// The same hue, as light as `within` allows.
fn held(color: Rgba, within: [f32; 2]) -> Rgba {
    let own = linear(color);
    let is = brightness(own);
    let to = is.clamp(within[0], within[1]);
    // What is all but black has no hue to keep.
    if is < 2e-3 {
        let grey = linear(fg().to_rgb());
        return from_linear(grey.map(|v| v * to / brightness(grey)));
    }
    let own = own.map(|v| v * to / is);
    let most = own.iter().copied().fold(0.0, f32::max);
    if most <= 1.0 {
        return from_linear(own);
    }
    // As strong as it gets, and white for the rest.
    let own = own.map(|v| v / most);
    let is = brightness(own);
    let white = ((to - is) / (1.0 - is)).clamp(0.0, 1.0);
    from_linear(from_fn(|i| own[i] + (1.0 - own[i]) * white))
}

/// How well light words read on it: 4.5 is good for small ones.
#[cfg(test)]
pub(crate) fn contrast(words: gpui::Hsla, on: Rgba) -> f32 {
    (brightness(linear(words.to_rgb())) + 0.05) / (brightness(linear(on)) + 0.05)
}
