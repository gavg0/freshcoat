//! How large the top is and where its parts stand, for any window.

use freshcoat_kit::{Rect, Size};
use freshcoat_ui::lights;

/// All places are from the page's corner, before it is scrolled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub window: Size,
    /// The page's margin.
    pub side: f64,
    /// Between the margins.
    pub width: f64,
    /// Display, name and settings beside each other. Otherwise the settings stand under the two others.
    pub is_wide: bool,
    /// The room for the display. It is fitted into it.
    pub display: Rect,
    /// What comes next: the first of five places. The time stands under it.
    pub next: Rect,
    /// The name, its state and the buttons.
    pub words: Rect,
    /// The largest a name gets.
    pub name: f32,
    /// How large the sentence is while nothing is on.
    pub sentence: f32,
    pub settings: Rect,
    /// How many columns the settings have, and how high a row of them is.
    pub columns: usize,
    pub row: f64,
}

impl Layout {
    /// Between two of the next ones, and between buttons.
    pub const GAP: f64 = 10.0;
    /// Under one of the next ones.
    pub const TIME: f64 = 24.0;
    /// From the top's last line to the first heading.
    pub const UNDER: f64 = 64.0;
    /// The thin bar at the top edge.
    pub const BAR: f64 = 2.0 * lights::LINE as f64;
    /// Between the two columns of settings in a narrow window.
    pub const BETWEEN: f64 = 36.0;

    pub fn new(window: Size) -> Self {
        let side = (window.width / 48.0).clamp(24.0, 48.0).round();
        let width = (window.width - side * 2.0).max(1.0);
        let is_wide = window.width >= 1240.0;
        if is_wide { Self::wide(window, side, width) } else { Self::narrow(window, side, width) }
    }

    fn wide(window: Size, side: f64, width: f64) -> Self {
        let own = (window.width * 0.3125).clamp(380.0, 640.0).round();
        let display = Rect::new(side, 100.0, own, (own * 0.646).round());
        let next = Self::next(display, 25.0);
        let settings_width = (window.width * 0.324).clamp(400.0, 560.0).round();
        let settings = Rect::new(side + width - settings_width, 96.0, settings_width, 0.0);
        let left = display.max_x() + (window.width * 0.022).round();
        let words = Rect::new(left, 96.0, settings.x - left - (window.width * 0.0265).round(), next.max_y() - 96.0 + 16.0);
        let name = (window.width / 24.0).clamp(54.0, 92.0) as f32;
        Self { window, side, width, is_wide: true, display, next, words, name, sentence: name * 0.56, settings, columns: 1, row: 66.0 }
    }

    fn narrow(window: Size, side: f64, width: f64) -> Self {
        let own = (window.width * 0.4).round();
        let display = Rect::new(side, 84.0, own, (own * 0.62).round());
        let next = Self::next(display, 14.0);
        let left = display.max_x() + 26.0;
        let words = Rect::new(left, 82.0, side + width - left, next.max_y() + Self::TIME - 4.0 - 82.0);
        let name = (window.width / 19.0).clamp(44.0, 60.0) as f32;
        let settings = Rect::new(side, words.max_y() + 26.0, width, 0.0);
        Self { window, side, width, is_wide: false, display, next, words, name, sentence: name * 0.62, settings, columns: 2, row: 52.0 }
    }

    fn next(display: Rect, below: f64) -> Rect {
        let tile = (display.width - Self::GAP * 4.0) / 5.0;
        Rect::new(display.x, display.max_y() + below, tile, (tile * 0.62).round())
    }

    /// Where the top ends when its settings are this high.
    pub fn foot(&self, settings: f64) -> f64 {
        self.words.max_y().max(self.settings.y + settings)
    }

    /// The buttons stand under each other, or in one row where there is little height.
    pub fn is_stacked(&self) -> bool {
        self.is_wide
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(width: f64, height: f64) -> Layout {
        Layout::new(Size::new(width, height))
    }

    #[test]
    fn the_usual_window_is_the_sketch() {
        let own = at(1728.0, 1080.0);
        assert_eq!((own.side, own.display.x, own.display.y, own.display.width, own.display.height), (36.0, 36.0, 100.0, 540.0, 349.0));
        assert_eq!((own.next.y, own.next.width, own.next.height), (474.0, 100.0, 62.0));
        assert_eq!((own.words.x, own.name), (614.0, 72.0));
        assert_eq!(own.words.max_y(), 552.0);
        assert!(own.settings.width <= 560.0);
        assert_eq!(own.settings.max_x(), 1692.0);
    }

    #[test]
    fn nothing_overlaps_and_all_is_inside_in_any_window() {
        for width in (900..=2560).step_by(20) {
            let own = at(width.into(), 700.0);
            assert!(own.side >= 24.0 && own.side <= 48.0);
            assert!(own.display.max_x() < own.words.x, "{width}");
            assert!(own.words.width >= 290.0, "{width}: {}", own.words.width);
            assert!(own.next.y > own.display.max_y());
            assert!(own.display.width <= 640.0 && (own.settings.width <= 560.0 || !own.is_wide));
            if own.is_wide {
                assert!(own.words.max_x() < own.settings.x, "{width}");
                assert!(own.foot(66.0 * 6.0) + Layout::UNDER < 760.0, "{width}: the collections begin in the first view");
            } else {
                assert!(own.words.max_x() <= own.side + own.width && own.settings.y > own.next.max_y() + Layout::TIME);
            }
            assert!(own.settings.max_x() <= f64::from(width) - own.side);
        }
    }

    #[test]
    fn it_follows_the_window_without_steps() {
        let mut last = at(1240.0, 900.0);
        for width in 1241..=2560 {
            let own = at(width.into(), 900.0);
            assert!((own.display.width - last.display.width).abs() <= 1.0 && (own.settings.x - last.settings.x).abs() <= 2.0);
            assert!((own.words.width - last.words.width).abs() <= 4.0, "only rounding");
            last = own;
        }
    }
}
