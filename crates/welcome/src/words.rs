//! The titles in poster type, each word out of its own baseline, and the line at the bottom left.

use freshcoat_ui::{Motion, fg, leading, mono, motion::smoothstep, poster, poster_width, sans, text};
use gpui::{Bounds, Div, FontWeight, Hsla, ParentElement, Pixels, SharedString, Styled, div, point, px, size};

use crate::motion::Late;

pub const WIDTH: f32 = 124.0;
/// Of the type's size: from one line to the next, and how much of a word shows below its line.
const PITCH: f32 = 0.98;
const BOX: f32 = 0.93;
/// Letters like f and l stand higher than a line is, and all of them begin a little beside their place.
const ABOVE: f32 = 0.14;
const BESIDE: f32 = 0.05;
const IN: Motion = Motion::Spring { response: 0.72, damping: 0.86 };
const OUT: Motion = Motion::Ease(0.24);
const STAGGER: f32 = 0.09;
/// Room at the sides of a word's box: some letters reach over their width.
const SLACK: f32 = 6.0;
/// How wide a letter of the line is on average, of its size.
const LETTER: f32 = 0.47;
const MONO_LETTER: f32 = 0.6;

/// Everything scales with the window: 1 is one of 1440 × 900 points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub width: f32,
    pub height: f32,
    pub unit: f32,
}

impl Scale {
    pub fn new(width: f32, height: f32) -> Self {
        Self { width, height, unit: (width / 1440.0).min(height / 900.0) }
    }

    /// From the window's left edge to the words.
    pub fn side(&self) -> f32 {
        64.0 * self.unit
    }

    /// Of the title's type. One line alone is the name of the app, as large as it gets.
    pub fn poster(&self, lines: usize) -> f32 {
        if lines == 1 { 166.0 * self.unit } else { 122.0 * self.unit }
    }

    /// Where a title begins while `top` is taken by something else.
    pub fn title_top(&self, top: f32) -> f32 {
        let free = if top > 0.0 { top + 26.0 * self.unit } else { 0.0 };
        (78.0 * self.unit).max(free)
    }

    /// Where a title of so many lines ends.
    pub fn below(&self, lines: usize, top: f32) -> f32 {
        self.title_top(top) + self.poster(lines) * (PITCH * lines.saturating_sub(1) as f32 + 0.70)
    }

    /// Where a name in the size of two lines ends that takes one.
    pub fn name_below(&self) -> f32 {
        self.title_top(0.0) + self.poster(2) * 0.70
    }

    /// Of the line at the bottom.
    pub fn line(&self) -> f32 {
        (27.0 * self.unit).max(text::BODY + 3.0)
    }

    pub fn note(&self) -> f32 {
        (20.0 * self.unit).max(13.0)
    }

    /// From the window's lower edge to the last line.
    pub fn foot(&self) -> f32 {
        62.0 * self.unit
    }

    /// The same for something so high whose middle is that of the last line.
    pub fn beside_line(&self, high: f32) -> f32 {
        self.foot() + (line_leading(self.line()) - high) / 2.0
    }
}

/// Of the line at the bottom: from one row to the next, of its size.
pub const LEADING: f32 = 1.38;

fn line_leading(size: f32) -> f32 {
    (size * LEADING).round()
}

/// About how wide the longest of these rows is in the type of the line.
pub fn wide<'a>(rows: impl Iterator<Item = &'a str>, scale: Scale) -> f32 {
    LETTER * scale.line() * rows.map(|row| row.chars().count()).max().unwrap_or_default() as f32
}

/// A row in the type of the line.
pub fn row(text: impl Into<SharedString>, scale: Scale) -> Div {
    sans(scale.line()).whitespace_nowrap().font_weight(FontWeight(450.0)).text_color(fg()).child(text.into())
}

struct Title {
    lines: Vec<SharedString>,
    /// 1 is under its line, 0 is there.
    words: Vec<Late>,
    top: f32,
    ink: Hsla,
    leaves: bool,
}

/// Something that fades in place of what was there.
struct Line {
    text: SharedString,
    shown: Late,
    ink: Hsla,
    leaves: bool,
}

#[derive(Default)]
struct Lines(Vec<Line>);

impl Lines {
    fn say(&mut self, text: Option<&SharedString>, after: f32, seconds: f32) {
        let text = text.filter(|text| !text.is_empty());
        let same = |line: &Line| !line.leaves && Some(&line.text) == text;
        if self.0.last().is_some_and(same) || text.is_none() && self.0.iter().all(|line| line.leaves) {
            return;
        }
        let was_there = self.0.iter().any(|line| line.shown.at() > 0.05);
        for line in self.0.iter_mut().filter(|line| !line.leaves) {
            line.leaves = true;
            line.shown.to(0.0, 0.0, Motion::Ease(0.18));
        }
        if let Some(text) = text {
            let mut shown = Late::new(0.0);
            shown.to(1.0, if was_there { after.max(0.14) } else { after }, Motion::Ease(seconds));
            self.0.push(Line { text: text.clone(), shown, ink: fg(), leaves: false });
        }
    }

    fn step(&mut self, dt: f32) {
        self.0.iter_mut().for_each(|line| line.shown.step(dt));
        self.0.retain(|line| !line.leaves || line.shown.is_moving());
    }

    fn is_moving(&self) -> bool {
        self.0.iter().any(|line| line.shown.is_moving())
    }

    /// Whichever can be seen most.
    fn seen(&self) -> Option<(&SharedString, f32)> {
        self.0.iter().map(|line| (&line.text, line.shown.at())).max_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// The words that are told, and those of the ones before for as long as they still go.
#[derive(Default)]
pub struct Words {
    titles: Vec<Title>,
    note: Lines,
    line: Lines,
    ahead: Ahead,
}

/// The next words, unseen: another one of them in every frame.
#[derive(Default)]
struct Ahead {
    title: Vec<SharedString>,
    note: SharedString,
    line: SharedString,
    count: usize,
}

impl Words {
    /// What is to be read now. The same again changes nothing, None sends everything away.
    pub fn say(&mut self, title: &[SharedString], note: Option<&SharedString>, line: Option<&SharedString>, top: f32) {
        let is_there = self.titles.last().is_some_and(|own| !own.leaves && own.lines == title);
        if !is_there && (!title.is_empty() || self.titles.iter().any(|own| !own.leaves)) {
            let waits = if self.titles.iter().any(|own| own.words.iter().any(|word| word.at() < 0.5)) { 0.2 } else { 0.02 };
            self.titles.retain(|own| own.leaves || own.words.iter().any(|word| word.at() < 0.98));
            for own in self.titles.iter_mut().filter(|own| !own.leaves) {
                own.leaves = true;
                own.words.iter_mut().for_each(|word| word.to(1.0, 0.0, OUT));
            }
            if !title.is_empty() {
                let count = title.iter().map(|line| line.split(' ').count()).sum();
                let mut words = vec![Late::new(1.0); count];
                for (i, word) in words.iter_mut().enumerate() {
                    word.to(0.0, waits + STAGGER * i as f32, IN);
                }
                self.titles.push(Title { lines: title.to_vec(), words, top, ink: fg(), leaves: false });
            }
        }
        self.note.say(note, 0.3, 0.3);
        self.line.say(line, 0.24, 0.45);
    }

    /// Draws the letters of what comes next before they are needed.
    pub fn prepare(&mut self, title: Vec<SharedString>, note: Option<SharedString>, line: SharedString) {
        if title != self.ahead.title || line != self.ahead.line {
            self.ahead = Ahead { title, note: note.unwrap_or_default(), line, count: 0 };
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.ahead.count += 1;
        for own in &mut self.titles {
            own.words.iter_mut().for_each(|word| word.step(dt));
        }
        self.titles.retain(|own| !own.leaves || own.words.iter().any(Late::is_moving));
        self.note.step(dt);
        self.line.step(dt);
    }

    /// What they are written in from here on. Those that go keep what they had.
    pub fn write_in(&mut self, ink: Hsla) {
        self.titles.iter_mut().filter(|own| !own.leaves).for_each(|own| own.ink = ink);
        self.note.0.iter_mut().chain(&mut self.line.0).filter(|own| !own.leaves).for_each(|own| own.ink = ink);
    }

    pub fn is_moving(&self) -> bool {
        self.ahead.is_moving()
            || self.note.is_moving()
            || self.line.is_moving()
            || self.titles.iter().any(|own| own.words.iter().any(Late::is_moving))
    }

    /// Where the title, the note and the line lie, and how much of them is there.
    pub fn rooms(&self, scale: Scale) -> [Option<(Bounds<Pixels>, f32)>; 3] {
        let room = |left: f32, top: f32, wide: f32, high: f32| Bounds::new(point(px(left), px(top)), size(px(wide), px(high)));
        let title = self.titles.last().map(|own| {
            let size = scale.poster(own.lines.len());
            let wide = own.lines.iter().map(|line| poster_width(line, size, WIDTH)).fold(0.0, f32::max);
            let shown = own.words.iter().map(|word| 1.0 - word.at()).sum::<f32>() / own.words.len().max(1) as f32;
            let top = scale.title_top(own.top);
            (room(scale.side(), top, wide, scale.below(own.lines.len(), own.top) - top), shown.clamp(0.0, 1.0))
        });
        let note = self.note.seen().map(|(text, shown)| {
            let (size, top) = (scale.note(), self.note_top(scale));
            (room(scale.side(), top, MONO_LETTER * size * text.chars().count() as f32, leading(size)), shown)
        });
        let line = self.line.seen().map(|(text, shown)| {
            let high = text.lines().count() as f32 * line_leading(scale.line());
            (room(scale.side(), scale.height - scale.foot() - high, wide(text.lines(), scale), high), shown)
        });
        [title, note, line]
    }

    fn note_top(&self, scale: Scale) -> f32 {
        let title = self.titles.last();
        scale.below(title.map_or(2, |own| own.lines.len()), title.map_or(0.0, |own| own.top)) + 34.0 * scale.unit
    }

    pub fn elements(&self, scale: Scale) -> impl Iterator<Item = Div> {
        let ahead = self.ahead.element(scale).into_iter();
        let titles = self.titles.iter().map(move |own| own.element(scale));
        let note =
            self.note.0.iter().map(move |own| note(&own.text, self.note_top(scale), scale).text_color(own.ink).opacity(own.shown.at()));
        let line = self.line.0.iter().map(move |own| {
            let shown = own.shown.at();
            let down = if own.leaves { 0.0 } else { 14.0 * scale.unit * (1.0 - shown) };
            line(&own.text, down, own.ink, scale).opacity(shown)
        });
        ahead.chain(titles).chain(note).chain(line)
    }
}

fn note(text: &str, top: f32, scale: Scale) -> Div {
    mono(scale.note()).absolute().left(px(scale.side())).top(px(top)).whitespace_nowrap().text_color(fg()).child(text.to_owned())
}

fn line(text: &str, down: f32, ink: Hsla, scale: Scale) -> Div {
    div()
        .absolute()
        .left(px(scale.side()))
        .bottom(px(scale.foot() - down))
        .children(text.lines().map(|text| row(text.to_owned(), scale).text_color(ink).line_height(px(line_leading(scale.line())))))
}

impl Ahead {
    fn is_moving(&self) -> bool {
        let words = self.title.iter().chain([&self.note, &self.line]).map(|text| text.split_whitespace().count());
        self.count <= words.sum()
    }

    fn element(&self, scale: Scale) -> Option<Div> {
        let mut i = self.count.checked_sub(1)?;
        let size = scale.poster(self.title.len());
        let words: Vec<_> = self.title.iter().flat_map(|line| places(line, size)).collect();
        if let Some((word, left, _)) = words.get(i) {
            let word = poster((*word).to_owned(), size, WIDTH).color(fg());
            return Some(div().absolute().left(px(scale.side() + left)).top(px(scale.title_top(0.0))).opacity(0.0).child(word));
        }
        i -= words.len();
        // The beginning of a line up to a word: so every letter stands where it will stand.
        let up_to = |text: &str, word: usize| text.split_inclusive([' ', '\n']).take(word + 1).collect::<String>();
        let notes = self.note.split_whitespace().count();
        let small = if i < notes { note(&up_to(&self.note, i), 0.0, scale) } else { line(&up_to(&self.line, i - notes), 0.0, fg(), scale) };
        self.is_moving().then(|| small.opacity(0.0))
    }
}

/// The words of a line, where each begins, and how wide it is.
fn places(line: &str, size: f32) -> impl Iterator<Item = (&str, f32, f32)> {
    let mut left = -size * BESIDE;
    line.split(' ').map(move |word| {
        let (at, wide) = (left, poster_width(word, size, WIDTH));
        left += wide + size * 0.27;
        (word, at, wide)
    })
}

impl Title {
    fn element(&self, scale: Scale) -> Div {
        let size = scale.poster(self.lines.len());
        let mut below = self.words.iter();
        let mut title = div().absolute().left(px(scale.side())).top(px(scale.title_top(self.top)));
        for (i, line) in self.lines.iter().enumerate() {
            for (word, left, wide) in places(line, size) {
                let down = below.next().map_or(0.0, Late::at);
                // The tops of the letters would be left as crumbs.
                let seen = if self.leaves { 1.0 - smoothstep(0.35, 0.8, down) } else { 1.0 };
                let shown = div()
                    .absolute()
                    .opacity(seen)
                    .left(px(SLACK))
                    .top(px((ABOVE + down * (BOX + ABOVE)) * size))
                    .child(poster(word.to_owned(), size, WIDTH).color(self.ink));
                let clip = div()
                    .absolute()
                    .left(px(left - SLACK))
                    .top(px((i as f32 * PITCH - ABOVE) * size))
                    .w(px(wide + 2.0 * SLACK))
                    .h(px(size * (BOX + ABOVE)))
                    .overflow_hidden();
                if down < 1.0 && seen > 0.0 {
                    title = title.child(clip.child(shown));
                }
            }
        }
        title
    }
}
