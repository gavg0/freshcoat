//! The styles that Freshcoat brings, and how far the parts of an own mix may go. A new one is an entry in `ALL`.

use super::{Body, Glass, Parts, Span, Style, Top};
use crate::{
    effects::EffectKind::{self, Bloom, FallOut, Frost, GlassBlocks, Reeded, Slices, Spray, Stipple, Streaks},
    palette::RGB,
    recipe::{Base, Layer, Recipe, Values},
    shapes::ShapeKind::{self, Cloth, Flame, Foil, Lines, Pleats, Pools, Pour, Sheets, Terrain},
};

/// The shape, how often it comes, how far its sliders go, and whether nothing ever lies on it.
type BodyOf = (ShapeKind, f32, &'static [Span], bool);
/// What lies on top, the first at the bottom, and how often.
type TopOf = (&'static [(EffectKind, &'static [Span])], f32);

struct Included {
    id: &'static str,
    name: &'static str,
    line: &'static str,
    noun: &'static str,
    bodies: &'static [BodyOf],
    tops: &'static [TopOf],
    /// Places in `SETS`.
    colors: &'static [&'static [usize]],
    cover: Cover,
}

/// The picture that stands for it. It is always the same one.
struct Cover {
    shape: ShapeKind,
    values: &'static [(&'static str, f32)],
    colors: usize,
    seed: f32,
    top: Option<(EffectKind, &'static [(&'static str, f32)])>,
}

const BARE: &[TopOf] = &[(&[], 1.0)];
const UPRIGHT: Span = ("angle", 0.0, 0.0);
const DOWN: Span = ("angle", 90.0, 90.0);

const BOLD: &[usize] = &[0, 1, 3, 4, 5, 6, 7, 9, 11, 12, 13, 14, 15, 17, 25, 27, 32, 36, 38];
const SHINY: &[usize] = &[1, 2, 12, 16, 27, 28, 29, 30, 31, 32, 35, 37, 15, 5, 11, 49];
const DEEP: &[usize] = &[19, 20, 21, 22, 23, 24, 48, 49, 50, 51, 52];
const PALE: &[usize] = &[39, 40, 41, 42, 43, 44, 45, 46, 47, 53];
const MIX: [usize; 14] = [9, 4, 11, 25, 38, 5, 6, 0, 1, 3, 12, 32, 22, 40];

/// In the order of the paint card: the colours of the covers run from one to the next.
const ALL: [Included; 11] = [
    Included {
        id: "velvet",
        name: "Velvet",
        line: "Dark cloth that hardly shines",
        noun: "Velvet",
        bodies: &[(Cloth, 4.0, &[("scale", 0.42, 0.62)], false), (Sheets, 0.8, &[("count", 6.0, 10.0), ("angle", -20.0, 20.0)], false)],
        tops: BARE,
        colors: &[DEEP],
        cover: Cover { shape: Cloth, values: &[("scale", 0.5)], colors: 21, seed: 22.8, top: None },
    },
    Included {
        id: "paint",
        name: "Wet paint",
        line: "Thick and glossy, still running",
        noun: "Paint",
        bodies: &[(Cloth, 1.0, &[("scale", 0.4, 0.6)], false)],
        tops: BARE,
        colors: &[&[4, 12, 6, 33, 9, 25, 34, 8, 5, 3, 32, 17, 0, 11]],
        cover: Cover { shape: Cloth, values: &[("scale", 0.45)], colors: 9, seed: 17.2, top: None },
    },
    Included {
        id: "rain",
        name: "Rain",
        line: "Colours running down a window",
        noun: "Rain",
        bodies: &[(Pools, 3.0, &[], false), (Pour, 2.0, &[("scale", 0.3, 0.46)], false)],
        tops: &[(&[(Streaks, &[("count", 26.0, 50.0), ("amount", 0.75, 1.25), DOWN])], 1.0)],
        colors: &[&[18, 4, 0, 13, 5, 11, 14, 35, 38, 12, 27, 25, 32]],
        cover: Cover {
            shape: Pools,
            values: &[],
            colors: 11,
            seed: 18.8,
            top: Some((Streaks, &[("count", 40.0), ("amount", 1.0), ("angle", 90.0), ("side", 0.0)])),
        },
    },
    Included {
        id: "north",
        name: "Northern light",
        line: "Curtains of light in a night sky",
        noun: "Light",
        bodies: &[(Flame, 1.0, &[("count", 2.0, 4.0), ("sway", 0.7, 1.3), ("width", 1.05, 1.7)], false)],
        tops: &[
            (&[(Reeded, &[("count", 18.0, 34.0), ("amount", 0.4, 0.6), UPRIGHT])], 1.0),
            (&[(Streaks, &[("count", 24.0, 46.0), ("amount", 0.7, 1.2), DOWN, ("side", 0.0, 0.0)])], 1.0),
        ],
        colors: &[&[36, 38, 5, 3, 12, 2, 0, 27, 13, 33, 32, 17]],
        cover: Cover {
            shape: Flame,
            values: &[("count", 3.0), ("sway", 0.9), ("width", 1.2)],
            colors: 38,
            seed: 7.7,
            top: Some((Reeded, &[("count", 24.0), ("amount", 0.5), ("angle", 0.0)])),
        },
    },
    Included {
        id: "blocks",
        name: "Glass blocks",
        line: "Light through a wall of glass",
        noun: "Blocks",
        bodies: &[(Pools, 1.0, &[], false)],
        tops: &[(&[(GlassBlocks, &[("count", 4.0, 8.0), ("amount", 0.45, 0.6), UPRIGHT])], 1.0)],
        colors: &[&[5, 3, 4, 7, 0, 11, 12, 6, 15, 27, 32, 33]],
        cover: Cover {
            shape: Pools,
            values: &[],
            colors: 5,
            seed: 8.2,
            top: Some((GlassBlocks, &[("count", 6.0), ("amount", 0.55), ("angle", 0.0)])),
        },
    },
    Included {
        id: "peaks",
        name: "Mountains",
        line: "Far ranges, drawn in thin lines",
        noun: "Peaks",
        bodies: &[(Terrain, 1.0, &[("rows", 130.0, 170.0), ("cols", 90.0, 130.0), ("draw", 0.0, 1.0), ("height", 0.85, 1.45)], false)],
        tops: BARE,
        colors: &[&[5, 0, 11, 13, 27, 15, 2, 36, 3, 12, 32, 9]],
        cover: Cover {
            shape: Terrain,
            values: &[("rows", 150.0), ("cols", 120.0), ("draw", 0.0), ("height", 1.35)],
            colors: 0,
            seed: 20.2,
            top: None,
        },
    },
    Included {
        id: "ribs",
        name: "Ribbed glass",
        line: "Pours behind fluted glass",
        noun: "Ribs",
        bodies: &[(Pour, 1.0, &[("scale", 0.3, 0.46)], false)],
        tops: &[
            (&[(Reeded, &[("count", 8.0, 18.0), ("amount", 0.48, 0.74), UPRIGHT])], 4.0),
            (
                &[(Reeded, &[("count", 8.0, 14.0), ("amount", 0.5, 0.7), UPRIGHT]), (Bloom, &[("amount", 0.35, 0.5), ("size", 0.1, 0.15)])],
                1.0,
            ),
        ],
        colors: &[BOLD],
        cover: Cover {
            shape: Pour,
            values: &[("scale", 0.4)],
            colors: 0,
            seed: 18.15,
            top: Some((Reeded, &[("count", 9.0), ("amount", 0.5), ("angle", 0.0)])),
        },
    },
    Included {
        id: "chrome",
        name: "Chrome",
        line: "Dark metal with thin bright edges",
        noun: "Chrome",
        bodies: &[
            (Foil, 3.0, &[("scale", 0.55, 1.05)], false),
            (Pleats, 1.0, &[("ribs", 5.0, 11.0), ("swing", 0.6, 1.2), ("gloss", 0.8, 1.0), ("depth", 0.2, 0.6)], false),
        ],
        tops: &[(&[], 3.0), (&[(Bloom, &[("amount", 0.5, 0.9), ("size", 0.05, 0.1)])], 1.0)],
        colors: &[SHINY],
        cover: Cover {
            shape: Foil,
            values: &[("scale", 0.95)],
            colors: 3,
            seed: 27.5,
            top: Some((Bloom, &[("amount", 0.6), ("size", 0.08)])),
        },
    },
    Included {
        id: "sheets",
        name: "Paper sheets",
        line: "Soft layers, one over the other",
        noun: "Sheets",
        bodies: &[(Sheets, 1.0, &[("count", 6.0, 11.0), ("angle", -38.0, 40.0)], false)],
        tops: BARE,
        colors: &[BOLD, &[8, 10, 26, 41]],
        cover: Cover { shape: Sheets, values: &[("count", 7.0), ("angle", 40.0)], colors: 3, seed: 18.9, top: None },
    },
    Included {
        id: "frost",
        name: "Frost",
        line: "Colours behind a frosted window",
        noun: "Frost",
        bodies: &[(Pour, 2.0, &[("scale", 0.34, 0.56)], false), (Pools, 1.6, &[], false)],
        tops: &[(&[(Frost, &[("amount", 0.3, 0.6)])], 1.0)],
        colors: &[&[42, 8, 32, 6, 12, 3, 5, 0, 31, 33, 17, 47, 46, 41]],
        cover: Cover { shape: Pour, values: &[("scale", 0.45)], colors: 42, seed: 17.5, top: Some((Frost, &[("amount", 0.4)])) },
    },
    Included {
        id: "soft",
        name: "Soft light",
        line: "Pale and quiet, for bright rooms",
        noun: "Morning",
        bodies: &[
            (Cloth, 2.0, &[("scale", 0.55, 0.85)], true),
            (Pour, 2.0, &[("scale", 0.4, 0.62)], false),
            (Sheets, 1.6, &[("count", 7.0, 12.0), ("angle", -20.0, 14.0)], false),
        ],
        tops: &[(&[], 3.0), (&[(Reeded, &[("count", 10.0, 16.0), ("amount", 0.42, 0.52), UPRIGHT])], 1.0)],
        colors: &[PALE],
        cover: Cover { shape: Cloth, values: &[("scale", 0.6)], colors: 40, seed: 9.2, top: None },
    },
];

pub(super) fn all() -> impl Iterator<Item = Style> {
    ALL.iter().map(Included::style)
}

impl Included {
    fn style(&self) -> Style {
        let body = |(shape, weight, spans, is_bare): &BodyOf| Body { is_bare: *is_bare, ..Body::new(*shape, *weight, *spans) };
        let glass = |(kind, spans): &(EffectKind, &'static [Span])| Glass { kind: *kind, spans: spans.to_vec(), characters: None };
        let top = |(layers, weight): &TopOf| Top { layers: layers.iter().map(glass).collect(), weight: *weight };
        Style {
            id: self.id.into(),
            name: self.name.into(),
            line: self.line,
            noun: self.noun.into(),
            parts: Parts::Free(self.bodies.iter().map(body).collect(), self.tops.iter().map(top).collect()),
            colors: self.colors.iter().flat_map(|sets| sets.iter()).map(|at| set(*at)).collect(),
            drift: 6.0,
            covers: vec![self.cover.recipe()],
        }
    }
}

impl Cover {
    fn recipe(&self) -> Recipe {
        let values = |pairs: &[(&str, f32)]| -> Values { pairs.iter().map(|(id, value)| ((*id).to_owned(), *value)).collect() };
        let layers: Vec<_> = self.top.iter().map(|(kind, pairs)| Layer { values: values(pairs), ..Layer::new(*kind) }).collect();
        Recipe::new(Base::Shape(self.shape, values(self.values)), set(self.colors))
            .with_seed(self.seed)
            .with_layers(layers)
            .with_vignette(0.2)
    }
}

pub(super) fn mix_colors() -> Vec<[RGB; 5]> {
    MIX.map(set).to_vec()
}

/// Where each shape looks best with anything on top.
pub(super) fn mix_spans(shape: ShapeKind) -> &'static [Span] {
    match shape {
        Pour => &[("scale", 0.3, 0.5)],
        Cloth => &[("scale", 0.42, 0.62)],
        Sheets => &[("count", 6.0, 10.0)],
        Foil => &[("scale", 0.55, 1.0)],
        Flame => &[("count", 2.0, 4.0), ("width", 1.05, 1.6)],
        Terrain => &[("height", 0.85, 1.4)],
        _ => &[],
    }
}

pub(super) fn mix_spans_of(effect: EffectKind) -> Vec<Span> {
    let spans: &[Span] = match effect {
        Reeded => &[("count", 8.0, 20.0), UPRIGHT],
        Streaks => &[("count", 26.0, 48.0), DOWN],
        GlassBlocks => &[("count", 4.0, 8.0), UPRIGHT],
        Frost => &[("amount", 0.3, 0.55)],
        Bloom => &[("amount", 0.4, 0.8), ("size", 0.06, 0.14)],
        Stipple => &[("count", 130.0, 180.0)],
        Slices => &[("count", 6.0, 11.0), ("angle", -30.0, 30.0)],
        _ => &[],
    };
    spans.to_vec()
}

/// How far glass goes on a shape that is busy by itself, and that shape under it. Nothing for all the others.
pub(super) fn held(shape: ShapeKind, effect: EffectKind) -> (&'static [Span], &'static [Span]) {
    let glass: &[Span] = match (shape, effect) {
        (Cloth | Foil | Pleats, Reeded) => &[("count", 8.0, 13.0), ("amount", 0.2, 0.36)],
        (Cloth | Foil | Pleats, GlassBlocks) => &[("count", 3.0, 5.0), ("amount", 0.2, 0.36)],
        (Cloth | Foil | Pleats, Streaks) => &[("amount", 0.8, 1.1)],
        (Terrain, Reeded) => &[("count", 28.0, 42.0), ("amount", 0.1, 0.2)],
        (Terrain, GlassBlocks) => &[("count", 3.0, 5.0), ("amount", 0.12, 0.22)],
        (Terrain, Streaks) => &[("amount", 0.1, 0.25)],
        (Terrain, Frost) => &[("amount", 0.05, 0.14)],
        (Terrain | Lines, Spray) => &[("amount", 0.1, 0.24)],
        (Terrain | Lines, FallOut) => &[("amount", 0.2, 0.32)],
        _ => return (&[], &[]),
    };
    let under: &[Span] = match shape {
        Foil => &[("scale", 0.5, 0.75)],
        Cloth => &[("scale", 0.4, 0.55)],
        Pleats => &[("ribs", 5.0, 9.0)],
        _ => &[],
    };
    (glass, under)
}

fn set(at: usize) -> [RGB; 5] {
    SETS[at].map(RGB::code)
}

/// Five colours each, for the shape from its shadows to its light.
const SETS: [[u32; 5]; 54] = [
    [0x060A1E, 0x1B2FA8, 0x2F5BFF, 0x7FA2FF, 0xEAF0FF],
    [0x060A1E, 0x12267A, 0x2F5BFF, 0x86A8FF, 0xEAF0FF],
    [0x04070F, 0x0B1730, 0x1C3A72, 0x4B7BC8, 0xC9DDFA],
    [0x0A0620, 0x2A157A, 0x5B2FE0, 0xFF5FA2, 0xFFD9C9],
    [0x0D0B0C, 0xE5341F, 0xF59A45, 0x3E8C8E, 0x0E2A30],
    [0x05131A, 0x0B4A55, 0x14A096, 0x8FE0C0, 0xFFF3D6],
    [0x06212E, 0x0E5C74, 0x35A7B5, 0xFF8F70, 0xFFE3D1],
    [0x0B1016, 0x154049, 0xA9825A, 0xF58540, 0xE43A28],
    [0x7E3C6E, 0xEE4B7C, 0xF58FB0, 0xC6A0E8, 0xFFF6F3],
    [0x160A0C, 0x5A1A16, 0xC8401F, 0xF58A3C, 0xFFDDAE],
    [0x2A1D14, 0x7A5A3E, 0xC39A6B, 0xE8CFA5, 0xFBF3E2],
    [0x0C0703, 0x3E2106, 0xB96B10, 0xF6B53C, 0xFFE7A6],
    [0x0F0A1C, 0x372070, 0x7D4FE0, 0xF0709A, 0xFFD2A8],
    [0x050507, 0x20104A, 0x6A2BE0, 0xFF4F8B, 0xFFE2C4],
    [0x04060C, 0x3A0A10, 0xE0261C, 0xFFB45A, 0xFFF6E4],
    [0x050304, 0x3A0508, 0xC4141C, 0xFF5A3C, 0xFFE0C8],
    [0x04070A, 0x0A2A30, 0x0FA3A0, 0xFF4F8B, 0xFFF0E0],
    [0x060409, 0x2B0D3E, 0x8E1F7A, 0xFF6A5A, 0xFFE0B8],
    [0x05070C, 0x10233A, 0xC4401F, 0xF7A24A, 0xFFF0D0],
    [0x070403, 0x1C0A07, 0x4A170B, 0x9A3414, 0xE88A4A],
    [0x03050A, 0x081020, 0x10203F, 0x1E3A6B, 0x6C8CC4],
    [0x080305, 0x1B060D, 0x360C1B, 0x6A1C34, 0xC0707C],
    [0x050507, 0x121318, 0x272A33, 0x565C6B, 0xB9C0CE],
    [0x060805, 0x10170C, 0x1E2A16, 0x3B4A28, 0x8A9660],
    [0x030304, 0x08090D, 0x12151D, 0x2A3142, 0x7D8AA6],
    [0x3A1204, 0xC2440C, 0xFF8A1E, 0xFFC94D, 0xFFF3CC],
    [0x0E2C22, 0x2F6B4C, 0xD2572E, 0xC9BE95, 0xEFE9D6],
    [0x04120C, 0x0B4028, 0x17824C, 0x18B070, 0xF0FFE0],
    [0x08060E, 0x2A1458, 0xFF4A8A, 0x2CE0C0, 0xFFF0D0],
    [0x060914, 0x14246A, 0x3458D8, 0x4A7CFF, 0xF4F8FF],
    [0x060607, 0x0E0F12, 0x2A2D32, 0x989EA6, 0xFFFFFF],
    [0x140705, 0x5A2010, 0xC8602E, 0xFF8A54, 0xFFF0E0],
    [0x1E0812, 0x7A1F40, 0xE87890, 0xFF7AA0, 0xFFF0F0],
    [0x06201C, 0x12635A, 0x3FC6A0, 0xB8F0D0, 0xF7FFF3],
    [0x1A0806, 0x7A1E12, 0xD8401F, 0xF28C6A, 0xFBE3D2],
    [0x060608, 0x14161C, 0xF0482A, 0x5E9CFF, 0xFFFFFF],
    [0x050609, 0x0A1230, 0x1E40B0, 0x60A0FF, 0xF0F8FF],
    [0x050507, 0x2A0A3A, 0xC81E8C, 0x2FD0E0, 0xF4FBFF],
    [0x03090A, 0x06363A, 0x12B58C, 0xC9F560, 0xFBFFE0],
    [0x5C7C8C, 0xA9C1C9, 0xDCE6E6, 0xF2F1EC, 0xFFFFFF],
    [0x8E7F70, 0xC9BBA8, 0xE6DCCD, 0xF5EFE6, 0xFFFFFF],
    [0x4FA38C, 0x96D1BC, 0xCDEBDD, 0xEEF8F0, 0xFFFFFF],
    [0xD9667C, 0xF2A9B0, 0xFAD7D4, 0xFDF1EC, 0xFFFFFF],
    [0x8C97A3, 0xBFC7CF, 0xDDE1E4, 0xF1F1EF, 0xFFFFFF],
    [0xE3B320, 0xF6DC6B, 0xFBEFB4, 0xFFF9E3, 0xFFFFFF],
    [0x7F93B8, 0xB9C6DE, 0xDEE5F0, 0xF4F6FA, 0xFFFFFF],
    [0x8D79D6, 0xBFB0EE, 0xE2DAF8, 0xF6F1FC, 0xFFFFFF],
    [0xE87890, 0xF6A8AE, 0xFBD0C8, 0xFCEADF, 0xFFFAF4],
    [0x030A0D, 0x081E26, 0x0E3B48, 0x1F6575, 0x86B9C2],
    [0x07040D, 0x170D28, 0x2E1A4C, 0x51317C, 0xAB91CE],
    [0x040A06, 0x0B1F12, 0x14381F, 0x2A5E36, 0x93BE97],
    [0x0A0508, 0x220A18, 0x45122F, 0x7A2350, 0xD08AAA],
    [0x090603, 0x21140A, 0x43280F, 0x75491C, 0xCFA36C],
    [0xA5825A, 0xD5BA92, 0xEDDDC2, 0xF8F0E2, 0xFFFFFF],
];
