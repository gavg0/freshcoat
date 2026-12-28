use serde::{Deserialize, Serialize};

/// A display's exact pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PixelSize {
    pub width: u32,
    pub height: u32,
}

impl PixelSize {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width: width.max(1), height: height.max(1) }
    }

    /// A size in points, drawn at `scale` pixels a point.
    pub fn scaled_from(size: Size, scale: f64) -> Self {
        Self::new((size.width * scale).round() as u32, (size.height * scale).round() as u32)
    }

    pub fn aspect(&self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }

    pub fn size(&self) -> Size {
        Size::new(self.width.into(), self.height.into())
    }

    pub fn text(&self) -> String {
        format!("{} × {}", self.width, self.height)
    }

    /// The same shape with this many pixels in height.
    pub fn scaled(&self, height: u32) -> Self {
        Self::new((self.aspect() * f64::from(height)).round() as u32, height)
    }
}

/// `CGSize`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// `CGRect`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0, 0.0);

    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    pub fn min_x(&self) -> f64 {
        self.x
    }

    pub fn min_y(&self) -> f64 {
        self.y
    }

    pub fn max_x(&self) -> f64 {
        self.x + self.width
    }

    pub fn max_y(&self) -> f64 {
        self.y + self.height
    }

    pub fn mid_x(&self) -> f64 {
        self.x + self.width / 2.0
    }

    pub fn mid_y(&self) -> f64 {
        self.y + self.height / 2.0
    }

    pub fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    pub fn union(&self, other: &Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self::new(x, y, self.max_x().max(other.max_x()) - x, self.max_y().max(other.max_y()) - y)
    }
}

/// A connected display: what it is called and the exact pixels a picture is drawn at.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayInfo {
    /// The display's UUID, the same after replugging.
    pub id: String,
    pub name: String,
    pub size: PixelSize,
    /// In points, for drawing the displays at their real relative size and place. y goes up, as in AppKit.
    pub frame: Rect,
    pub is_built_in: bool,
    pub has_notch: bool,
    pub is_main: bool,
}

impl DisplayInfo {
    pub fn new(id: impl Into<String>, name: impl Into<String>, size: PixelSize, frame: Rect) -> Self {
        Self { id: id.into(), name: name.into(), size, frame, is_built_in: false, has_notch: false, is_main: false }
    }
}
