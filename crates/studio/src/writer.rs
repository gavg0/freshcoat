//! Writing on the picture itself. The picture shows the words, this knows where the caret is and hears the keys, macOS's
//! input methods included: half typed Japanese is in the picture at once, with a line under it until it is confirmed.

use std::{ops::Range, time::Duration};

use freshcoat_kit::{Align, Rect, Size, TextBlock};
use gpui::{
    Bounds, ClipboardItem, Context, Entity, EntityInputHandler, FocusHandle, KeyDownEvent, Pixels, Point, Task, UTF16Selection, Window,
    point, px, size,
};
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

use crate::{
    editor::{Hand, Selection, StudioEditor},
    text_geometry::{self as geometry, Spot},
};

pub struct Writer {
    editor: Entity<StudioEditor>,
    pub layer: Uuid,
    pub focus: FocusHandle,
    /// In bytes of the words. The caret is at its end, or at its start when `is_reversed`.
    range: Range<usize>,
    is_reversed: bool,
    /// What an input method is still at.
    marked: Option<Range<usize>>,
    /// The line up and down keep to, in shares.
    goal: Option<f64>,
    /// The shape the words are measured in.
    pub display: Size,
    pub is_dim: bool,
    blinking: Option<Task<()>>,
}

pub enum Written {
    Going,
    Finished,
    /// Not a key for writing.
    Other,
}

impl Writer {
    const BLINK: Duration = Duration::from_millis(530);

    pub fn new(editor: Entity<StudioEditor>, layer: Uuid, at: usize, display: Size, cx: &mut Context<Self>) -> Self {
        cx.observe(&editor, |_, _, cx| cx.notify()).detach();
        let focus = cx.focus_handle();
        let mut own = Self {
            editor,
            layer,
            focus,
            range: 0..0,
            is_reversed: false,
            marked: None,
            goal: None,
            display,
            is_dim: false,
            blinking: None,
        };
        let at = own.byte(at, cx);
        own.go(at, false, cx);
        own
    }

    pub fn block(&self, cx: &gpui::App) -> Option<TextBlock> {
        self.editor.read(cx).layer_of(Selection::Layer(self.layer))?.text.clone()
    }

    fn words(&self, cx: &gpui::App) -> String {
        self.block(cx).map(|block| block.words).unwrap_or_default()
    }

    /// The byte before that letter.
    fn byte(&self, letter: usize, cx: &gpui::App) -> usize {
        let words = self.words(cx);
        words.grapheme_indices(true).nth(letter).map_or(words.len(), |(at, _)| at)
    }

    /// Undo may have taken away what was selected.
    fn held(&self, words: &str) -> Range<usize> {
        let held = |at: usize| (0..=at.min(words.len())).rev().find(|at| words.is_char_boundary(*at)).unwrap_or(0);
        held(self.range.start)..held(self.range.end)
    }

    fn caret(&self) -> usize {
        if self.is_reversed { self.range.start } else { self.range.end }
    }

    /// The caret stands still for a moment after everything you do.
    fn wake(&mut self, cx: &mut Context<Self>) {
        self.is_dim = false;
        self.blinking = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Self::BLINK).await;
                let blinked = this.update(cx, |own, cx| {
                    own.is_dim = !own.is_dim;
                    cx.notify();
                });
                if blinked.is_err() {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn go(&mut self, to: usize, selects: bool, cx: &mut Context<Self>) {
        let from = if selects { if self.is_reversed { self.range.end } else { self.range.start } } else { to };
        (self.range, self.is_reversed) = (from.min(to)..from.max(to), to < from);
        self.goal = None;
        self.wake(cx);
    }

    /// The mouse, in shares of the display. `clicks`: two take a word, three a line.
    pub fn press(&mut self, at: Spot, selects: bool, clicks: usize, cx: &mut Context<Self>) {
        let Some(block) = self.block(cx) else { return };
        let to = self.byte(geometry::offset(&block, at, self.display), cx);
        self.marked = None;
        if clicks < 2 {
            return self.go(to, selects, cx);
        }
        let words = &block.words;
        let part = if clicks > 2 {
            words[..to].rfind('\n').map_or(0, |at| at + 1)..words[to..].find('\n').map_or(words.len(), |at| to + at)
        } else {
            let mut parts = words.split_word_bound_indices().map(|(at, word)| at..at + word.len());
            parts.find(|part| part.contains(&to) || (part.end == words.len() && to == part.end)).unwrap_or(to..to)
        };
        self.go(part.start, false, cx);
        self.go(part.end, true, cx);
    }

    fn replace(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let mut words = self.words(cx);
        words.replace_range(range.clone(), text);
        let layer = self.layer;
        self.editor.act(cx, |editor| editor.write(&words, layer));
        self.go(range.start + text.len(), false, cx);
    }

    /// Where a step from `at` ends.
    fn step(words: &str, at: usize, way: Way, reach: Reach) -> usize {
        let line = || match way {
            Way::Back => words[..at].rfind('\n').map_or(0, |at| at + 1),
            Way::On => words[at..].find('\n').map_or(words.len(), |to| at + to),
        };
        match (reach, way) {
            (Reach::Line, _) => line(),
            (Reach::All, Way::Back) => 0,
            (Reach::All, Way::On) => words.len(),
            (Reach::Letter, Way::Back) => words[..at].grapheme_indices(true).next_back().map_or(0, |(at, _)| at),
            (Reach::Letter, Way::On) => words[at..].graphemes(true).next().map_or(at, |letter| at + letter.len()),
            (Reach::Word, Way::Back) => words[..at].unicode_word_indices().next_back().map_or(0, |(at, _)| at),
            (Reach::Word, Way::On) => words[at..].unicode_word_indices().next().map_or(words.len(), |(to, word)| at + to + word.len()),
        }
    }

    fn walk(&mut self, way: Way, reach: Reach, selects: bool, cx: &mut Context<Self>) {
        let words = self.words(cx);
        self.range = self.held(&words);
        if !selects && reach == Reach::Letter && !self.range.is_empty() {
            return self.go(if way == Way::Back { self.range.start } else { self.range.end }, false, cx);
        }
        self.go(Self::step(&words, self.caret(), way, reach), selects, cx);
    }

    /// To the line before or after, as near as it goes to where the caret was.
    fn cross(&mut self, way: Way, selects: bool, cx: &mut Context<Self>) {
        let Some(block) = self.block(cx) else { return };
        self.range = self.held(&block.words);
        let at = self.caret();
        let line = block.words[..at].matches('\n').count();
        let last = block.words.matches('\n').count();
        if (way == Way::Back && line == 0) || (way == Way::On && line == last) {
            return self.go(if way == Way::Back { 0 } else { block.words.len() }, selects, cx);
        }
        let now = geometry::caret(&block, geometry::count(&block.words[..at]), self.display);
        let is_upright = block.align == Align::Upright;
        let goal = self.goal.unwrap_or(if is_upright { now.mid_y() } else { now.mid_x() });
        let next = if way == Way::Back { line - 1 } else { line + 1 };
        let start: usize = block.words.split_inclusive('\n').take(next).map(str::len).sum();
        let text = block.words[start..].split('\n').next().unwrap_or_default();
        let first = geometry::count(&block.words[..start]);
        let away = |letter: usize| {
            let place = geometry::caret(&block, first + letter, self.display);
            ((if is_upright { place.mid_y() } else { place.mid_x() }) - goal).abs()
        };
        let letter = (0..=geometry::count(text)).min_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap_or(0);
        let to = self.byte(first + letter, cx);
        self.go(to, selects, cx);
        self.goal = Some(goal);
    }

    /// Takes the selection out, or what the step goes over.
    fn erase(&mut self, way: Way, reach: Reach, cx: &mut Context<Self>) {
        let words = self.words(cx);
        self.range = self.held(&words);
        let mut range = self.range.clone();
        if range.is_empty() {
            let mut to = Self::step(&words, range.start, way, reach);
            if to == range.start {
                to = Self::step(&words, range.start, way, Reach::Letter);
            }
            range = range.start.min(to)..range.start.max(to);
        }
        if !range.is_empty() {
            self.replace(range, "", cx);
        }
    }

    pub fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) -> Written {
        let (key, with) = (&event.keystroke, event.keystroke.modifiers);
        let selects = with.shift;
        let is_upright = self.block(cx).is_some_and(|block| block.align == Align::Upright);
        let reach = match () {
            () if with.platform => Reach::Line,
            () if with.alt => Reach::Word,
            () => Reach::Letter,
        };
        // Upright lines run down and follow each other to the left.
        let name = match (key.key.as_str(), is_upright) {
            ("up", true) => "left",
            ("down", true) => "right",
            ("left", true) => "down",
            ("right", true) => "up",
            (name, _) => name,
        };
        match name {
            "escape" | "tab" => return Written::Finished,
            "enter" if with.platform => return Written::Finished,
            "enter" => {
                let words = self.words(cx);
                self.replace(self.held(&words), "\n", cx);
            }
            "left" => self.walk(Way::Back, reach, selects, cx),
            "right" => self.walk(Way::On, reach, selects, cx),
            "up" if with.platform => self.walk(Way::Back, Reach::All, selects, cx),
            "down" if with.platform => self.walk(Way::On, Reach::All, selects, cx),
            "up" => self.cross(Way::Back, selects, cx),
            "down" => self.cross(Way::On, selects, cx),
            "home" => self.walk(Way::Back, Reach::Line, selects, cx),
            "end" => self.walk(Way::On, Reach::Line, selects, cx),
            "backspace" => self.erase(Way::Back, reach, cx),
            "delete" => self.erase(Way::On, reach, cx),
            "a" if with.control => self.walk(Way::Back, Reach::Line, selects, cx),
            "e" if with.control => self.walk(Way::On, Reach::Line, selects, cx),
            "a" if with.platform => {
                self.go(0, false, cx);
                self.go(self.words(cx).len(), true, cx);
            }
            "c" | "x" if with.platform => {
                let words = self.words(cx);
                let range = self.held(&words);
                if !range.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(words[range.clone()].to_owned()));
                    if name == "x" {
                        self.replace(range, "", cx);
                    }
                }
            }
            "v" if with.platform => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let words = self.words(cx);
                    self.replace(self.held(&words), &text.replace("\r\n", "\n").replace('\r', "\n"), cx);
                }
            }
            _ => return Written::Other,
        }
        self.marked = None;
        Written::Going
    }

    // What the picture shows of it, in shares of the display

    /// None while something is selected.
    pub fn caret_at(&self, block: &TextBlock) -> Option<Rect> {
        let range = self.held(&block.words);
        range.is_empty().then(|| geometry::caret(block, geometry::count(&block.words[..range.end]), self.display))
    }

    pub fn chosen(&self, block: &TextBlock) -> Vec<Rect> {
        self.areas(block, self.held(&block.words))
    }

    pub fn composing(&self, block: &TextBlock) -> Vec<Rect> {
        let marked = self.marked.clone().filter(|marked| block.words.get(marked.clone()).is_some());
        marked.map(|marked| self.areas(block, marked)).unwrap_or_default()
    }

    /// One area for each line of a part.
    fn areas(&self, block: &TextBlock, part: Range<usize>) -> Vec<Rect> {
        let mut out = Vec::new();
        let mut start = 0;
        for line in block.words.split('\n') {
            let (low, high) = (part.start.max(start), part.end.min(start + line.len()));
            if low < high {
                let place = |at: usize| geometry::caret(block, geometry::count(&block.words[..at]), self.display);
                let (from, to) = (place(low), place(high));
                let is_upright = block.align == Align::Upright;
                out.push(if is_upright { from.union(&to) } else { Rect::new(from.x, from.y, to.x - from.x, from.height) });
            }
            start += line.len() + 1;
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Back,
    On,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    Letter,
    Word,
    Line,
    All,
}

fn units(words: &str, range: &Range<usize>) -> Range<usize> {
    let count = |at: usize| words[..at].encode_utf16().count();
    count(range.start)..count(range.end)
}

/// Bytes from macOS's count.
fn bytes(words: &str, range: &Range<usize>) -> Range<usize> {
    let find = |units: usize| {
        let mut left = units;
        for (at, letter) in words.char_indices() {
            if left == 0 {
                return at;
            }
            left = left.saturating_sub(letter.len_utf16());
        }
        words.len()
    };
    let start = find(range.start);
    start..find(range.end).max(start)
}

impl EntityInputHandler for Writer {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let words = self.words(cx);
        let range = bytes(&words, &range);
        actual.replace(units(&words, &range));
        Some(words[range].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, cx: &mut Context<Self>) -> Option<UTF16Selection> {
        let words = self.words(cx);
        Some(UTF16Selection { range: units(&words, &self.held(&words)), reversed: self.is_reversed })
    }

    fn marked_text_range(&self, _: &mut Window, cx: &mut Context<Self>) -> Option<Range<usize>> {
        let words = self.words(cx);
        self.marked.as_ref().filter(|marked| words.get((*marked).clone()).is_some()).map(|marked| units(&words, marked))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        let words = self.words(cx);
        let marked = self.marked.take().filter(|marked| words.get(marked.clone()).is_some());
        let range = range.map(|range| bytes(&words, &range)).or(marked).unwrap_or_else(|| self.held(&words));
        self.replace(range, text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        chosen: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let words = self.words(cx);
        let marked = self.marked.take().filter(|marked| words.get(marked.clone()).is_some());
        let range = range.map(|range| bytes(&words, &range)).or(marked).unwrap_or_else(|| self.held(&words));
        self.replace(range.clone(), text, cx);
        self.marked = (!text.is_empty()).then(|| range.start..range.start + text.len());
        if let Some(chosen) = chosen.map(|chosen| bytes(text, &chosen)) {
            self.range = range.start + chosen.start..range.start + chosen.end;
        }
    }

    /// Where the list of an input method opens. The picture fills `bounds`.
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let block = self.block(cx)?;
        let part = bytes(&block.words, &range);
        let caret = || geometry::caret(&block, geometry::count(&block.words[..part.start]), self.display);
        let area = self.areas(&block, part.clone()).into_iter().next().unwrap_or_else(caret);
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let at = bounds.origin + point(px(area.x as f32 * width), px(area.y as f32 * height));
        Some(Bounds::new(at, size(px(area.width as f32 * width), px((area.height as f32 * height).max(2.0)))))
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}
