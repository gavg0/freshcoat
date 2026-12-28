//! The buttons of an open tool: how wide they are has to be known before they are laid out, and none of them changes its width.

use freshcoat_ui::{Button, KeyCap, look, text};
use freshcoat_wall::parts::text_width;
use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement, Styled, Window, div, px};

pub const BETWEEN: f32 = 10.0;
const SIZE: f32 = 16.0;
const PAD: f32 = 19.0;
const ICON: f32 = 16.0 + 7.0;

#[derive(Default)]
pub struct Buttons {
    pub width: f32,
    all: Vec<AnyElement>,
}

/// What stands in a button at its widest.
#[derive(Clone, Copy, Default)]
pub struct Fits<'a> {
    pub words: &'a [&'a str],
    pub icon: bool,
    pub key: Option<&'a str>,
}

impl<'a> Fits<'a> {
    pub fn words(words: &'a [&'a str]) -> Self {
        Self { words, ..Self::default() }
    }

    pub fn width(&self, window: &Window) -> f32 {
        let widest =
            |words: &[&str]| words.iter().map(|words| text_width(words, SIZE, FontWeight::MEDIUM, window) as f32).fold(0.0, f32::max);
        let key = self.key.map_or(PAD, |key| {
            let cap = (key.len() as f32 * text::META * 0.6 + 12.0).max(KeyCap::HIGH);
            7.0 + 2.0 + cap + (look::TALL_BUTTON - KeyCap::HIGH) / 2.0
        });
        (PAD + widest(self.words) + key + if self.icon { ICON } else { 0.0 }).ceil() + 3.0
    }
}

impl Buttons {
    pub fn add(&mut self, button: Button, fits: Fits, window: &Window) {
        let width = fits.width(window);
        self.width += width + if self.all.is_empty() { 0.0 } else { BETWEEN };
        self.all.push(div().flex_none().w(px(width)).child(button.tall().wide()).into_any_element());
    }

    pub fn row(self) -> Div {
        div().flex().gap(px(BETWEEN)).children(self.all)
    }
}
