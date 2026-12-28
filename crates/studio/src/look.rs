//! Small things the parts of the Studio share.

use std::rc::Rc;

use freshcoat_kit::{RGB, Recipe};
use freshcoat_ui::{FADE, Follow, Motion, fg};
use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, Hsla, IntoElement, ParentElement, RenderOnce, Rgba, SharedString, Styled, Window, div,
    linear_color_stop, linear_gradient, px,
};

pub fn color(color: RGB) -> Hsla {
    Rgba { r: color.r, g: color.g, b: color.b, a: 1.0 }.into()
}

/// The recipe's colours as a soft gradient: what a picture looks like before it is drawn.
pub fn colors_of(recipe: &Recipe, radius: f32) -> impl IntoElement + use<> {
    let [dark, middle, light, ..] = recipe.lit_colors().map(color);
    let sheet = move || div().absolute().inset_0().rounded(px(radius));
    div()
        .absolute()
        .inset_0()
        .child(sheet().bg(linear_gradient(45.0, linear_color_stop(dark, 0.0), linear_color_stop(middle, 0.5))))
        .child(sheet().bg(linear_gradient(45.0, linear_color_stop(light.opacity(0.0), 0.5), linear_color_stop(light, 1.0))))
}

/// What the right panel is about.
pub fn title(words: impl Into<SharedString>) -> Div {
    freshcoat_ui::sans(16.0).font_weight(FontWeight::SEMIBOLD).truncate().child(words.into())
}

pub fn quiet() -> Hsla {
    fg().opacity(0.62)
}

/// A number of a place in the window that follows `to`.
pub fn eased(id: impl Into<ElementId>, to: f32, motion: Motion, window: &mut Window, cx: &mut App) -> f32 {
    let own = window.use_keyed_state(id, cx, |_, _| Follow::new(to, motion));
    own.update(cx, |own, _| {
        own.to(to);
        own.now(window)
    })
}

/// Words that fade into other words. A number that counts up only changes.
#[derive(IntoElement)]
pub struct Turning {
    id: ElementId,
    words: SharedString,
    draw: Rc<dyn Fn(SharedString) -> AnyElement>,
}

pub fn turning<E: IntoElement>(
    id: impl Into<ElementId>,
    words: impl Into<SharedString>,
    draw: impl Fn(SharedString) -> E + 'static,
) -> Turning {
    Turning { id: id.into(), words: words.into(), draw: Rc::new(move |words| draw(words).into_any_element()) }
}

struct Turn {
    words: SharedString,
    before: Option<SharedString>,
    shown: Follow,
}

fn is_same_but_numbers(a: &str, b: &str) -> bool {
    let rest = |words: &str| words.chars().filter(|c| !c.is_ascii_digit() && !matches!(c, '.' | '-' | '\u{2212}')).collect::<String>();
    rest(a) == rest(b)
}

impl RenderOnce for Turning {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let own =
            window.use_keyed_state(self.id, cx, |_, _| Turn { words: self.words.clone(), before: None, shown: Follow::new(1.0, FADE) });
        let (shown, before) = own.update(cx, |own, _| {
            if own.words != self.words {
                let old = std::mem::replace(&mut own.words, self.words.clone());
                if !is_same_but_numbers(&old, &self.words) {
                    own.before = Some(old);
                    own.shown.snap(0.0);
                    own.shown.to(1.0);
                }
            }
            let shown = own.shown.now(window);
            if shown >= 1.0 {
                own.before = None;
            }
            (shown, own.before.clone())
        });
        let draw = self.draw;
        div()
            .relative()
            .min_w_0()
            .children(before.map(|before| div().absolute().inset_0().opacity(1.0 - shown).child(draw(before))))
            .child(div().opacity(shown).child(draw(self.words)))
    }
}
