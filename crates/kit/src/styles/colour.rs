//! Colours as somebody sees them: how light, how strong, and which one.

use crate::{
    palette::{RGB, linear_rgb},
    recipe::Recipe,
    shapes::ShapeKind,
};

/// The colours somebody can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hue {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Violet,
    Pink,
    White,
}

impl Hue {
    pub const ALL: [Self; 8] = [Self::Red, Self::Orange, Self::Yellow, Self::Green, Self::Blue, Self::Violet, Self::Pink, Self::White];

    pub fn title(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Violet => "Violet",
            Self::Pink => "Pink",
            Self::White => "White",
        }
    }

    pub fn named(text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        match text.as_str() {
            "purple" => Some(Self::Violet),
            "grey" | "gray" | "black" | "no colour" | "no color" => Some(Self::White),
            _ => Self::ALL.into_iter().find(|hue| hue.title().to_lowercase() == text),
        }
    }

    /// Where it lies on the wheel. White is nowhere.
    pub(super) fn degrees(self) -> Option<f32> {
        self.span().map(|[_, own, _]| own)
    }

    /// The same between how far a colour may lie on either side of it and still go by its name. A step from blue to violet is
    /// short, one to turquoise is long.
    fn span(self) -> Option<[f32; 3]> {
        Some(match self {
            Self::Red => [12.0, 28.0, 38.0],
            Self::Orange => [46.0, 60.0, 76.0],
            Self::Yellow => [74.0, 89.0, 100.0],
            Self::Green => [128.0, 160.0, 192.0],
            Self::Blue => [220.0, 257.0, 264.0],
            Self::Violet => [278.0, 295.0, 312.0],
            Self::Pink => [-16.0, 2.0, 14.0],
            Self::White => return None,
        })
    }
}

/// Lightness, strength and degrees.
fn lch(color: RGB) -> [f32; 3] {
    let [light, a, b] = color.lab();
    [light, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0)]
}

/// The middle ones cover more of a picture than its shadows and its lights.
const SEEN: [f32; 5] = [0.3, 0.8, 1.5, 1.0, 0.4];

/// What somebody would call these colours. Grey ones have none.
pub(super) fn hue_of(colors: &[RGB; 5]) -> Option<f32> {
    hue(colors, SEEN)
}

/// The same for a picture. How much of each colour is seen was measured in 4000 drawn ones: metal is its two darkest with
/// thin edges in the others, so dark petrol with pink edges is petrol.
pub(super) fn hue_in(picture: &Recipe) -> Option<f32> {
    let seen = match picture.shape() {
        Some(ShapeKind::Foil) => [2.1, 1.4, 0.1, 0.2, 0.1],
        Some(ShapeKind::Pour) => [1.1, 0.5, 0.5, 1.0, 0.9],
        Some(ShapeKind::Sheets) => [0.5, 0.6, 1.1, 1.2, 0.6],
        _ => SEEN,
    };
    hue(&picture.colors, seen)
}

/// The hue of the colour that is seen most, together with those near it.
fn hue(colors: &[RGB; 5], seen: [f32; 5]) -> Option<f32> {
    const LEAST: f32 = 0.16;
    const NEAR: f32 = 60.0;
    let all = colors.map(lch);
    if all.iter().map(|[_, strength, _]| strength).sum::<f32>() < LEAST {
        return None;
    }
    let weight = |at: usize| seen[at] * all[at][1];
    let first = (0..5).max_by(|a, b| weight(*a).total_cmp(&weight(*b)))?;
    let (mut x, mut y) = (0.0, 0.0);
    for at in (0..5).filter(|at| apart(all[*at][2], all[first][2]) < NEAR) {
        let (sin, cos) = all[at][2].to_radians().sin_cos();
        x += cos * weight(at);
        y += sin * weight(at);
    }
    Some(y.atan2(x).to_degrees().rem_euclid(360.0))
}

/// The way from one to the other, the short way round.
pub(super) fn apart(a: f32, b: f32) -> f32 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

pub(super) fn turned(colors: &[RGB; 5], by: f32, strength: f32) -> [RGB; 5] {
    colors.map(|color| {
        let [light, own, degrees] = lch(color);
        of([light, own * strength, degrees + by])
    })
}

/// A grey one in this colour.
pub(super) fn tinted(colors: &[RGB; 5], wanted: f32) -> [RGB; 5] {
    /// The middle takes more of it than the ends, which would lose their black and white.
    const MOST: [f32; 5] = [0.03, 0.06, 0.1, 0.09, 0.03];
    let mut at = 0;
    colors.map(|color| {
        at += 1;
        of([lch(color)[0], MOST[at - 1], wanted])
    })
}

/// From the darkest to the lightest, the first two as dark as a night.
pub(super) fn on_dark(colors: &[RGB; 5]) -> [RGB; 5] {
    const MOST: [f32; 5] = [0.17, 0.36, 0.7, 1.0, 1.0];
    let mut all = colors.map(lch);
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut at = 0;
    all.map(|[light, strength, degrees]| {
        at += 1;
        let own = light.min(MOST[at - 1]);
        // What gets darker is as strong as before for its lightness.
        of([own, strength * (own / light.max(0.01)).sqrt(), degrees])
    })
}

/// The nearest that a display can show. A colour too strong for it gets paler, as cutting it off would make another one of it.
fn of([light, mut strength, degrees]: [f32; 3]) -> RGB {
    let (sin, cos) = degrees.to_radians().sin_cos();
    loop {
        let color = RGB::from_linear(linear_rgb([light, strength * cos, strength * sin])).as_saved();
        if strength < 0.03 || apart(lch(color)[2], degrees) < 4.0 {
            return color;
        }
        strength *= 0.93;
    }
}

/// The same colours around the one that was asked for, and `by` degrees beside it. Those that lie far from the main one come
/// closer, or red lights would still make a blue picture look red.
pub(super) fn around(colors: &[RGB; 5], own: f32, hue: Hue, by: f32) -> [RGB; 5] {
    const CLOSER: f32 = 0.4;
    let Some([from, wanted, to]) = hue.span() else { return *colors };
    colors.map(|color| {
        let [light, strength, degrees] = lch(color);
        let off = (degrees - own + 180.0).rem_euclid(360.0) - 180.0;
        of([light, strength, (wanted + by + off * CLOSER).clamp(from, to)])
    })
}

/// Where a picture stands among the others: from red round to pink, then those without a colour. When one colour was asked for,
/// from dark to light.
pub fn order(picture: &Recipe, hue: Option<Hue>) -> f32 {
    let light = picture.colors.iter().map(RGB::lightness).sum::<f32>() / 5.0;
    match hue_in(picture) {
        _ if hue.is_some() => light,
        Some(own) => (own + 15.0) % 360.0 + light * 6.0,
        None => 400.0 + light,
    }
}
