use freshcoat_kit::{Rect, Size};
use freshcoat_model::PageFrame;
use freshcoat_ui::{Follow, SNAPPY};
use gpui::Window;

/// Where the panels, the tray and the stage go in a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub window: Size,
    pub panel: f32,
    /// How high the tray's tiles are.
    pub tile: f32,
    /// The space between the panels, above the switch between displays.
    pub room: Rect,
    /// The whole display inside it.
    pub stage: Rect,
    pub switch: f32,
}

impl Plan {
    pub const MARGIN: f32 = 20.0;
    pub const TOP: f32 = PageFrame::BAR.0 + PageFrame::BAR.1 + 18.0;

    pub fn new(window: Size, aspect: f64, has_switch: bool) -> Self {
        let is_small = window.width < 1300.0 || window.height < 860.0;
        let (panel, tile, switch) = if is_small { (252.0, 60.0, 34.0) } else { (276.0, 88.0, 54.0) };
        let (margin, top) = (f64::from(Self::MARGIN), f64::from(Self::TOP));
        let x = margin + f64::from(panel) + margin;
        // Tiles, names and the air around them.
        let below = if has_switch { 14.0 + f64::from(switch) + 7.0 + 16.0 + 14.0 } else { margin };
        let bottom = window.height - margin - f64::from(Self::tray_of(tile)) - below;
        let room = Rect::new(x, top, (window.width - 2.0 * x).max(100.0), (bottom - top).max(100.0));
        let width = room.width.min(room.height * aspect);
        let height = width / aspect;
        let stage = Rect::new(room.mid_x() - width / 2.0, room.mid_y() - height / 2.0, width, height);
        Self { window, panel, tile, room, stage, switch }
    }

    fn tray_of(tile: f32) -> f32 {
        16.0 + 32.0 + 14.0 + tile + 26.0 + 16.0
    }

    pub fn tray(&self) -> f32 {
        Self::tray_of(self.tile)
    }

    /// How high the panels may get.
    pub fn most(&self) -> f32 {
        self.window.height as f32 - Self::TOP - self.tray() - 2.0 * Self::MARGIN
    }
}

/// The picture on its way between the whole window and a display's shape.
pub struct Travel {
    sides: [Follow; 4],
    staged: Follow,
    window: Size,
}

impl Travel {
    pub fn new() -> Self {
        Self { sides: [0.0; 4].map(|at| Follow::new(at, SNAPPY)), staged: Follow::new(0.0, SNAPPY), window: Size::default() }
    }

    /// Where the picture is in this frame, and how far it stands back, 0…1.
    pub fn now(&mut self, to: Rect, is_staged: bool, size: Size, window: &Window) -> (Rect, f32) {
        // A window that is pulled larger has its picture with it.
        let jumps = self.window != size;
        self.window = size;
        let targets = [to.x, to.y, to.width, to.height].map(|side| side as f32);
        for (side, target) in self.sides.iter_mut().zip(targets) {
            if jumps { side.snap(target) } else { side.to(target) }
        }
        let is_staged = f32::from(is_staged);
        if jumps {
            self.staged.snap(is_staged)
        } else {
            self.staged.to(is_staged)
        }
        let [x, y, width, height] = self.sides.each_mut().map(|side| f64::from(side.now(window)));
        (Rect::new(x, y, width.max(1.0), height.max(1.0)), self.staged.now(window).clamp(0.0, 1.0))
    }
}
