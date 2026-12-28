//! Where everything on the page lies, by the size of the window alone. The panel stands on the bottom edge, so all of it is
//! counted from there: when the library opens, only what is above it moves.

use freshcoat_model::PageFrame;
use freshcoat_ui::motion::lerp;

/// The panel's distance from the window's edges, and the room inside it, the same on every side.
pub const INSET: f32 = 16.0;
pub const PAD: f32 = 16.0;
pub const RADIUS: f32 = 20.0;
/// The first row: rhythm at the left, Add pictures at the right.
pub const ROW: f32 = 38.0;
const UNDER_ROW: f32 = 14.0;
/// The times under the timeline.
pub const LABELS: f32 = 16.0;
pub const OVER_LABELS: f32 = 10.0;
/// Room for the sun over its day.
pub const ARC: f32 = 52.0;
/// Between the library and the first row.
const OVER_ROW: f32 = 16.0;
/// The name in poster type, and where it and its line end. The library stays below them while the window is high enough.
const TITLE: f32 = 74.0;
const HEAD: f32 = PageFrame::TOP + 105.0;
/// Between the name and its line, in shares of the name's size: room for a g.
pub const UNDER_TITLE: f32 = 0.23;
/// The lowest window has the library up to here, so there the name is smaller and close under the buttons.
const LOW: f32 = 160.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub wide: f32,
    pub high: f32,
    /// How high a picture in the timeline is.
    pub tile: f32,
    /// 0 is a row of pictures, 1 is a day.
    pub sunny: f32,
    /// How far the library is open. A spring goes a little over 1.
    pub open: f32,
    /// More room for the tiles while the row is unfolded, and under the hours for the pictures without a light.
    pub rise: f32,
    pub under: f32,
}

impl Frame {
    pub fn new(wide: f32, high: f32, sunny: f32, open: f32) -> Self {
        Self { wide, high, tile: (high * 0.125).clamp(84.0, 132.0).round(), sunny, open, rise: 0.0, under: 0.0 }
    }

    /// Where what is in the panel begins, and how wide it is.
    pub fn left(&self) -> f32 {
        INSET + PAD
    }
    pub fn room(&self) -> f32 {
        self.wide - 2.0 * self.left()
    }

    pub fn track(&self) -> f32 {
        self.tile - 26.0
    }

    /// The lower edge of the pictures.
    pub fn floor(&self) -> f32 {
        self.high - INSET - PAD - LABELS - OVER_LABELS - self.under
    }

    /// Where the tiles begin.
    pub fn ceiling(&self) -> f32 {
        self.floor() - self.tile - self.rise
    }

    pub fn row(&self) -> f32 {
        self.floor() - lerp(self.tile, self.track() + ARC, self.sunny) - self.rise - UNDER_ROW - ROW
    }

    pub fn library(&self) -> f32 {
        (self.row() - OVER_ROW - PAD - HEAD - INSET).clamp(284.0, 560.0)
    }

    pub fn top(&self) -> f32 {
        self.row() - PAD - (self.library() + OVER_ROW) * self.open.max(0.0)
    }

    /// From the bottom of the window to where the panel begins while the library is shut. What comes up for a moment stands
    /// on it, also over the open library: higher up it would lie on the name.
    pub fn over_row(&self) -> f32 {
        self.high - self.row() + PAD
    }

    /// The part of the panel over the first row, that only the library uses.
    pub fn shelf(&self) -> f32 {
        (self.row() - self.top()).max(0.0)
    }

    /// Where the name begins, and its size: it makes room for the library in a low window.
    pub fn title(&self) -> [f32; 2] {
        let low = ((HEAD - self.top()) / (HEAD - LOW)).clamp(0.0, 1.0);
        [lerp(PageFrame::TOP, 80.0, low), lerp(TITLE, 44.0, low)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_row_stays_where_it_is_while_the_library_opens() {
        let [shut, open] = [0.0, 1.0].map(|open| Frame::new(1440.0, 900.0, 0.0, open));
        assert_eq!(shut.row(), open.row());
        assert_eq!(shut.top() - open.top(), open.library() + OVER_ROW);
        assert_eq!((shut.over_row(), open.over_row()), (900.0 - shut.top(), 900.0 - shut.top()));
    }

    #[test]
    fn the_name_and_its_line_stay_over_the_library() {
        for (wide, high) in [(1060.0, 700.0), (1200.0, 760.0), (1440.0, 900.0), (1728.0, 1080.0)] {
            for sunny in [0.0, 1.0] {
                let frame = Frame::new(wide, high, sunny, 1.0);
                let [top, size] = frame.title();
                assert!(top + size * (0.775 + UNDER_TITLE) + 20.0 < frame.top(), "{wide} {high} {sunny}: {top} {size} {}", frame.top());
                assert_eq!(Frame::new(wide, high, sunny, 0.0).title(), [PageFrame::TOP, TITLE]);
            }
        }
        assert_eq!(Frame::new(1440.0, 900.0, 1.0, 1.0).title()[1], TITLE);
    }
}
