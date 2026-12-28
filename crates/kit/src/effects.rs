use crate::catalog::{Param, ParamStyle::*, param};
use crate::own::Own;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// The Studio's tray tabs, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tray {
    Shape,
    Colours,
    Glass,
    Print,
    Ascii,
    Bend,
    Light,
    Text,
}

impl Tray {
    pub const ALL: [Self; 8] = [Self::Shape, Self::Colours, Self::Glass, Self::Print, Self::Ascii, Self::Bend, Self::Light, Self::Text];

    pub fn title(self) -> &'static str {
        match self {
            Self::Shape => "Shape",
            Self::Colours => "Colours",
            Self::Glass => "Glass",
            Self::Print => "Print",
            Self::Ascii => "ASCII",
            Self::Bend => "Bend",
            Self::Light => "Light",
            Self::Text => "Text",
        }
    }

    pub fn effects(self) -> Vec<EffectKind> {
        EffectKind::all().into_iter().filter(|kind| kind.tray() == self).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EffectKind {
    Reeded,
    GlassBlocks,
    Frost,
    Dots,
    Dither,
    Lines,
    Engraving,
    Stipple,
    Riso,
    Spray,
    FallOut,
    Streaks,
    Paper,
    Recolour,
    Ascii,
    Swirl,
    Stretch,
    Mirror,
    Shards,
    Slices,
    Split,
    Bloom,
    Text,
    /// From a file.
    Own(Own),
}

impl EffectKind {
    /// The included ones.
    pub const ALL: [Self; 23] = [
        Self::Reeded,
        Self::GlassBlocks,
        Self::Frost,
        Self::Dots,
        Self::Dither,
        Self::Lines,
        Self::Engraving,
        Self::Stipple,
        Self::Riso,
        Self::Spray,
        Self::FallOut,
        Self::Streaks,
        Self::Paper,
        Self::Recolour,
        Self::Ascii,
        Self::Swirl,
        Self::Stretch,
        Self::Mirror,
        Self::Shards,
        Self::Slices,
        Self::Split,
        Self::Bloom,
        Self::Text,
    ];

    /// With those from files.
    pub fn all() -> Vec<Self> {
        let own = Own::all().into_iter().filter(|file| file.is_effect).map(|file| Self::Own(file.own));
        Self::ALL.into_iter().chain(own).collect()
    }

    pub fn own(self) -> Option<Own> {
        if let Self::Own(own) = self { Some(own) } else { None }
    }

    /// The one with this `raw_value`. One from a file doesn't have to be here.
    pub fn named(raw: &str) -> Option<Self> {
        let own = || raw.strip_prefix(Own::MARK).and_then(Own::checked).map(Self::Own);
        Self::ALL.into_iter().find(|kind| kind.raw_value() == raw).or_else(own)
    }

    /// As it is in the documents.
    pub fn raw_value(self) -> &'static str {
        match self {
            Self::Reeded => "reeded",
            Self::GlassBlocks => "glassBlocks",
            Self::Frost => "frost",
            Self::Dots => "dots",
            Self::Dither => "dither",
            Self::Lines => "lines",
            Self::Engraving => "engraving",
            Self::Stipple => "stipple",
            Self::Riso => "riso",
            Self::Spray => "spray",
            Self::FallOut => "fallOut",
            Self::Streaks => "streaks",
            Self::Paper => "paper",
            Self::Recolour => "recolour",
            Self::Ascii => "ascii",
            Self::Swirl => "swirl",
            Self::Stretch => "stretch",
            Self::Mirror => "mirror",
            Self::Shards => "shards",
            Self::Slices => "slices",
            Self::Split => "split",
            Self::Bloom => "bloom",
            Self::Text => "text",
            Self::Own(own) => own.word(),
        }
    }

    /// Its number in the shader.
    pub fn kernel(self) -> i32 {
        match self {
            Self::Reeded => 0,
            Self::GlassBlocks => 1,
            Self::Frost => 2,
            Self::Dots => 3,
            Self::Dither => 4,
            Self::Lines => 5,
            Self::Split => 6,
            Self::Swirl => 7,
            Self::Stretch => 8,
            Self::Mirror => 9,
            Self::Bloom => 10,
            Self::Shards => 11,
            Self::Slices => 12,
            Self::Ascii => 13,
            Self::Spray => 14,
            Self::Stipple => 15,
            Self::FallOut => 16,
            Self::Engraving => 17,
            Self::Riso => 18,
            Self::Paper => 19,
            Self::Streaks => 20,
            Self::Recolour => 21,
            Self::Text => 22,
            Self::Own(_) => 99,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Reeded => "Reeded glass",
            Self::GlassBlocks => "Glass blocks",
            Self::Frost => "Frost",
            Self::Dots => "Dots",
            Self::Dither => "Dither",
            Self::Lines => "Lines",
            Self::Engraving => "Engraving",
            Self::Stipple => "Stipple",
            Self::Riso => "Riso",
            Self::Spray => "Spray",
            Self::FallOut => "Fall out",
            Self::Streaks => "Streaks",
            Self::Paper => "Paper",
            Self::Recolour => "Recolour",
            Self::Ascii => "ASCII",
            Self::Swirl => "Swirl",
            Self::Stretch => "Stretch",
            Self::Mirror => "Mirror",
            Self::Shards => "Shards",
            Self::Slices => "Slices",
            Self::Split => "Colour split",
            Self::Bloom => "Bloom",
            Self::Text => "Text",
            Self::Own(own) => own.title(),
        }
    }

    pub fn tray(self) -> Tray {
        match self {
            Self::Reeded | Self::GlassBlocks | Self::Frost => Tray::Glass,
            Self::Dots
            | Self::Dither
            | Self::Lines
            | Self::Engraving
            | Self::Stipple
            | Self::Riso
            | Self::Spray
            | Self::FallOut
            | Self::Streaks
            | Self::Paper
            | Self::Recolour => Tray::Print,
            Self::Ascii => Tray::Ascii,
            Self::Swirl | Self::Stretch | Self::Mirror | Self::Shards | Self::Slices => Tray::Bend,
            Self::Split | Self::Bloom => Tray::Light,
            Self::Text => Tray::Text,
            Self::Own(own) => own.file().map_or(Tray::Glass, |file| file.tray),
        }
    }

    pub fn params(self) -> &'static [Param] {
        match self {
            Self::Reeded => {
                const {
                    &[
                        param("count", "Reeds", 4.0..=50.0, 15.0, Whole, 1).lucky(9.0..=30.0),
                        param("amount", "Bend", 0.1..=0.9, 0.54, Percent, 0).lucky(0.4..=0.7),
                        param("angle", "Angle", -90.0..=90.0, 0.0, Degrees, 2).lucky(-35.0..=35.0),
                    ]
                }
            }
            Self::GlassBlocks => {
                const {
                    &[
                        param("count", "Blocks", 3.0..=16.0, 6.0, Whole, 1).lucky(4.0..=9.0),
                        param("amount", "Bend", 0.1..=0.9, 0.55, Percent, 0).lucky(0.45..=0.65),
                        param("angle", "Angle", 0.0..=45.0, 0.0, Degrees, 2).lucky(0.0..=0.0),
                    ]
                }
            }
            Self::Frost => const { &[param("amount", "Frost", 0.05..=1.0, 0.4, Percent, 0).lucky(0.2..=0.6)] },
            Self::Dots => {
                const {
                    &[
                        param("count", "Rows", 20.0..=180.0, 80.0, Whole, 1).lucky(50.0..=110.0),
                        param("amount", "Size", 0.4..=1.1, 0.85, Percent, 0).lucky(0.75..=0.9),
                        param("angle", "Angle", 0.0..=90.0, 30.0, Degrees, 2).lucky(0.0..=45.0),
                        param("ground", "Ground", 0.0..=1.0, 0.6, Percent, 3).lucky(0.6..=0.6),
                    ]
                }
            }
            Self::Dither => {
                const {
                    &[
                        param("count", "Rows", 80.0..=500.0, 240.0, Whole, 1).lucky(160.0..=300.0),
                        param("amount", "Brightness", 0.3..=0.75, 0.52, Percent, 0).lucky(0.48..=0.56),
                        param("levels", "Levels", 2.0..=12.0, 6.0, Whole, 3).lucky(5.0..=8.0),
                    ]
                }
            }
            Self::Lines => {
                const {
                    &[
                        param("count", "Lines", 30.0..=180.0, 80.0, Whole, 1).lucky(60.0..=120.0),
                        param("amount", "Bend", 0.0..=1.0, 0.7, Percent, 0).lucky(0.5..=0.8),
                        param("angle", "Angle", -90.0..=90.0, 0.0, Degrees, 2).lucky(-20.0..=20.0),
                    ]
                }
            }
            Self::Engraving => {
                const {
                    &[
                        param("count", "Lines", 50.0..=180.0, 100.0, Whole, 1).lucky(80.0..=130.0),
                        param("amount", "Contrast", 0.2..=1.4, 0.85, Percent, 0).lucky(0.7..=1.0),
                        param("angle", "Angle", -90.0..=90.0, 0.0, Degrees, 2).lucky(-15.0..=15.0),
                        param("waves", "Waves", 0.0..=2.0, 1.0, Percent, 3).lucky(0.7..=1.4),
                    ]
                }
            }
            Self::Stipple => {
                const {
                    &[
                        param("count", "Rows", 60.0..=260.0, 160.0, Whole, 1).lucky(130.0..=190.0),
                        param("amount", "Ink", 0.4..=1.3, 1.0, Percent, 0).lucky(1.0..=1.0),
                        param("scatter", "Scatter", 0.0..=1.0, 0.75, Percent, 2).lucky(0.75..=0.75),
                    ]
                }
            }
            Self::Riso => {
                const {
                    &[
                        param("count", "Rows", 60.0..=240.0, 135.0, Whole, 1).lucky(110.0..=160.0),
                        param("amount", "Misprint", 0.0..=2.5, 1.0, Percent, 0).lucky(1.0..=1.0),
                        param("worn", "Worn ink", 0.0..=1.0, 0.8, Percent, 3).lucky(0.8..=0.8),
                    ]
                }
            }
            Self::Spray => {
                const {
                    &[
                        param("amount", "Spread", 0.1..=2.0, 0.8, Percent, 0).lucky(0.6..=1.2),
                        param("grain", "Grain", 0.0..=2.0, 1.0, Percent, 1).lucky(1.0..=1.0),
                    ]
                }
            }
            Self::FallOut => {
                const {
                    &[
                        param("count", "Columns", 80.0..=280.0, 190.0, Whole, 1).lucky(160.0..=220.0),
                        param("amount", "Reach", 0.2..=1.3, 0.8, Percent, 0).lucky(0.6..=1.0),
                        param("angle", "Direction", 0.0..=360.0, 0.0, Degrees, 2).lucky(0.0..=0.0),
                        param("melt", "Melt", 0.0..=1.0, 1.0, Percent, 3).lucky(1.0..=1.0),
                    ]
                }
            }
            Self::Streaks => {
                const {
                    &[
                        param("count", "Bands", 6.0..=50.0, 18.0, Whole, 1).lucky(12.0..=26.0),
                        param("amount", "Length", 0.1..=1.3, 1.0, Percent, 0).lucky(1.0..=1.0),
                        param("angle", "Angle", -90.0..=90.0, 0.0, Degrees, 2).lucky(0.0..=0.0),
                        param("side", "Side", 0.0..=1.0, 0.0, Choice(&["Right", "Left"]), 3),
                    ]
                }
            }
            Self::Paper => {
                const {
                    &[
                        param("amount", "Wear", 0.1..=1.2, 0.8, Percent, 0).lucky(0.8..=0.8),
                        param("fold", "Folds", 0.0..=1.0, 0.0, Choice(&["Off", "On"]), 3),
                    ]
                }
            }
            Self::Recolour => {
                const {
                    &[
                        param("amount", "Amount", 0.0..=1.0, 1.0, Percent, 0).lucky(1.0..=1.0),
                        param("contrast", "Contrast", -0.4..=1.2, 0.2, Percent, 1).lucky(0.1..=0.4),
                        param("shift", "Brightness", -0.4..=0.4, 0.0, Percent, 2).lucky(-0.05..=0.05),
                    ]
                }
            }
            Self::Ascii => {
                const {
                    &[
                        param("rows", "Rows", 16.0..=140.0, 52.0, Whole, 0).lucky(48.0..=80.0),
                        param("outlines", "Outlines", 0.0..=1.0, 0.4, Percent, 5).lucky(0.0..=0.6),
                        param("contrast", "Contrast", 0.5..=2.0, 1.1, Percent, 4).lucky(1.0..=1.2),
                        param("behind", "Picture behind", 0.0..=0.9, 0.35, Percent, 2).lucky(0.3..=0.55),
                        param("ink", "Ink", 0.0..=2.0, 0.0, Choice(&["Picture", "Two inks", "On paper"]), 1),
                    ]
                }
            }
            Self::Swirl => {
                const {
                    &[
                        param("amount", "Turn", -1.2..=1.2, 0.6, Percent, 0).lucky(0.4..=0.9),
                        param("size", "Size", 0.2..=1.3, 0.7, Percent, 1).lucky(0.5..=0.9),
                        param("x", "Left to right", -1.2..=1.2, 0.0, Number, 4).lucky(-0.4..=0.4),
                        param("y", "Up and down", -0.5..=0.5, 0.0, Number, 5).lucky(-0.3..=0.3),
                    ]
                }
            }
            Self::Stretch => {
                const {
                    &[
                        param("position", "Position", -0.9..=0.9, 0.0, Number, 1).lucky(-0.15..=0.15),
                        param("amount", "Stretch", 0.5..=1.0, 0.98, Percent, 0).lucky(0.98..=0.98),
                        param("angle", "Angle", 0.0..=360.0, 0.0, Degrees, 2).lucky(0.0..=90.0),
                        param("rough", "Rough edge", 0.0..=1.5, 1.0, Percent, 3).lucky(1.0..=1.0),
                    ]
                }
            }
            Self::Mirror => {
                const {
                    &[
                        param("count", "Sides", 2.0..=16.0, 6.0, Whole, 1).lucky(4.0..=10.0),
                        param("amount", "Closer", 0.0..=1.0, 0.4, Percent, 0).lucky(0.2..=0.7),
                        param("angle", "Turn", 0.0..=180.0, 0.0, Degrees, 2).lucky(0.0..=60.0),
                        param("shift", "Shift", -2.0..=2.0, 0.4, Number, 3).lucky(-1.0..=1.0),
                    ]
                }
            }
            Self::Shards => {
                const {
                    &[
                        param("count", "Shards", 2.0..=14.0, 4.0, Whole, 1).lucky(3.0..=6.0),
                        param("amount", "Scatter", 0.1..=1.2, 0.6, Percent, 0).lucky(0.4..=0.8),
                    ]
                }
            }
            Self::Slices => {
                const {
                    &[
                        param("count", "Slices", 3.0..=30.0, 10.0, Whole, 1).lucky(6.0..=14.0),
                        param("amount", "Shift", 0.05..=1.2, 0.5, Percent, 0).lucky(0.3..=0.7),
                        param("angle", "Angle", -90.0..=90.0, 0.0, Degrees, 2).lucky(-40.0..=40.0),
                    ]
                }
            }
            Self::Split => {
                const {
                    &[
                        param("amount", "Split", 0.05..=1.4, 0.5, Percent, 0).lucky(0.3..=0.7),
                        param("angle", "Angle", 0.0..=180.0, 0.0, Degrees, 2).lucky(0.0..=60.0),
                        param("edge", "More at the edge", 0.0..=2.0, 1.0, Percent, 3).lucky(1.0..=1.0),
                    ]
                }
            }
            Self::Bloom => {
                const {
                    &[
                        param("amount", "Glow", 0.1..=1.6, 0.6, Percent, 0).lucky(0.4..=0.9),
                        param("size", "Size", 0.02..=0.35, 0.12, Percent, 1).lucky(0.08..=0.2),
                    ]
                }
            }
            Self::Text => &[],
            Self::Own(own) => own.params(),
        }
    }

    /// Print effects bring their own texture, so a fresh picture keeps the grain low.
    pub fn is_print(self) -> bool {
        if let Self::Own(own) = self {
            return own.file().is_some_and(|file| file.tray == Tray::Print);
        }
        matches!(self, Self::Dots | Self::Dither | Self::Lines | Self::Stipple | Self::Engraving | Self::Riso | Self::Ascii | Self::Paper)
    }

    /// Makes a word above it hard to read, so a shuffle keeps it below text.
    pub fn breaks_words(self) -> bool {
        if let Self::Own(own) = self {
            return own.file().is_none_or(|file| file.tray == Tray::Bend);
        }
        matches!(
            self,
            Self::Swirl | Self::Streaks | Self::Slices | Self::Shards | Self::Mirror | Self::Stretch | Self::FallOut | Self::Spray
        )
    }
}

impl Serialize for EffectKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.raw_value())
    }
}

impl<'de> Deserialize<'de> for EffectKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::named(&raw).ok_or_else(|| de::Error::custom(format!("Not an effect: {raw}")))
    }
}
