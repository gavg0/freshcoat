use crate::{
    geometry::{Rect, Size},
    json::bits,
    palette::RGB,
};
use serde::{Deserialize, Serialize};
use std::{
    hash::{Hash, Hasher},
    sync::OnceLock,
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Upright,
}

impl Align {
    pub const ALL: [Self; 4] = [Self::Left, Self::Center, Self::Right, Self::Upright];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fill {
    #[default]
    Color,
    Invert,
    Window,
}

impl Fill {
    pub const ALL: [Self; 3] = [Self::Color, Self::Invert, Self::Window];

    pub fn title(self) -> &'static str {
        match self {
            Self::Color => "Colour",
            Self::Invert => "Invert",
            Self::Window => "Window",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TypeFace {
    Anybody,
    Didot,
    Helvetica,
    Mincho,
    Plex,
}

impl TypeFace {
    pub const ALL: [Self; 5] = [Self::Anybody, Self::Didot, Self::Helvetica, Self::Mincho, Self::Plex];

    pub fn title(self) -> &'static str {
        match self {
            Self::Anybody => "Anybody",
            Self::Didot => "Didot",
            Self::Helvetica => "Helvetica",
            Self::Mincho => "Mincho",
            Self::Plex => "Plex",
        }
    }

    /// On its button.
    pub fn specimen(self) -> &'static str {
        if self == Self::Mincho { "光" } else { "Ag" }
    }
}

/// A text layer: a poster layout and the words in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextBlock {
    pub layout: PosterLayout,
    /// The main words. Lines break where you break them.
    pub words: String,
    /// The small line some layouts carry (window, captions, upright).
    pub caption: String,
    pub face: TypeFace,
    pub align: Align,
    /// Position of the text's anchor on the display, 0…1 from the left and top. `align` says which edge it is;
    /// y is the baseline of the first line, or the top when upright.
    pub x: f32,
    pub y: f32,
    /// Letter height as a share of the display's height.
    pub size: f32,
    /// 50–150, Anybody only.
    pub width: f32,
    /// Extra space between letters, as a share of the size.
    pub spacing: f32,
    pub fill: Fill,
    /// `None` picks light or dark from what is behind the words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<RGB>,
    /// The band, disc or sheet the layout draws. `None` is off-white, or dark when a light picture shows through the words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paper: Option<RGB>,
}

impl Eq for TextBlock {}

impl Hash for TextBlock {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let numbers = [self.x, self.y, self.size, self.width, self.spacing].map(bits);
        (self.layout, &self.words, &self.caption, self.face, self.align, numbers, self.fill, self.color, self.paper).hash(state);
    }
}

impl TextBlock {
    pub fn new(layout: PosterLayout, words: impl Into<String>, face: TypeFace, x: f32, y: f32, size: f32) -> Self {
        Self {
            layout,
            words: words.into(),
            caption: String::new(),
            face,
            align: Align::Left,
            x,
            y,
            size,
            width: 100.0,
            spacing: 0.0,
            fill: Fill::Color,
            color: None,
            paper: None,
        }
    }

    /// Made smaller until the words fit the layout on the narrowest display there is (a MacBook's 1.55 : 1).
    pub fn fitted(&self) -> Self {
        let mut copy = self.clone();
        let room = self.layout.room();
        for _ in 0..3 {
            let area = copy.frame(Size::new(1547.0, 1000.0));
            if !(area.width > 0.0 && area.height > 0.0) {
                return self.clone();
            }
            let scale = (room.width / area.width).min(room.height / area.height);
            if scale >= 0.995 {
                break;
            }
            copy.size *= scale as f32;
        }
        copy
    }

    /// The box around the main words on a display of this size, in shares, y down. For selection handles.
    pub fn frame(&self, size: Size) -> Rect {
        let items = self.items(RGB::LIGHT, RGB::LIGHT);
        items.iter().find(|item| matches!(item.mark, Mark::Text { .. })).map_or(Rect::ZERO, |words| words.frame(size))
    }

    /// `auto` is the colour the words or the sheet around them pick for themselves; `accent` a strong colour of the picture.
    pub fn items(&self, auto: RGB, accent: RGB) -> Vec<InkItem> {
        use PosterLayout as L;
        let is_window = self.fill == Fill::Window;
        let ink = self.color.unwrap_or(auto);
        let sheet = self.paper.unwrap_or(if is_window { auto } else { RGB::LIGHT });
        let mut out = Vec::new();
        if is_window {
            out.push(InkItem::new(Mark::Bar(1.0, 1.0), 0.0, 0.0, sheet));
        } else if self.layout == L::Band {
            out.push(InkItem::new(Mark::Bar(1.0, 0.26), 0.0, 0.74, sheet));
        } else if self.layout == L::Disc {
            out.push(InkItem { size: 0.33, ..InkItem::new(Mark::Disc, 0.5, 0.48, sheet) });
        }
        let color = if self.fill == Fill::Invert {
            RGB::new(1.0, 1.0, 1.0)
        } else if self.layout == L::Band {
            self.color.unwrap_or(accent)
        } else {
            ink
        };
        let medium = matches!(self.layout, L::Band | L::Captions);
        out.push(InkItem {
            size: self.size,
            align: self.align,
            width: self.width,
            spacing: self.spacing,
            lead: if self.size < 0.05 { 1.35 } else { 0.93 },
            cuts: is_window,
            ..InkItem::new(Mark::Text { text: self.words.clone(), face: self.face, medium }, self.x, self.y, color)
        });
        let quiet = match (is_window, sheet.lightness() > 0.55) {
            (true, true) => RGB::DARK,
            (true, false) => RGB::LIGHT,
            (false, _) => ink,
        };
        let place = match self.layout {
            L::Window => Some((0.04, 0.075)),
            L::Upright => Some((0.04, 0.945)),
            L::Captions => Some((0.36, 0.075)),
            _ => None,
        };
        if let Some((x, y)) = place.filter(|_| !self.caption.is_empty()) {
            let mark = Mark::Text { text: self.caption.clone(), face: TypeFace::Helvetica, medium: true };
            out.push(InkItem { size: 0.0155, lead: 1.35, ..InkItem::new(mark, x, y, quiet) });
        }
        if self.layout == L::Captions {
            out.push(InkItem::new(Mark::Bar(0.92, 0.0016), 0.04, 0.9, quiet));
        }
        out
    }
}

/// The text tray, in order. Picking one fills a `TextBlock`; everything stays adjustable after.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PosterLayout {
    Stacked,
    Cropped,
    Centre,
    Window,
    Upright,
    Disc,
    Band,
    Inverted,
    Captions,
    Footer,
}

impl PosterLayout {
    pub const ALL: [Self; 10] = [
        Self::Stacked,
        Self::Cropped,
        Self::Centre,
        Self::Window,
        Self::Upright,
        Self::Disc,
        Self::Band,
        Self::Inverted,
        Self::Captions,
        Self::Footer,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Stacked => "Stacked",
            Self::Cropped => "Cropped",
            Self::Centre => "Centre",
            Self::Window => "Window",
            Self::Upright => "Upright",
            Self::Disc => "Disc",
            Self::Band => "Band",
            Self::Inverted => "Inverted",
            Self::Captions => "Captions",
            Self::Footer => "Footer",
        }
    }

    /// The layout with these words, small enough that they fit. `None` keeps the layout's own.
    pub fn block(self, words: Option<&str>, caption: Option<&str>) -> TextBlock {
        self.filled(words, caption).fitted()
    }

    /// The largest share of the display the words may take.
    pub fn room(self) -> Size {
        match self {
            Self::Stacked | Self::Band => Size::new(0.94, 0.96),
            // A little over the edge is the point.
            Self::Cropped => Size::new(1.08, 1.0),
            Self::Centre | Self::Inverted | Self::Footer => Size::new(0.88, 0.9),
            Self::Window => Size::new(0.94, 1.0),
            Self::Upright => Size::new(0.5, 0.8),
            Self::Disc => Size::new(0.3, 0.56),
            Self::Captions => Size::new(0.3, 0.8),
        }
    }

    fn filled(self, words: Option<&str>, caption: Option<&str>) -> TextBlock {
        use TypeFace::*;
        let word = words.map(str::trim).filter(|word| !word.is_empty());
        let small = caption.filter(|caption| !caption.is_empty());
        let upper = |own: &str| word.unwrap_or(own).to_uppercase();
        match self {
            Self::Stacked => TextBlock::new(self, upper("Slow\nHalo"), Anybody, 0.03, 0.52, 0.44),
            Self::Cropped => TextBlock { width: 120.0, ..TextBlock::new(self, upper("Slow"), Anybody, -0.012, 0.955, 0.60) },
            Self::Centre => {
                TextBlock { align: Align::Center, spacing: -0.02, ..TextBlock::new(self, word.unwrap_or("Halo"), Didot, 0.5, 0.62, 0.40) }
            }
            Self::Window => TextBlock {
                caption: small.unwrap_or("Halo").to_owned(),
                align: Align::Center,
                fill: Fill::Window,
                ..TextBlock::new(self, word.unwrap_or("光"), Mincho, 0.5, 0.93, 1.02)
            },
            Self::Upright => TextBlock {
                caption: small.unwrap_or("Slow Halo").to_owned(),
                align: Align::Upright,
                ..TextBlock::new(self, word.unwrap_or("静かな光"), Mincho, 0.90, 0.10, 0.125)
            },
            Self::Disc => {
                let block = match word {
                    // Letters stacked one by one read badly, so words of ours lie across the disc.
                    Some(word) if word.chars().all(|c| (c as u32) < 0x2E80) => {
                        let lines = word.replace(' ', "\n");
                        let size: f32 = 0.15;
                        let count = lines.split('\n').filter(|line| !line.is_empty()).count();
                        let below = (count.max(1) - 1) as f32 * size * 0.93;
                        let y = 0.48 + (size * 0.7 - below) / 2.0;
                        TextBlock { align: Align::Center, ..TextBlock::new(self, lines, Didot, 0.5, y, size) }
                    }
                    word => TextBlock {
                        align: Align::Upright,
                        ..TextBlock::new(self, word.unwrap_or("静かな光"), Mincho, 0.5, 0.21, 0.115)
                    },
                };
                TextBlock { color: Some(RGB::DARK), paper: Some(RGB::LIGHT), ..block }
            }
            Self::Band => {
                TextBlock { spacing: -0.045, ..TextBlock::new(self, word.unwrap_or("Slow hours"), Helvetica, 0.035, 0.955, 0.20) }
            }
            Self::Inverted => TextBlock {
                align: Align::Center,
                spacing: -0.04,
                fill: Fill::Invert,
                ..TextBlock::new(self, word.unwrap_or("Halo"), Helvetica, 0.5, 0.66, 0.56)
            },
            Self::Captions => TextBlock {
                caption: small.unwrap_or(if word.is_none() { "One picture\nsix lights" } else { "" }).to_owned(),
                ..TextBlock::new(self, word.unwrap_or("Slow Halo"), Helvetica, 0.04, 0.075, 0.0155)
            },
            Self::Footer => {
                TextBlock { align: Align::Center, spacing: 0.62, ..TextBlock::new(self, upper("Slow hour"), Helvetica, 0.5, 0.93, 0.042) }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Text {
        text: String,
        face: TypeFace,
        medium: bool,
    },
    /// Width and height as shares of the display.
    Bar(f32, f32),
    Disc,
}

/// What a text layer draws, in display shares. The renderer turns these into an ink texture.
#[derive(Clone, Debug, PartialEq)]
pub struct InkItem {
    pub mark: Mark,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub align: Align,
    pub color: RGB,
    pub width: f32,
    pub spacing: f32,
    pub lead: f32,
    /// Cuts a hole into what is already drawn.
    pub cuts: bool,
}

/// Where an item's words sit on a display of this size, in shares, y down.
pub type Measure = fn(&InkItem, Size) -> Rect;

static MEASURE: OnceLock<Measure> = OnceLock::new();

/// Gives the kit the real measure (CoreText, from the renderer). The first one stays.
pub fn set_measure(measure: Measure) {
    let _ = MEASURE.set(measure);
}

impl InkItem {
    pub fn new(mark: Mark, x: f32, y: f32, color: RGB) -> Self {
        Self { mark, x, y, size: 0.0, align: Align::Left, color, width: 100.0, spacing: 0.0, lead: 0.95, cuts: false }
    }

    pub fn frame(&self, size: Size) -> Rect {
        MEASURE.get().copied().unwrap_or(estimate)(self, size)
    }
}

/// Stands in for the real measure where nothing draws: average letter widths, a little on the wide side.
fn estimate(item: &InkItem, size: Size) -> Rect {
    let Mark::Text { text, face, medium: _ } = &item.mark else { return Rect::ZERO };
    let points = (f64::from(item.size) * size.height).max(0.5);
    let (letter, cap) = match face {
        TypeFace::Anybody => (0.0072 * f64::from(item.width), 0.72),
        TypeFace::Didot => (0.56, 0.7),
        TypeFace::Helvetica => (0.6, 0.72),
        TypeFace::Mincho => (0.6, 0.78),
        TypeFace::Plex => (0.6, 0.7),
    };
    let spacing = f64::from(item.spacing);
    let (x, y) = (f64::from(item.x) * size.width, f64::from(item.y) * size.height);
    let lines: Vec<&str> = text.split('\n').collect();
    let area = if item.align == Align::Upright {
        let rows = lines.iter().map(|line| line.graphemes(true).count()).max().unwrap_or(0) as f64;
        let width = points * (1.0 + 1.5 * (lines.len() - 1) as f64);
        Rect::new(x + points / 2.0 - width, y, width, rows * points * (1.06 + spacing))
    } else {
        let width = |line: &str| {
            let letters: f64 = line.graphemes(true).map(|g| if g.chars().any(|c| c as u32 >= 0x2E80) { 1.0 } else { letter }).sum();
            (letters + spacing * (line.graphemes(true).count().max(1) - 1) as f64).max(0.0) * points
        };
        let widest = lines.iter().map(|line| width(line)).fold(0.0, f64::max);
        let shift = match item.align {
            Align::Right => widest,
            Align::Center => widest / 2.0,
            _ => 0.0,
        };
        let below = (lines.len() - 1) as f64 * points * f64::from(item.lead);
        Rect::new(x - shift, y - cap * points, widest, cap * points + below)
    };
    Rect::new(area.x / size.width, area.y / size.height, area.width / size.width, area.height / size.height)
}
