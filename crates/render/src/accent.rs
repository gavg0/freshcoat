//! macOS's accent colours and which one fits a picture. Nothing here reads or sets the Mac's own: `freshcoat-desktop` does.

use freshcoat_kit::RGB;
use objc2::rc::autoreleasepool;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::accent_match::AccentMatch;
use crate::cg::{self, Space};
use crate::{Bitmap, RenderError};

/// macOS's accent colours. The app suggests the one that fits a picture, and sets it when you ask or switched that on in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MacAccent {
    Blue,
    Purple,
    Pink,
    Red,
    Orange,
    Yellow,
    Green,
    Graphite,
}

impl MacAccent {
    pub const ALL: [Self; 8] = [Self::Blue, Self::Purple, Self::Pink, Self::Red, Self::Orange, Self::Yellow, Self::Green, Self::Graphite];

    /// macOS's number for it.
    pub const fn raw_value(self) -> i64 {
        match self {
            Self::Blue => 4,
            Self::Purple => 5,
            Self::Pink => 6,
            Self::Red => 0,
            Self::Orange => 1,
            Self::Yellow => 2,
            Self::Green => 3,
            Self::Graphite => -1,
        }
    }

    pub fn from_raw_value(raw: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|accent| accent.raw_value() == raw)
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Graphite => "Graphite",
        }
    }

    pub const fn color(self) -> RGB {
        RGB::code(match self {
            Self::Blue => 0x007AFF,
            Self::Purple => 0xA550A7,
            Self::Pink => 0xF74F9E,
            Self::Red => 0xFF5257,
            Self::Orange => 0xF7821B,
            Self::Yellow => 0xFFC600,
            Self::Green => 0x62BA46,
            Self::Graphite => 0x8C8C8C,
        })
    }

    /// The accent most of the colour in a drawn picture is near to; graphite when there is hardly any.
    pub fn fitting(picture: &Bitmap) -> Self {
        let amounts = Self::amounts(picture);
        let most = amounts.and_then(|amounts| Self::ALL.into_iter().max_by(|a, b| amounts[*a as usize].total_cmp(&amounts[*b as usize])));
        most.unwrap_or(Self::Graphite)
    }

    /// How much of a drawn picture's colour is near to each of `ALL`. None when there is hardly any.
    fn amounts(picture: &Bitmap) -> Option<[f32; 8]> {
        const WIDTH: usize = 64;
        const HEIGHT: usize = 40;
        let mut bytes = [0_u8; WIDTH * HEIGHT * 4];
        let drawn = autoreleasepool(|_| {
            let space = Space::srgb()?;
            let canvas = cg::context(&mut bytes, WIDTH, HEIGHT, 4, space.get(), cg::OPAQUE_RGBA)?;
            canvas.draw(&*picture.image()?, cg::rect(0.0, 0.0, WIDTH as f64, HEIGHT as f64));
            Ok::<(), RenderError>(())
        });
        if drawn.is_err() {
            return None;
        }
        let mut amounts = [0_f32; Self::ALL.len()];
        let mut colored = 0;
        for pixel in bytes.as_chunks::<4>().0 {
            let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(|v| f32::from(v) / 255.0);
            let lab = RGB::new(r, g, b).lab();
            let strength = lab[1].hypot(lab[2]);
            // Warm paper and cool steel stay below this.
            if strength <= 0.045 || lab[0] <= 0.2 || lab[0] >= 0.97 {
                continue;
            }
            colored += 1;
            // Squared, so a glowing shape counts for more than the tinted ground around it.
            amounts[Self::nearest(lab[2].atan2(lab[1])) as usize] += strength * strength;
        }
        // A drawing in thin blue lines is still blue: 1 % is enough.
        (colored * 100 >= WIDTH * HEIGHT).then_some(amounts)
    }

    fn nearest(hue: f32) -> Self {
        // 284° to 327°. macOS's Purple is close to magenta, so by distance alone the bluer half would come out blue.
        if (-1.326..=-0.576).contains(&hue) {
            return Self::Purple;
        }
        let away = |accent: &Self| {
            let lab = accent.color().lab();
            let d = (lab[2].atan2(lab[1]) - hue).abs();
            d.min(std::f32::consts::TAU - d)
        };
        Self::ALL
            .into_iter()
            .filter(|accent| *accent != Self::Graphite)
            .min_by(|a, b| away(a).total_cmp(&away(b)))
            .unwrap_or(Self::Graphite)
    }

    /// The text highlight colour that goes with each accent. Earlier versions of macOS wrote it along.
    pub fn highlight(self) -> &'static str {
        match self {
            Self::Blue => "0.698039 0.843137 1.000000 Blue",
            Self::Purple => "0.968627 0.831373 1.000000 Purple",
            Self::Pink => "1.000000 0.749020 0.823529 Pink",
            Self::Red => "1.000000 0.733333 0.721569 Red",
            Self::Orange => "1.000000 0.874510 0.701961 Orange",
            Self::Yellow => "1.000000 0.937255 0.690196 Yellow",
            Self::Green => "0.752941 0.964706 0.678431 Green",
            Self::Graphite => "0.847059 0.847059 0.862745 Graphite",
        }
    }
}

/// The colours somebody would name when they describe a picture: the main one and those beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Hues(u8);

impl Hues {
    /// Beside the main colour, one with this much of it counts too.
    const SHARE: f32 = 0.3;

    pub fn of(picture: &Bitmap) -> Self {
        let Some(amounts) = MacAccent::amounts(picture) else { return Self::from_iter([MacAccent::Graphite]) };
        let most = amounts.iter().copied().fold(0.0, f32::max);
        MacAccent::ALL.into_iter().filter(|accent| amounts[*accent as usize] >= most * Self::SHARE).collect()
    }

    pub fn has(self, accent: MacAccent) -> bool {
        self.0 & 1 << accent as u8 != 0
    }
}

impl FromIterator<MacAccent> for Hues {
    fn from_iter<T: IntoIterator<Item = MacAccent>>(accents: T) -> Self {
        Self(accents.into_iter().fold(0, |all, accent| all | 1 << accent as u8))
    }
}

impl Serialize for MacAccent {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(self.raw_value())
    }
}

impl<'de> Deserialize<'de> for MacAccent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = i64::deserialize(deserializer)?;
        Self::from_raw_value(raw).ok_or_else(|| de::Error::custom(format!("Not an accent: {raw}")))
    }
}

/// The accent and the text highlight colour as macOS keeps them. No accent is Multicolour, no highlight is one that follows
/// the accent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AccentSetup {
    /// `MacAccent::raw_value`, or one this version doesn't know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<i64>,
    /// "0.698039 0.843137 1.000000 Blue"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<String>,
}

impl AccentSetup {
    pub fn new(accent: Option<i64>, highlight: Option<&str>) -> Self {
        Self { accent, highlight: highlight.map(str::to_owned) }
    }

    /// You picked the highlight yourself, so it doesn't follow the accent.
    pub fn has_own_highlight(&self) -> bool {
        self.highlight.is_some() && self.highlight.as_deref() != self.accent.and_then(MacAccent::from_raw_value).map(MacAccent::highlight)
    }

    /// While an accent of the app's is up, any highlight is yours: the app never leaves another one there.
    pub fn with(&self, accent: MacAccent, after: Option<&AccentMatch>) -> Self {
        let keeps = self.has_own_highlight() || after.is_some_and(|last| last.is_up(self));
        Self { accent: Some(accent.raw_value()), highlight: self.highlight.clone().filter(|_| keeps) }
    }
}
