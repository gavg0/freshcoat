//! What isn't obvious on a page, said once beside the control it is about.
//!
//! A page names a control in one line, `tip_on("stage/set", (&model, &navigator), control)`, and calls
//! `model.know_tip("stage/set", cx)` where it does what the tip is about. It keeps nothing for it. What the tips say, and
//! in which order, is [`TIPS`]; [`Walk`] decides which one is up; [`Tips`] draws it over the page.

mod on;
#[cfg(test)]
mod tests;
mod walk;
#[cfg(test)]
mod window_tests;

use freshcoat_ui::Side;
use gpui::Context;

pub use on::{TipOn, Tips, hold_tips, tip_on};
pub use walk::{Up, Walk};

use crate::{Route, WallpaperModel};

pub struct Tip {
    /// The page, and what of it.
    pub id: &'static str,
    pub words: &'static str,
    /// Where the bubble goes if there is room.
    pub side: Side,
    /// It is about one spot, and a dot marks it.
    pub has_dot: bool,
}

const fn tip(id: &'static str, words: &'static str, side: Side) -> Tip {
    Tip { id, words, side, has_dot: true }
}

/// All of them, each page's in the order they are shown.
pub const TIPS: [Tip; 16] = [
    tip("stage/move", "Press space to see it move, as it can on your lock screen", Side::Below),
    tip("stage/day", "Drag an edge to make a light start earlier or later", Side::Above),
    tip("stage/row", "Drag to sort, drag up to take out", Side::Above),
    tip("stage/set", "Your desktop stays as it is until you press this", Side::Below),
    tip("one/swipe", "→ keeps it, ← throws it away. Two fingers do the same", Side::Above),
    tip("one/next", "Press space for another one, without an opinion on this", Side::Left),
    tip("shuffle/new", "Press space for new ones, ← to go back", Side::Above),
    tip("shuffle/keep", "Point at a picture and press return, and it is kept here", Side::Above),
    tip("shuffle/like", "Click a picture to see it large and get more like it", Side::Right),
    tip("studio/layers", "Each layer changes everything below it", Side::Right),
    tip("studio/words", "Drag the words to move them, double-click to type", Side::Above),
    Tip { has_dot: false, ..tip("studio/picture", "Press tab to see only the picture", Side::Below) },
    tip("studio/undo", "Try anything, ⌘Z takes it back", Side::Right),
    tip("library/pick", "Click one to see it up here. Your desktop stays as it is", Side::Below),
    tip("library/each", "Show the same everywhere, or give each display its own", Side::Below),
    tip("library/menu", "Right-click one to try it on, rename it or share it", Side::Below),
];

/// The part of a tip's id that names its page. None where there is nothing to tell.
pub(crate) fn page_of(route: &Route) -> Option<&'static str> {
    match route {
        Route::Collection(_) => Some("stage"),
        Route::Shuffle => Some("one"),
        Route::Photo => Some("shuffle"),
        Route::Studio => Some("studio"),
        Route::Library(_) => Some("library"),
        _ => None,
    }
}

pub(crate) fn is_of(tip: &Tip, page: &str) -> bool {
    tip.id.split_once('/').is_some_and(|(of, _)| of == page)
}

impl WallpaperModel {
    /// Escape: none of the page's tips comes again.
    pub fn know_tips_of(&mut self, page: &str, cx: &mut Context<Self>) {
        for tip in TIPS.iter().filter(|tip| is_of(tip, page)) {
            self.know_tip(tip.id, cx);
        }
    }

    /// For fixtures: the tips would lie on every photo. `FRESHCOAT_LAB_TIPS=1` brings them, right away unless the lab is to
    /// begin with the introduction.
    pub(crate) fn know_tips_in_lab(&mut self, cx: &mut Context<Self>) {
        let is = |name: &str, wanted: &str| std::env::var_os(name).is_some_and(|value| value == wanted);
        if !is("FRESHCOAT_LAB_TIPS", "1") {
            TIPS.iter().for_each(|tip| self.know_tip(tip.id, cx));
        } else if !is("FRESHCOAT_LAB_START", "first") {
            self.end_introduction(cx);
        }
    }
}

/// Where a tip is in `TIPS`.
pub(crate) fn number(id: &str) -> Option<usize> {
    let found = TIPS.iter().position(|tip| tip.id == id);
    debug_assert!(found.is_some(), "there is no tip {id}");
    found
}
