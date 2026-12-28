use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::hash::{Hash, Hasher};

/// An sRGB colour, stored as "E5341F".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RGB {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Eq for RGB {}

impl Hash for RGB {
    fn hash<H: Hasher>(&self, state: &mut H) {
        [self.r, self.g, self.b].map(crate::json::bits).hash(state);
    }
}

impl RGB {
    /// Off-white and near-black: what text picks from when it chooses its own colour.
    pub const LIGHT: Self = Self::code(0xF1ECE1);
    pub const DARK: Self = Self::code(0x161311);

    pub fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r: r.clamp(0.0, 1.0), g: g.clamp(0.0, 1.0), b: b.clamp(0.0, 1.0) }
    }

    /// 0xE5341F
    pub const fn code(v: u32) -> Self {
        Self { r: (v >> 16 & 255) as f32 / 255.0, g: (v >> 8 & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0 }
    }

    /// "E5341F" or "#E5341F".
    pub fn from_hex(hex: &str) -> Option<Self> {
        let text = hex.strip_prefix('#').unwrap_or(hex);
        if text.len() != 6 {
            return None;
        }
        u32::from_str_radix(text, 16).ok().map(Self::code)
    }

    pub fn hex(&self) -> String {
        let [r, g, b] = self.bytes();
        format!("{r:02X}{g:02X}{b:02X}")
    }

    pub fn bytes(&self) -> [u8; 3] {
        [self.r, self.g, self.b].map(|v| (v * 255.0).round() as u8)
    }

    /// As it is in the file: a hex code. Colours from a picker or a photo go through this, else reading them back changes them.
    pub fn as_saved(&self) -> Self {
        let share = |v: f32| (v * 255.0).round() / 255.0;
        Self::new(share(self.r), share(self.g), share(self.b))
    }

    /// 0…1, how bright it looks.
    pub fn lightness(&self) -> f32 {
        self.lab()[0]
    }

    pub fn linear(&self) -> [f32; 3] {
        [self.r.powf(2.2), self.g.powf(2.2), self.b.powf(2.2)]
    }

    pub fn from_linear(c: [f32; 3]) -> Self {
        let [r, g, b] = c.map(|v| v.max(0.0).powf(1.0 / 2.2));
        Self::new(r, g, b)
    }

    pub fn lab(&self) -> [f32; 3] {
        oklab(self.linear())
    }

    pub fn chroma(&self) -> f32 {
        let lab = self.lab();
        lab[1].hypot(lab[2])
    }
}

impl Serialize for RGB {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for RGB {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::from_hex(&text).ok_or_else(|| de::Error::custom(format!("Not a colour: {text}")))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Palette {
    pub id: &'static str,
    pub title: &'static str,
    pub colors: [RGB; 5],
}

impl Palette {
    const fn new(id: &'static str, title: &'static str, c: [u32; 5]) -> Self {
        Self { id, title, colors: [RGB::code(c[0]), RGB::code(c[1]), RGB::code(c[2]), RGB::code(c[3]), RGB::code(c[4])] }
    }

    pub const EMBER: Self = Self::new("ember", "Ember", [0x160A0C, 0x5A1A16, 0xC8401F, 0xF58A3C, 0xFFDDAE]);
    pub const COBALT: Self = Self::new("cobalt", "Cobalt", [0x060A1E, 0x12267A, 0x2F5BFF, 0x86A8FF, 0xEAF0FF]);
    pub const ORCHID: Self = Self::new("orchid", "Orchid", [0x140818, 0x5B1560, 0xD13A8F, 0xFF8AB4, 0xFFE1DC]);
    pub const MOSS: Self = Self::new("moss", "Moss", [0x0A120C, 0x1F4030, 0x4E8C52, 0xB5C96A, 0xF6F0C4]);
    pub const BONE: Self = Self::new("bone", "Bone", [0x151213, 0x4A4240, 0x8F857C, 0xCFC5B6, 0xF7F1E6]);
    pub const ACID: Self = Self::new("acid", "Acid", [0x0B0D0A, 0x23361C, 0x7FB51E, 0xD8F23A, 0xFBFFD8]);
    pub const LAGOON: Self = Self::new("lagoon", "Lagoon", [0x05131A, 0x0B4A55, 0x14A096, 0x8FE0C0, 0xFFF3D6]);
    pub const PLUM: Self = Self::new("plum", "Plum", [0x0F0A1C, 0x372070, 0x7D4FE0, 0xF0709A, 0xFFD2A8]);
    pub const RUST: Self = Self::new("rust", "Rust", [0x100C0E, 0x2B3A5C, 0xB4492E, 0xF2A65A, 0xF6E8CF]);
    pub const ICE: Self = Self::new("ice", "Ice", [0x0C1016, 0x2F4258, 0x7898AE, 0xC4D6DD, 0xFFFFFF]);
    pub const FLARE: Self = Self::new("flare", "Flare", [0x0B1016, 0x154049, 0xA9825A, 0xF58540, 0xE43A28]);
    pub const RING: Self = Self::new("ring", "Ring", [0x0D0B0C, 0xE5341F, 0xF59A45, 0x3E8C8E, 0x0E2A30]);
    pub const SPECTRAL: Self = Self::new("spectral", "Spectral", [0x22130C, 0x5F9250, 0x6B4B8C, 0xE4504E, 0xF7CF85]);
    pub const CANDY: Self = Self::new("candy", "Candy", [0x7E3C6E, 0xEE4B7C, 0xF58FB0, 0xC6A0E8, 0xFFF6F3]);
    pub const SUMI: Self = Self::new("sumi", "Sumi", [0x14120F, 0x37322D, 0x8A8378, 0xD9D2C3, 0xF1ECE0]);
    pub const SWISS: Self = Self::new("swiss", "Swiss", [0x161311, 0xDE5230, 0x2B4C9B, 0xC9BFA9, 0xF1ECE1]);
    pub const GOLDEN: Self = Self::new("golden", "Golden", [0x0C0703, 0x3E2106, 0xB96B10, 0xF6B53C, 0xFFE7A6]);
    pub const IRIS: Self = Self::new("iris", "Iris", [0x11122C, 0x3F33C8, 0x8478EE, 0xC7B3E8, 0xF2E9F2]);
    pub const FOREST: Self = Self::new("forest", "Forest", [0x0E2C22, 0x2F6B4C, 0xD2572E, 0xC9BE95, 0xEFE9D6]);
    pub const FOIL: Self = Self::new("foil", "Foil", [0x050507, 0x15171C, 0xF0482A, 0x6FA8FF, 0xFFFFFF]);
    pub const SKY: Self = Self::new("sky", "Sky", [0x101A3E, 0x2F55E0, 0xF2703E, 0xF9B79A, 0xE6E8F0]);
    pub const CAT: Self = Self::new("cat", "Cat", [0x12283F, 0x1E86C8, 0xE5386E, 0xF8C347, 0xFFFAF4]);

    pub const ALL: [Self; 22] = [
        Self::EMBER,
        Self::COBALT,
        Self::ORCHID,
        Self::MOSS,
        Self::BONE,
        Self::ACID,
        Self::LAGOON,
        Self::PLUM,
        Self::RUST,
        Self::ICE,
        Self::FLARE,
        Self::RING,
        Self::SPECTRAL,
        Self::CANDY,
        Self::SUMI,
        Self::SWISS,
        Self::GOLDEN,
        Self::IRIS,
        Self::FOREST,
        Self::FOIL,
        Self::SKY,
        Self::CAT,
    ];

    /// Dark to light, on a dark ground.
    pub const DARK: [Self; 10] =
        [Self::EMBER, Self::COBALT, Self::ORCHID, Self::LAGOON, Self::PLUM, Self::MOSS, Self::ACID, Self::RUST, Self::ICE, Self::BONE];
}

/// Oklab by Björn Ottosson, bottosson.github.io/posts/oklab. The matrices are rounded to four places.
pub fn oklab(c: [f32; 3]) -> [f32; 3] {
    let l = (0.4122 * c[0] + 0.5363 * c[1] + 0.0514 * c[2]).cbrt();
    let m = (0.2119 * c[0] + 0.6807 * c[1] + 0.1074 * c[2]).cbrt();
    let s = (0.0883 * c[0] + 0.2817 * c[1] + 0.6300 * c[2]).cbrt();
    [0.2105 * l + 0.7936 * m - 0.0041 * s, 1.9780 * l - 2.4286 * m + 0.4506 * s, 0.0259 * l + 0.7828 * m - 0.8087 * s]
}

pub fn linear_rgb(c: [f32; 3]) -> [f32; 3] {
    let l = (c[0] + 0.3963 * c[1] + 0.2158 * c[2]).powf(3.0);
    let m = (c[0] - 0.1056 * c[1] - 0.0639 * c[2]).powf(3.0);
    let s = (c[0] - 0.0895 * c[1] - 1.2915 * c[2]).powf(3.0);
    [4.0767 * l - 3.3077 * m + 0.2310 * s, -1.2684 * l + 2.6098 * m - 0.3413 * s, -0.0042 * l - 0.7034 * m + 1.7076 * s]
        .map(|v: f32| v.clamp(0.0, 1.0))
}
