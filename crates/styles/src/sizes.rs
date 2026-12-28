//! How large everything is in a window of this size. Whole rows always fit between the band and the collection, so one round of
//! new pictures is one look.

use gpui::Window;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sizes {
    pub width: f32,
    pub height: f32,
    pub is_small: bool,
    pub side: f32,
    pub gap: f32,
    /// The row with "More pictures".
    pub tools: f32,
    /// The collection at the bottom, and the room inside it.
    pub tray: f32,
    pub pad: f32,
    /// How many tiles one round has, across and down, and how large each is.
    pub across: usize,
    pub down: usize,
    pub tile: (f32, f32),
    /// The strips once a style is picked.
    pub band: f32,
    pub title: f32,
    pub title_y: f32,
    pub lead: f32,
    pub lead_y: f32,
    /// The strips before that.
    pub strips_y: f32,
    pub strips: f32,
    /// The picture in every strip. The strip shows as much of its middle as it is wide.
    pub picture: f32,
    /// The row "Or like one of yours": how high its pictures are, and what is under them.
    pub own: f32,
    pub own_end: f32,
    pub thumb: (f32, f32),
    /// The own mix: one part of it, and the whole.
    pub part: (f32, f32),
    pub desk: f32,
}

/// Under a tile that is as high as one, and between the collection and the window's edge.
pub const EDGE: f32 = 14.0;
/// Above the first row of the wall.
pub const TOP: f32 = 6.0;
/// A picture on the wall, width by height.
pub const TILE: f32 = 1.6;

impl Sizes {
    pub fn of(window: &Window) -> Self {
        let size = window.viewport_size();
        Self::new(size.width.into(), size.height.into())
    }

    pub fn new(width: f32, height: f32) -> Self {
        let is_small = width < 1100.0;
        let is_low = height < 660.0;
        let side = (width * 0.0208).clamp(24.0, 44.0).round();
        let gap = if is_small { 10.0 } else { 14.0 };
        let tools = if is_low { 50.0 } else { 62.0 };
        let pad = if is_low { 10.0 } else { 14.0 };
        let tray = (height * 0.1245).clamp(80.0, 128.0).round();
        let least = (height * 0.15).clamp(96.0, 150.0);
        let tile = |across: usize| (width - 2.0 * side - (across - 1) as f32 * gap) / across as f32 / TILE;
        let taken = |high: f32, down: f32| tools + TOP + down * (high + gap) + tray + EDGE;
        let across = (5..9).find(|across| height - taken(tile(*across), 3.0) >= least).unwrap_or(9);
        let high = tile(across);
        // A tall window has room for more rows.
        let more = ((height - taken(high, 3.0) - least.max(height * 0.17)) / (high + gap)).floor().max(0.0);
        let down = 3 + more as usize;
        let band = (height - taken(high, down as f32)).clamp(least, 240.0).round();

        let title = (width * 0.064).clamp(54.0, 118.0).round();
        // Its tall letters stay clear of the way back.
        let title_y = (58.0 + height * 0.018 + title * 0.16).round();
        let lead = if is_small { 15.0 } else { 18.0 };
        // Capitals end well above the box a line of text would have.
        let lead_y = title_y + (title * 0.775).round() + if is_small { 10.0 } else { 16.0 };
        let strips_y = lead_y + (lead * 1.35_f32).round() + if is_small { 18.0 } else { 26.0 };
        let own = (height * 0.092).clamp(54.0, 104.0).round();
        let own_end = if is_small { 18.0 } else { 26.0 };
        let under = if is_small { 18.0 } else { 54.0 };
        let strips = (height - strips_y - under - (own + 55.0) - own_end).round().max(band + 20.0);

        let thumb = tray - 2.0 * pad;
        let part = match width {
            width if width < 1100.0 => (44.0, 30.0),
            width if width < 1600.0 => (64.0, 41.0),
            _ => (80.0, 51.0),
        };
        Self {
            width,
            height,
            is_small,
            side,
            gap,
            tools,
            tray,
            pad,
            across,
            down,
            tile: (high * TILE, high),
            band,
            title,
            title_y,
            lead,
            lead_y,
            strips_y,
            strips,
            picture: (width * 0.47).round(),
            own,
            own_end,
            thumb: ((thumb * TILE).round(), thumb),
            part,
            desk: if is_small { 58.0 } else { 64.0 } + 2.0 * part.1,
        }
    }

    /// The pictures of one round.
    pub fn count(&self) -> usize {
        self.across * self.down
    }

    /// Between the tools and the window's edge: what can be seen of the wall. The collection lies over its end.
    pub fn sight(&self) -> f32 {
        self.height - self.band - self.tools
    }

    /// How wide the name of a poster runs while there is room.
    pub fn stretch(&self) -> f32 {
        if self.is_small { 120.0 } else { 135.0 }
    }

    pub fn name_room(&self) -> f32 {
        if self.is_small { 184.0 } else { 262.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: [(f32, f32); 9] = [
        (900.0, 600.0),
        (1060.0, 700.0),
        (1280.0, 720.0),
        (1440.0, 900.0),
        (1728.0, 1080.0),
        (1728.0, 1117.0),
        (1920.0, 1200.0),
        (2560.0, 1080.0),
        (2560.0, 1440.0),
    ];

    #[test]
    fn whole_rows_fit_between_the_band_and_the_collection() {
        for (width, height) in WINDOWS {
            let sizes = Sizes::new(width, height);
            let rows = sizes.down as f32 * sizes.tile.1 + (sizes.down - 1) as f32 * sizes.gap;
            let room = sizes.sight() - TOP - sizes.tray - EDGE;
            assert!(rows <= room + 0.5, "{width}x{height}: {rows} in {room}");
            assert!(room - rows < sizes.tile.1 + sizes.gap, "{width}x{height}: another row would fit");
            let across = sizes.across as f32 * sizes.tile.0 + (sizes.across - 1) as f32 * sizes.gap;
            assert!((across - (width - 2.0 * sizes.side)).abs() < 0.5);
            assert!((12..=36).contains(&sizes.count()), "{width}x{height}: {}", sizes.count());
        }
        assert_eq!((Sizes::new(1728.0, 1080.0).across, Sizes::new(1728.0, 1080.0).down), (5, 3));
    }

    #[test]
    fn what_stands_under_each_other_does_not_touch() {
        for (width, height) in WINDOWS {
            let sizes = Sizes::new(width, height);
            assert!(sizes.title_y >= 63.0, "the way back ends above the title");
            assert!(sizes.lead_y >= sizes.title_y + sizes.title * 0.7);
            assert!(sizes.strips_y > sizes.lead_y + sizes.lead);
            let own = height - sizes.own_end - 26.0 - sizes.own - 30.0;
            assert!(sizes.strips_y + sizes.strips <= own, "{width}x{height}");
            assert!(sizes.strips > sizes.band);
        }
    }
}
