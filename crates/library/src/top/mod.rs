//! The top of the page: a display with the picture, what comes next, the name with what can be done, and the settings.

mod actions;
mod display;
mod hold;
mod inside;
pub mod known;
mod name;
mod next;
mod screens;
mod settings;
pub mod stands;

use std::collections::HashMap;

use freshcoat_kit::{PictureSlot, Rect, Size};
use freshcoat_model::FilmTile;
use freshcoat_ui::{FADE, Follow, HOVER, SNAPPY};
use freshcoat_wall::Crowd;
use gpui::{AnyElement, Context, Window};

pub use self::hold::Hold;
use self::{actions::Spec, inside::Inside, known::Known, screens::Small, settings::Line, stands::Tried};
pub(crate) use self::{
    actions::{Act, Style},
    inside::Sight,
    known::Row,
    name::Title,
};
use crate::{layout::Layout, page::LibraryPage, shown::Shown};

/// What the top remembers between frames.
pub struct Top {
    /// The large display's outside, on its way to that of another one.
    size: Option<[Follow; 2]>,
    hover: Follow,
    target: Follow,
    next: Crowd<String, FilmTile>,
    next_keys: Vec<String>,
    next_down: Option<Follow>,
    pub(crate) title: Title,
    acts: Crowd<Act, Spec>,
    act_keys: Vec<Act>,
    rows: Crowd<Row, ()>,
    row_keys: Vec<Row>,
    /// For a row that leaves: what it said last.
    known: Known,
    lines: HashMap<Row, Line>,
    /// The picture whose accent you took here.
    taken: Option<PictureSlot>,
    smalls: HashMap<String, Small>,
    /// How much of the line is there that one of them has under its name.
    small_line: Follow,
    inside: Inside,
    pub(crate) bar_inside: Inside,
    tried: Tried,
    /// Where the name and the lines under it end, from the words' top.
    words_end: f64,
    pub(crate) bar_title: Title,
    /// How high the settings are in this frame.
    pub(crate) high: f64,
    /// Where the large display is in the window.
    pub(crate) place: Rect,
    /// And that of the bar.
    pub(crate) bar_place: Rect,
}

impl Top {
    pub fn new(shown: &Shown) -> Self {
        Self {
            size: None,
            hover: Follow::new(0.0, HOVER),
            target: Follow::new(0.0, SNAPPY),
            next: Crowd::default(),
            next_keys: Vec::new(),
            next_down: None,
            title: Title::new(shown),
            acts: Crowd::default(),
            act_keys: Vec::new(),
            rows: Crowd::default(),
            row_keys: Vec::new(),
            known: Known::default(),
            lines: HashMap::new(),
            taken: None,
            smalls: HashMap::new(),
            small_line: Follow::new(0.0, SNAPPY),
            inside: Inside::default(),
            bar_inside: Inside::default(),
            tried: Tried::default(),
            words_end: 0.0,
            bar_title: Title::new(shown),
            high: 0.0,
            place: Rect::ZERO,
            bar_place: Rect::ZERO,
        }
    }

    /// For a display that isn't on screen.
    pub(crate) fn hidden(&self) -> Rect {
        Rect::new(0.0, -10_000.0, 1.0, 1.0)
    }

    /// Where the last of these rows ends on the page, when there is one of them.
    pub(crate) fn end_of(&self, rows: &[Row], layout: &Layout) -> Option<f64> {
        let (places, _) = known::places(&self.row_keys, layout);
        places.iter().filter(|(row, _)| rows.contains(row)).map(|(_, place)| layout.settings.y + place.max_y()).reduce(f64::max)
    }
}

/// `to` in this frame. Without `moves` it is there at once: only the window changed.
fn follow(own: &mut Option<Follow>, to: f64, moves: bool, window: &Window) -> f64 {
    let own = own.get_or_insert(Follow::new(to as f32, SNAPPY));
    if moves {
        own.to(to as f32);
    } else if own.target() != to as f32 {
        own.snap(to as f32);
    }
    own.now(window).into()
}

impl LibraryPage {
    /// Everything above the sections. `moves` is false while the window changes its size.
    pub(crate) fn top(&mut self, layout: &Layout, moves: bool, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (display, size) = self.large_display(layout, moves, window, cx);
        let mut parts = vec![display];
        parts.extend(self.next_ones(layout, size, moves, window, cx));
        parts.push(self.words(layout, moves, window, cx));
        parts.extend(self.buttons(layout, moves, window, cx));
        parts.extend(self.settings(layout, moves, window, cx));
        parts
    }
}

pub(crate) fn fade(shown: bool) -> Follow {
    Follow::new(f32::from(shown), FADE)
}

/// Of something at `place` in the page, in the window.
pub(crate) fn in_window(place: Rect, scrolled: f64) -> Rect {
    Rect { y: place.y - scrolled, ..place }
}

pub(crate) fn size_of(window: &Window) -> Size {
    let room = window.viewport_size();
    Size::new(f32::from(room.width).into(), f32::from(room.height).into())
}
