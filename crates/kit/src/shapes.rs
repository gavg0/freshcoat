use crate::catalog::{Param, ParamStyle::*, param};
use crate::effects::EffectKind;
use crate::own::{Ground, Own};
use crate::palette::Palette;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ShapeKind {
    Pools,
    Cloth,
    Sheets,
    Drops,
    Pour,
    Halo,
    Petals,
    Echo,
    Flame,
    Arch,
    Foil,
    Bubbles,
    Blocks,
    Terrain,
    Lines,
    Phases,
    Shell,
    Trails,
    Pleats,
    /// From a file.
    Own(Own),
}

impl ShapeKind {
    /// The included ones.
    pub const ALL: [Self; 19] = [
        Self::Pools,
        Self::Cloth,
        Self::Sheets,
        Self::Drops,
        Self::Pour,
        Self::Halo,
        Self::Petals,
        Self::Echo,
        Self::Flame,
        Self::Arch,
        Self::Foil,
        Self::Bubbles,
        Self::Blocks,
        Self::Terrain,
        Self::Lines,
        Self::Phases,
        Self::Shell,
        Self::Trails,
        Self::Pleats,
    ];

    /// With those from files. One that came in from a file is there once.
    pub fn all() -> Vec<Self> {
        let own = Own::all().into_iter().filter(|file| !file.is_effect && file.own.came_in().is_none());
        Self::ALL.into_iter().chain(own.map(|file| Self::Own(file.own))).collect()
    }

    /// The one that stands for it in `all`.
    pub fn as_listed(self) -> Self {
        self.own().and_then(Own::came_in).unwrap_or(self)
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
            Self::Pools => "pools",
            Self::Cloth => "cloth",
            Self::Sheets => "sheets",
            Self::Drops => "drops",
            Self::Pour => "pour",
            Self::Halo => "halo",
            Self::Petals => "petals",
            Self::Echo => "echo",
            Self::Flame => "flame",
            Self::Arch => "arch",
            Self::Foil => "foil",
            Self::Bubbles => "bubbles",
            Self::Blocks => "blocks",
            Self::Terrain => "terrain",
            Self::Lines => "lines",
            Self::Phases => "phases",
            Self::Shell => "shell",
            Self::Trails => "trails",
            Self::Pleats => "pleats",
            Self::Own(own) => own.word(),
        }
    }

    /// Its number in the shader. One from a file has a shader of its own.
    pub fn kernel(self) -> i32 {
        Self::ALL.iter().position(|kind| *kind == self).map_or(0, |at| at as i32)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Pools => "Pools",
            Self::Cloth => "Cloth",
            Self::Sheets => "Sheets",
            Self::Drops => "Drops",
            Self::Pour => "Pour",
            Self::Halo => "Halo",
            Self::Petals => "Petals",
            Self::Echo => "Echo",
            Self::Flame => "Flame",
            Self::Arch => "Arch",
            Self::Foil => "Foil",
            Self::Bubbles => "Bubbles",
            Self::Blocks => "Blocks",
            Self::Terrain => "Terrain",
            Self::Lines => "Lines",
            Self::Phases => "Phases",
            Self::Shell => "Shell",
            Self::Trails => "Trails",
            Self::Pleats => "Pleats",
            Self::Own(own) => own.title(),
        }
    }

    pub fn params(self) -> &'static [Param] {
        match self {
            Self::Pools | Self::Drops => &[],
            Self::Cloth => const { &[param("scale", "Scale", 0.4..=1.4, 0.8, Percent, 0).lucky(0.5..=1.1)] },
            Self::Sheets => {
                const {
                    &[
                        param("count", "Sheets", 4.0..=16.0, 9.0, Whole, 0).lucky(6.0..=13.0),
                        param("angle", "Angle", -90.0..=90.0, 0.0, Degrees, 1).lucky(-45.0..=45.0),
                    ]
                }
            }
            Self::Pour => const { &[param("scale", "Scale", 0.3..=1.2, 0.65, Percent, 0).lucky(0.45..=0.95)] },
            Self::Halo => {
                const {
                    &[
                        param("x", "Left to right", -1.6..=1.6, 0.4, Number, 0).lucky(-0.9..=0.9),
                        param("y", "Up and down", -0.9..=0.9, 0.0, Number, 1).lucky(-0.6..=0.5),
                        param("size", "Size", 0.3..=1.5, 0.85, Percent, 2).lucky(0.5..=1.1),
                        param("wobble", "Wobble", 0.02..=0.6, 0.18, Percent, 3).lucky(0.1..=0.3),
                    ]
                }
            }
            Self::Petals => {
                const {
                    &[
                        param("count", "Petals", 5.0..=28.0, 14.0, Whole, 0).lucky(8.0..=24.0),
                        param("angle", "Turn", 0.0..=90.0, 0.0, Degrees, 1).lucky(0.0..=40.0),
                    ]
                }
            }
            Self::Echo => const { &[param("count", "Rings", 8.0..=44.0, 20.0, Whole, 0).lucky(12.0..=28.0)] },
            Self::Flame => {
                const {
                    &[
                        param("count", "Plumes", 1.0..=5.0, 3.0, Whole, 0).lucky(1.0..=3.0),
                        param("sway", "Sway", 0.0..=1.4, 0.7, Percent, 1).lucky(0.3..=1.0),
                        param("width", "Width", 0.5..=1.8, 1.1, Percent, 2).lucky(0.9..=1.4),
                    ]
                }
            }
            Self::Arch => {
                const {
                    &[
                        param("x", "Left to right", -1.3..=1.3, 0.0, Number, 0).lucky(-0.7..=0.7),
                        param("size", "Size", 0.4..=1.3, 0.8, Percent, 1).lucky(0.6..=1.0),
                        param("count", "Domes", 1.0..=6.0, 1.0, Whole, 2),
                        param("angle", "Tilt", -30.0..=30.0, 0.0, Degrees, 3).lucky(-16.0..=16.0),
                    ]
                }
            }
            Self::Foil => const { &[param("scale", "Scale", 0.5..=1.6, 0.95, Percent, 0).lucky(0.7..=1.2)] },
            Self::Bubbles => {
                const {
                    &[
                        param("count", "Bubbles", 3.0..=14.0, 8.0, Whole, 0).lucky(6.0..=11.0),
                        param("size", "Size", 0.6..=1.5, 1.0, Percent, 1).lucky(0.8..=1.25),
                    ]
                }
            }
            Self::Blocks => {
                const {
                    &[
                        param("count", "Rows", 2.0..=8.0, 4.0, Whole, 0).lucky(2.0..=5.0),
                        param("fade", "Fade", 0.0..=1.0, 0.4, Percent, 1),
                        param("lines", "Fans", 0.0..=1.0, 1.0, Choice(&["Off", "On"]), 2),
                    ]
                }
            }
            Self::Terrain => {
                const {
                    &[
                        param("rows", "Rows", 60.0..=180.0, 150.0, Whole, 0).lucky(130.0..=160.0),
                        param("cols", "Points", 50.0..=150.0, 95.0, Whole, 1).lucky(85.0..=110.0),
                        param("draw", "Drawn as", 0.0..=1.0, 0.0, Choice(&["Points", "Lines"]), 2),
                        param("height", "Height", 0.4..=1.7, 1.0, Percent, 3).lucky(0.8..=1.2),
                    ]
                }
            }
            Self::Lines => {
                const {
                    &[
                        param("count", "Lines", 12.0..=90.0, 42.0, Whole, 0).lucky(28.0..=60.0),
                        param("angle", "Angle", -90.0..=90.0, 0.0, Degrees, 1).lucky(-30.0..=30.0),
                        param("relief", "Relief", 0.2..=2.2, 1.2, Percent, 2).lucky(0.8..=1.7),
                        param("ink", "Ink", 0.0..=1.0, 0.0, Choice(&["Two", "All five"]), 3),
                    ]
                }
            }
            Self::Phases => {
                const {
                    &[
                        param("count", "Rows", 2.0..=7.0, 3.0, Whole, 0).lucky(2.0..=6.0),
                        param("glow", "Glow", 0.4..=1.5, 1.0, Percent, 1).lucky(0.6..=1.4),
                    ]
                }
            }
            Self::Shell => {
                const {
                    &[
                        param("x", "Left to right", -1.2..=1.2, 0.0, Number, 0).lucky(-0.8..=0.8),
                        param("y", "Up and down", -0.8..=0.8, 0.0, Number, 1).lucky(-0.4..=0.4),
                        param("angle", "Turn", 0.0..=360.0, 90.0, Degrees, 2),
                    ]
                }
            }
            Self::Trails => {
                const {
                    &[
                        param("count", "Discs", 3.0..=16.0, 8.0, Whole, 0).lucky(8.0..=12.0),
                        param("angle", "Angle", 0.0..=90.0, 0.0, Degrees, 1).lucky(0.0..=20.0),
                        param("size", "Size", 0.5..=1.6, 1.1, Percent, 2).lucky(0.9..=1.3),
                        param("length", "Length", 0.2..=1.6, 0.9, Percent, 3).lucky(0.7..=1.1),
                    ]
                }
            }
            Self::Pleats => {
                const {
                    &[
                        param("ribs", "Ribs", 4.0..=26.0, 11.0, Whole, 0).lucky(7.0..=20.0),
                        param("swing", "Swing", 0.0..=1.5, 0.8, Number, 1).lucky(0.5..=1.2),
                        param("turn", "Turn", -90.0..=90.0, 28.0, Degrees, 2),
                        param("gloss", "Gloss", 0.0..=1.0, 0.65, Percent, 3).lucky(0.45..=0.9),
                        param("depth", "Depth", 0.0..=1.0, 0.6, Percent, 4).lucky(0.4..=0.85),
                    ]
                }
            }
            Self::Own(own) => own.params(),
        }
    }

    /// Palettes that suit it.
    pub fn palettes(self) -> Vec<Palette> {
        if let Self::Own(own) = self {
            let suits = own.file().map(|file| file.palettes.clone()).unwrap_or_default();
            return if suits.is_empty() { Palette::DARK.to_vec() } else { suits };
        }
        let (first, more): (&[Palette], &[Palette]) = match self {
            Self::Flame => (&[], const { &[Palette::FLARE, Palette::RING, Palette::PLUM, Palette::RUST, Palette::FLARE] }),
            Self::Arch => (&[], const { &[Palette::SPECTRAL, Palette::CANDY, Palette::CAT, Palette::SKY, Palette::GOLDEN, Palette::IRIS] }),
            Self::Foil => (&[], const { &[Palette::FOIL] }),
            Self::Bubbles => (&[], const { &[Palette::SPECTRAL, Palette::CANDY, Palette::SKY, Palette::CAT, Palette::IRIS] }),
            Self::Blocks => (&[], const { &[Palette::SWISS, Palette::FOREST, Palette::SUMI, Palette::SKY, Palette::SWISS] }),
            Self::Terrain => (&[], const { &[Palette::BONE, Palette::COBALT, Palette::LAGOON, Palette::SUMI, Palette::EMBER] }),
            Self::Lines => (&[], const { &[Palette::SUMI, Palette::PLUM, Palette::SWISS, Palette::COBALT, Palette::FOREST] }),
            Self::Phases => (&[], const { &[Palette::SUMI, Palette::IRIS, Palette::GOLDEN] }),
            Self::Shell => (&[], const { &[Palette::LAGOON, Palette::IRIS, Palette::SUMI, Palette::RUST] }),
            Self::Trails => (&[], const { &[Palette::GOLDEN, Palette::CANDY, Palette::CAT, Palette::SKY] }),
            Self::Pleats => (&[], const { &[Palette::COBALT, Palette::EMBER, Palette::FOIL, Palette::BONE] }),
            Self::Pour => (&Palette::DARK, const { &[Palette::RING, Palette::RING, Palette::IRIS, Palette::GOLDEN] }),
            Self::Halo => (&Palette::DARK, const { &[Palette::RING, Palette::FLARE, Palette::IRIS] }),
            Self::Drops => (&Palette::DARK, const { &[Palette::CAT, Palette::FOREST] }),
            Self::Pools => (&Palette::DARK, const { &[Palette::IRIS, Palette::RING] }),
            Self::Cloth | Self::Sheets | Self::Petals | Self::Echo | Self::Own(_) => (&Palette::DARK, const { &[] }),
        };
        [first, more].concat()
    }

    /// Effects that suit it; `None` is "nothing on top".
    pub fn effects(self) -> &'static [Option<EffectKind>] {
        use EffectKind as E;
        match self {
            Self::Pools => &[
                Some(E::Reeded),
                Some(E::GlassBlocks),
                Some(E::Dots),
                Some(E::Swirl),
                Some(E::Shards),
                Some(E::Stretch),
                Some(E::Streaks),
                Some(E::Ascii),
            ],
            Self::Cloth => &[Some(E::Engraving), Some(E::Dither), Some(E::Ascii), Some(E::Swirl), Some(E::Riso)],
            Self::Sheets => &[Some(E::Reeded), Some(E::Lines), Some(E::Slices), Some(E::Riso), Some(E::Engraving)],
            Self::Drops => {
                &[Some(E::Spray), Some(E::Lines), Some(E::GlassBlocks), Some(E::Engraving), Some(E::Riso), Some(E::Ascii), Some(E::Reeded)]
            }
            Self::Pour => &[Some(E::Reeded), Some(E::Split), Some(E::Stretch), Some(E::Streaks), Some(E::Dots), None, Some(E::Ascii)],
            Self::Halo => {
                &[Some(E::Reeded), Some(E::Dither), Some(E::Dots), Some(E::Streaks), Some(E::Spray), Some(E::Ascii), Some(E::Slices)]
            }
            Self::Petals => &[Some(E::Split), Some(E::Reeded), Some(E::Spray)],
            Self::Echo => &[Some(E::Swirl), Some(E::Reeded)],
            Self::Flame => &[None, Some(E::Spray), Some(E::Reeded), None, Some(E::Streaks)],
            Self::Arch => &[Some(E::Spray), None, Some(E::Stipple), Some(E::FallOut), Some(E::Reeded)],
            Self::Foil => &[None, None, Some(E::Streaks), Some(E::Reeded)],
            Self::Bubbles => &[None, Some(E::Stipple), Some(E::Spray), None],
            Self::Blocks => &[Some(E::Paper), None, Some(E::FallOut), Some(E::Riso), Some(E::Paper)],
            Self::Terrain => &[None, None, Some(E::Split)],
            Self::Lines => &[None, Some(E::Paper), Some(E::Swirl)],
            Self::Phases => &[None, Some(E::Spray)],
            Self::Shell => &[None, Some(E::Spray), Some(E::Stipple)],
            Self::Trails => &[None, Some(E::Spray), Some(E::Stipple)],
            Self::Pleats => &[None, None, Some(E::Bloom), Some(E::Reeded), Some(E::Swirl)],
            Self::Own(_) => &[None, None, Some(E::Reeded), Some(E::Spray), Some(E::Streaks)],
        }
    }

    /// How often a shuffle picks it.
    pub fn weight(self) -> f32 {
        match self {
            Self::Pools | Self::Drops | Self::Halo | Self::Flame => 2.0,
            Self::Cloth => 1.5,
            Self::Sheets | Self::Arch => 2.4,
            Self::Pour => 2.6,
            Self::Petals => 1.0,
            Self::Echo => 0.6,
            Self::Foil | Self::Bubbles => 1.6,
            Self::Blocks => 1.8,
            Self::Terrain | Self::Lines => 1.4,
            Self::Phases => 0.5,
            Self::Shell => 0.8,
            Self::Trails => 1.3,
            Self::Pleats | Self::Own(_) => 2.0,
        }
    }

    /// Grain a fresh picture gets when no print effect is on top.
    pub fn standard_grain(self) -> f32 {
        match self {
            Self::Flame => 0.34,
            Self::Halo => 0.22,
            Self::Pour | Self::Pools | Self::Shell | Self::Phases => 0.2,
            Self::Arch => 0.18,
            Self::Trails => 0.14,
            Self::Pleats => 0.12,
            Self::Own(own) => own.file().and_then(|file| file.grain).unwrap_or(0.16),
            _ => 0.1,
        }
    }

    pub fn is_on_light_ground(self) -> bool {
        if let Self::Own(own) = self {
            return own.file().is_some_and(|file| file.ground == Ground::Light);
        }
        matches!(self, Self::Bubbles | Self::Blocks | Self::Lines | Self::Phases | Self::Trails | Self::Arch | Self::Shell)
    }

    /// Shapes on a light ground lose their paper when the corners go dark.
    pub fn standard_vignette(self) -> f32 {
        if self.is_on_light_ground() { 0.06 } else { 0.25 }
    }
}

impl Serialize for ShapeKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.raw_value())
    }
}

impl<'de> Deserialize<'de> for ShapeKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::named(&raw).ok_or_else(|| de::Error::custom(format!("Not a shape: {raw}")))
    }
}
