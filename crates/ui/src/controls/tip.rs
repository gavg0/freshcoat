use std::{cell::RefCell, rc::Rc};

use gpui::{
    App, AppContext, Context, Div, IntoElement, ParentElement, Render, RenderOnce, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, div, px,
};

use super::{menu::has_menu, panel::shadow};
use crate::{
    motion::{FADE, Presence},
    theme::{fg, ground, sans, text},
};

type Words = Rc<RefCell<SharedString>>;

/// The view of a tip, for `.tooltip(|window, cx| tip("Next picture").view(cx))` on anything that has an id. It keeps its
/// words; `tipped` is the one that follows.
pub fn tip(text: impl Into<SharedString>) -> Tip {
    Tip { text: Rc::new(RefCell::new(text.into())), shown: Presence::entering(FADE) }
}

pub struct Tip {
    text: Words,
    shown: Presence,
}

impl Tip {
    pub fn view(self, cx: &mut gpui::App) -> gpui::AnyView {
        cx.new(|_| self).into()
    }
}

impl Render for Tip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if has_menu(cx) {
            self.shown = Presence::entering(FADE);
            return div();
        }
        let shown = self.shown.now(window).min(1.0);
        // Below and right of the arrow, not under it.
        div().pt(px(16.0)).pl(px(4.0)).opacity(shown).child(
            sans(text::META)
                .max_w(px(280.0))
                .px(px(9.0))
                .py(px(5.0))
                .rounded(px(8.0))
                .bg(ground().opacity(0.94))
                .border_1()
                .border_color(fg().opacity(0.14))
                .text_color(fg().opacity(0.9))
                .shadow(shadow(10.0, 4.0, 0.3))
                .child(self.text.borrow().clone()),
        )
    }
}

/// Gives `el` a tip. While it is open it follows when `text` becomes another one.
pub fn tipped(el: Stateful<Div>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    let held: Rc<RefCell<Option<Words>>> = Rc::default();
    let shown = held.clone();
    let first = text.clone();
    el.tooltip(move |_, cx| {
        let words = shown.borrow().clone().unwrap_or_else(|| Rc::new(RefCell::new(first.clone())));
        Tip { text: words, shown: Presence::entering(FADE) }.view(cx)
    })
    .child(Says { text, held })
}

/// Lies in what has the tip and keeps the words of an open one: gpui builds a tip once and never asks again.
#[derive(IntoElement)]
struct Says {
    text: SharedString,
    held: Rc<RefCell<Option<Words>>>,
}

impl RenderOnce for Says {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let words = window.use_keyed_state("tip words", cx, |_, _| Words::default()).read(cx).clone();
        words.replace(self.text);
        self.held.replace(Some(words));
        div().absolute().size_0()
    }
}
