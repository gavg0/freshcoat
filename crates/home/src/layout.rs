//! Where everything on Home stands, in points from the page's top left corner.

use freshcoat_ui::lights;

use crate::Tool;

/// Between two tools, in the ground's colour.
pub const GAP: f32 = 3.0;
/// The thin row that stays at the top, with the window buttons in its middle.
pub const BAR: f32 = 2.0 * lights::LINE;
/// How far the settings button reaches.
const GEAR: f32 = 84.0;

/// The three tools side by side: one wide open, two as strips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub width: f32,
    pub height: f32,
    pub strip: f32,
    pub open: f32,
}

/// The name and the buttons of the open tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foot {
    /// Too little room beside the buttons: the name stands above them.
    pub is_above: bool,
    /// What the name may take.
    pub room: f32,
    pub name: f32,
    /// From the tool's lower edge to that of the name's box.
    pub name_bottom: f32,
}

/// What lies at the upper right of the open tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    pub right: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    /// Too low for one column.
    pub is_flat: bool,
}

impl Side {
    pub const GAP: f32 = 10.0;
    pub const PAD: f32 = 12.0;
}

impl Stage {
    pub const LEFT: f32 = 40.0;
    pub const BOTTOM: f32 = 36.0;
    pub const BUTTON: f32 = 46.0;
    const BESIDE: f32 = 300.0;

    pub fn new(width: f32, window_height: f32) -> Self {
        let height = (0.54 * window_height).round().clamp(340.0, 720.0);
        let strip = (0.189 * width).round().clamp(168.0, 420.0);
        Self { width, height, strip, open: width - 2.0 * (strip + GAP) }
    }

    /// How wide a tool is that is this much open. A little more than all of it is a spring's swing.
    pub fn wide(&self, share: f32) -> f32 {
        self.strip + (self.open - self.strip) * share
    }

    /// Left edge and width of each, for how much each is open.
    pub fn places(&self, shares: [f32; 3]) -> [(f32, f32); 3] {
        let mut left = 0.0;
        shares.map(|share| {
            let width = self.wide(share);
            let place = (left, width);
            left += width + GAP;
            place
        })
    }

    /// Where a tool begins once it is open.
    pub fn open_left(&self, tool: Tool) -> f32 {
        tool.index() as f32 * (self.strip + GAP)
    }

    /// The tool at a place, with `open` wide open and everything at rest. None outside, and on what belongs to the window.
    pub fn at(&self, x: f32, y: f32, open: Tool) -> Option<Tool> {
        let is_inside = (0.0..self.width).contains(&x) && (0.0..self.height).contains(&y);
        let is_window = y < 62.0 && (x < lights::END || x > self.width - GEAR);
        if !is_inside || is_window {
            return None;
        }
        let shares = Tool::ALL.map(|tool| f32::from(tool == open));
        let places = self.places(shares);
        Tool::ALL.into_iter().zip(places).find(|(_, (left, width))| (*left..left + width + GAP).contains(&x)).map(|(tool, _)| tool)
    }

    pub fn is_low(&self) -> bool {
        self.height < 420.0
    }

    /// `buttons` is how wide they are.
    pub fn foot(&self, buttons: f32) -> Foot {
        let name = (0.161 * self.height).clamp(56.0, 94.0);
        let beside = self.open - 2.0 * Self::LEFT - buttons - 28.0;
        if beside >= Self::BESIDE {
            // Its letters stand on the line the buttons end at.
            return Foot { is_above: false, room: beside, name, name_bottom: Self::BOTTOM - 0.11 * name };
        }
        let name = name.min(if self.is_low() { 52.0 } else { 72.0 });
        Foot { is_above: true, room: self.open - 2.0 * Self::LEFT, name, name_bottom: Self::BOTTOM + Self::BUTTON + 14.0 }
    }

    /// The Studio's two sliders and five palettes.
    pub fn panel(&self) -> Side {
        if self.is_low() {
            return Side { right: 28.0, top: 62.0, width: (self.open - 56.0).min(520.0), height: 103.0, is_flat: true };
        }
        Side { right: 28.0, top: 84.0, width: 316.0, height: 142.0, is_flat: false }
    }

    /// The Library's next three.
    pub fn next(&self) -> Side {
        let tile = if self.is_low() { 72.0 } else { 132.0 };
        let (width, picture) = (3.0 * tile + 2.0 * (Side::GAP + Side::PAD), (tile * 0.625_f32).round());
        let top = if self.is_low() { 62.0 } else { 84.0 };
        // A picture, and its time beneath.
        Side { right: 28.0, top, width, height: picture + 6.0 + 17.0 + 2.0 * Side::PAD - 3.0, is_flat: self.is_low() }
    }
}

/// The filters and the colours: a row under the tools that stays at the top once they are gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub side: f32,
    /// Little room: smaller names, filters and colours.
    pub is_tight: bool,
    pub dot: f32,
    pub gap: f32,
    pub name: f32,
    /// Between two names.
    pub apart: f32,
    /// From the window's right edge to the colours once it stays.
    pub gear: f32,
}

impl Row {
    pub const HEIGHT: f32 = 46.0;
    /// Under the tools.
    pub const UNDER: f32 = 24.0;
    const TO_WALL: f32 = 26.0;
    /// Where it stands once it stays.
    pub const STAYS: f32 = (BAR - Self::HEIGHT) / 2.0;
    /// From the window buttons to the first name.
    pub const AWAY: f32 = 20.0;

    pub fn new(width: f32) -> Self {
        let side = (width / 48.0).round().clamp(24.0, 48.0);
        if width < 1260.0 {
            let name = if width < 1000.0 { 15.0 } else { 16.0 };
            return Self { side, is_tight: true, dot: 18.0, gap: 6.0, name, apart: 9.0, gear: GEAR - 6.0 };
        }
        Self { side, is_tight: false, dot: 26.0, gap: 12.0, name: 20.0, apart: 22.0, gear: GEAR }
    }

    /// Its upper edge on the page.
    pub fn top(stage: &Stage) -> f32 {
        stage.height + Self::UNDER
    }

    pub fn wall_top(stage: &Stage) -> f32 {
        Self::top(stage) + Self::HEIGHT + Self::TO_WALL
    }

    /// Its upper edge in the window, and how much of the thin row it is.
    pub fn stand(stage: &Stage, scrolled: f32) -> (f32, f32) {
        let own = Self::top(stage) - scrolled;
        let much = 1.0 - ((own - Self::STAYS) / 170.0).clamp(0.0, 1.0);
        (own.max(Self::STAYS), much)
    }
}
