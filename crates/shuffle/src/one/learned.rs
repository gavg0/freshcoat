//! What Shuffle has learned, as a few small words over the buttons. A click takes one away.

use std::rc::Rc;

use freshcoat_kit::{Part, Taste};
use freshcoat_ui::{Follow, Icon, Motion, SANS, SNAPPY, icon, r};
use gpui::{App, Div, Font, FontWeight, ParentElement, SharedString, Styled, TextRun, Window, div, prelude::FluentBuilder, px};

use crate::touch::plate;

pub const HEIGHT: f32 = 36.0;
const PAD: f32 = 13.0;
const GAP: f32 = 8.0;
const CROSS: f32 = 10.0;

struct Word {
    part: Part,
    is_liked: bool,
    width: f32,
    seen: Follow,
}

pub struct Learned {
    words: Vec<Word>,
    /// How much room the row takes over the buttons.
    open: Follow,
}

/// As many as `room` has space for: first what is liked most, then what isn't.
pub fn fitting(words: Vec<(Part, bool, f32)>, room: f32) -> Vec<(Part, bool, f32)> {
    let mut left = room + GAP;
    let fits = |(.., width): &(Part, bool, f32)| {
        let has_room = *width + GAP <= left;
        left -= if has_room { width + GAP } else { 0.0 };
        has_room
    };
    words.into_iter().filter(fits).collect()
}

fn width(part: Part, is_liked: bool, window: &Window) -> f32 {
    let font = Font { weight: FontWeight::MEDIUM, ..gpui::font(SANS) };
    let run = TextRun { len: part.title().len(), font, color: gpui::white(), background_color: None, underline: None, strikethrough: None };
    let text = window.text_system().shape_line(SharedString::from(part.title()), px(14.0), &[run], None).width();
    let cross = if is_liked { GAP + CROSS } else { 0.0 };
    (f32::from(text) + cross + 2.0 * PAD + 2.0).ceil()
}

impl Default for Learned {
    fn default() -> Self {
        Self { words: Vec::new(), open: Follow::new(0.0, SNAPPY) }
    }
}

impl Learned {
    pub fn is_there(&self) -> bool {
        self.open.target() > 0.0
    }

    /// How much of the row is there, and the row.
    pub fn row(&mut self, taste: &Taste, room: f32, window: &mut Window, forget: impl Fn(Part, &mut App) + 'static) -> (f32, Div) {
        let measured = |parts: Vec<Part>, is_liked: bool| {
            parts.into_iter().map(|part| (part, is_liked, width(part, is_liked, window))).collect::<Vec<_>>()
        };
        let there = fitting([measured(taste.likes(), true), measured(taste.dislikes(), false)].concat(), room);
        self.show(&there);
        let forget = Rc::new(forget);
        let row = self.words.iter_mut().map(|word| {
            let (part, is_liked, is_leaving) = (word.part, word.is_liked, word.seen.target() < 1.0);
            let seen = word.seen.now(window).clamp(0.0, 1.0);
            let forget = forget.clone();
            let chip = plate(SharedString::from(part.key()), move |ink, _| {
                let text = div().when(!is_liked, |el| el.line_through().text_color(ink.opacity(0.62))).child(part.title());
                let cross = is_liked.then(|| icon(Icon::Xmark, CROSS).text_color(ink.opacity(0.7)));
                div().flex().items_center().gap(r(GAP)).child(text).children(cross)
            });
            let chip = chip.height(HEIGHT).pad(PAD).when(!is_leaving, |chip| {
                let tip =
                    if is_liked { "You keep these more often. Click to forget it" } else { "You throw these away. Click to forget it" };
                chip.tip(tip).on_click(move |_, cx| forget(part, cx))
            });
            let slot =
                div().flex().justify_center().flex_none().mx(px(GAP / 2.0 * seen)).opacity(if is_liked { seen } else { seen * 0.86 });
            slot.when(seen < 1.0, |el| el.w(px(word.width * seen)).overflow_hidden()).child(chip)
        });
        let row = div().flex().justify_center().items_center().h(px(HEIGHT)).children(row);
        (self.open.now(window).max(0.0), row)
    }

    fn show(&mut self, there: &[(Part, bool, f32)]) {
        let is_same = |word: &Word, part: Part, is_liked: bool| word.part == part && word.is_liked == is_liked;
        for word in &mut self.words {
            let stays = there.iter().any(|(part, is_liked, _)| is_same(word, *part, *is_liked));
            word.seen.to(if stays { 1.0 } else { 0.0 });
        }
        for &(part, is_liked, width) in there {
            if !self.words.iter().any(|word| is_same(word, part, is_liked)) {
                let mut seen = Follow::new(0.0, Motion::Ease(0.28));
                seen.to(1.0);
                // What isn't liked stays at the end.
                let at = if is_liked { self.words.iter().take_while(|word| word.is_liked).count() } else { self.words.len() };
                self.words.insert(at, Word { part, is_liked, width, seen });
            }
        }
        self.words.retain(|word| word.seen.target() > 0.0 || word.seen.is_moving());
        self.open.to(if there.is_empty() { 0.0 } else { 1.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_without_room_is_left_out() {
        let words = vec![(Part::Dark, true, 80.0), (Part::Plain, true, 130.0), (Part::Light, false, 60.0)];
        assert_eq!(fitting(words.clone(), 286.0).len(), 3);
        let narrow: Vec<_> = fitting(words.clone(), 200.0).into_iter().map(|(part, ..)| part).collect();
        assert_eq!(narrow, [Part::Dark, Part::Light]);
        assert!(fitting(words, 40.0).is_empty());
    }

    #[test]
    fn words_come_and_go() {
        let mut row = Learned::default();
        row.show(&[(Part::Dark, true, 80.0), (Part::Light, false, 60.0)]);
        row.show(&[(Part::Dark, true, 80.0), (Part::Plain, true, 130.0), (Part::Light, false, 60.0)]);
        assert_eq!(row.words.iter().map(|word| word.part).collect::<Vec<_>>(), [Part::Dark, Part::Plain, Part::Light]);
        assert_eq!(row.open.target(), 1.0);
        row.show(&[]);
        assert!(row.words.iter().all(|word| word.seen.target() == 0.0) && row.open.target() == 0.0);
    }
}
