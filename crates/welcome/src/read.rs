//! Whether words can be read on what lies behind them: how much of a shade they need there, and in which colour it doesn't look
//! like a stain.

use freshcoat_ui::motion::{lerp, smoothstep};
use gpui::{Hsla, Rgba};

use freshcoat_film::chroma;
pub(crate) use freshcoat_film::luminance;

/// The least a line of text and a title in poster type stand out, as WCAG counts it, with a little to spare: these go by the
/// lightness of a place, and it is drawn in colours and with grain.
pub const LINE: f32 = 4.5 * 1.16;
pub const TITLE: f32 = 3.0 * 1.12;

/// The light of `fg` of the theme, and of the dark ink that takes its place on a pale picture.
const CREAM: f32 = 0.8;
const DARK: f32 = 0.0065;
/// How grey a shade is under cream words, and how grey the light under dark ones, whatever their hue.
const TINT: f32 = 0.24;
const PALE: f32 = 0.93;
/// How much deeper a colour gets in the shade: as many coats of the same glaze. A pale one takes many until it can be seen which it
/// is, and so does yellow, which becomes amber that way and never olive.
const COATS: [f32; 2] = [1.5, 4.0];

/// Greys are counted as they are written in a picture, 0 to 1.
fn grey(power: f32) -> f32 {
    power.max(0.0).powf(1.0 / 2.2)
}

/// What the words are written in, and with that what has to be under them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ink {
    #[default]
    Cream,
    Dark,
}

impl Ink {
    pub fn color(self) -> Hsla {
        match self {
            Self::Cream => freshcoat_ui::fg(),
            Self::Dark => Rgba { r: 0.09, g: 0.075, b: 0.085, a: 1.0 }.into(),
        }
    }

    /// How dense a shade (a light under dark words) they need so that they stand out by `need` on a grey like this.
    pub fn needs(self, behind: f32, need: f32) -> f32 {
        let much = match self {
            Self::Cream => {
                let most = grey((CREAM + 0.05) / need - 0.05);
                (behind - most) / (behind - TINT).max(1e-3)
            }
            Self::Dark => {
                let least = grey((DARK + 0.05) * need - 0.05);
                (least - behind) / (PALE - behind).max(1e-3)
            }
        };
        much.clamp(0.0, 1.0)
    }

    /// What it is made of over this colour: a deep tone of the very same, or a pale one.
    pub fn under(self, color: [f32; 3]) -> [f32; 3] {
        match self {
            Self::Cream => {
                let most = color.iter().copied().fold(1e-3, f32::max);
                let [red, green, blue] = color;
                let warm = if red >= green && green >= blue { smoothstep(0.2, 0.5, green - blue) } else { 0.0 };
                let pale = 1.0 - smoothstep(0.2, 0.6, chroma(color));
                let coats = lerp(COATS[0], COATS[1], pale.max(warm));
                let deep = color.map(|part| (part / most).powf(2.2 * coats));
                let light = luminance(deep).max(1e-3);
                // So many coats find a hue in every grey, and silver would lie in a pink or blue fog.
                let hued = smoothstep(0.05, 0.12, chroma(color));
                deep.map(|part| lerp(TINT, grey((part * TINT.powf(2.2) / light).min(1.0)), hued))
            }
            Self::Dark => {
                let light = luminance(color);
                let much = ((PALE - light) / (1.0 - light).max(1e-3)).clamp(0.0, 1.0);
                color.map(|part| part + (1.0 - part) * much)
            }
        }
    }
}

/// How far a colour is from grey, and in which direction.
fn hue_of(color: [f32; 3]) -> [f32; 3] {
    let middle = color.iter().sum::<f32>() / 3.0;
    color.map(|part| part - middle)
}

fn length(of: [f32; 3]) -> f32 {
    of.iter().map(|part| part * part).sum::<f32>().sqrt()
}

/// What is seen of several colours, each with its weight: a little of a strong one is what catches the eye among greys.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mix {
    sum: [f32; 3],
    much: f32,
    /// How strong they are, each for itself.
    strong: f32,
}

impl Mix {
    pub fn add(&mut self, color: [f32; 3], much: f32) {
        let much = much * (chroma(color).powi(2) + 0.004);
        let own = Self { sum: color, much: 1.0, strong: length(hue_of(color)) };
        *self = self.and(&own, much);
    }

    pub fn and(self, other: &Self, much: f32) -> Self {
        Self {
            sum: std::array::from_fn(|part| self.sum[part] + other.sum[part] * much),
            much: self.much + other.much * much,
            strong: self.strong + other.strong * much,
        }
    }

    /// Orange and blue side by side are grey together. The mauve between them is in no picture and would be a stain on it.
    pub fn color(self) -> [f32; 3] {
        let color = self.sum.map(|sum| sum / self.much.max(1e-6));
        let own = hue_of(color);
        let agree = length(own) * self.much / self.strong.max(1e-6);
        let much = smoothstep(0.48, 0.66, agree);
        std::array::from_fn(|part| color[part] - own[part] * (1.0 - much))
    }
}

impl FromIterator<([f32; 3], f32)> for Mix {
    fn from_iter<T: IntoIterator<Item = ([f32; 3], f32)>>(colors: T) -> Self {
        colors.into_iter().fold(Self::default(), |mut mix, (color, much)| {
            mix.add(color, much);
            mix
        })
    }
}

/// The colour a place takes its shade from: what is `near`, or if the place itself is pale, what is `strong` in the picture. Cream
/// in the light of a teal ring would get brown, and paper beside a blue shape a blue haze.
pub fn among(place: [f32; 3], near: [f32; 3], strong: [f32; 3]) -> [f32; 3] {
    let pale = 1.0 - smoothstep(0.15, 0.45, chroma(place));
    std::array::from_fn(|part| lerp(near[part], strong[part], pale))
}

/// Which ink a title takes on a picture of its own, by how light that is place by place. It stays with the one it has while both
/// would do.
pub fn ink_on(lights: impl Iterator<Item = f32>, now: Ink) -> Ink {
    let (mut cream, mut dark, mut count) = (0.0, 0.0, 0.0);
    for light in lights {
        cream += Ink::Cream.needs(light, TITLE);
        dark += Ink::Dark.needs(light, TITLE);
        count += 1.0;
    }
    let much = (cream - dark) / f32::max(count, 1.0);
    let enough = if now == Ink::Dark { 0.16 } else { 0.3 };
    if much > enough { Ink::Dark } else { Ink::Cream }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stands(ink: Ink, behind: f32, dense: f32) -> f32 {
        let there = |to: f32| (behind + (to - behind) * dense).powf(2.2) + 0.05;
        match ink {
            Ink::Cream => (CREAM + 0.05) / there(TINT),
            Ink::Dark => there(PALE) / (DARK + 0.05),
        }
    }

    #[test]
    fn silver_gets_a_grey_shade() {
        for nearly in [[0.62, 0.62, 0.65], [0.3, 0.29, 0.31], [0.8, 0.8, 0.78]] {
            assert!(chroma(Ink::Cream.under(nearly)) < 0.02, "{nearly:?}");
        }
    }

    #[test]
    fn a_shade_is_just_dense_enough() {
        for (ink, need) in [(Ink::Cream, LINE), (Ink::Cream, TITLE), (Ink::Dark, LINE), (Ink::Dark, TITLE)] {
            for step in 0..=20 {
                let behind = step as f32 / 20.0;
                let dense = ink.needs(behind, need);
                let stands = stands(ink, behind, dense);
                assert!(stands > need * 0.99, "{ink:?} {behind} {need}: {stands}");
                assert!(dense == 0.0 || stands < need * 1.02, "{ink:?} {behind} {need}: {stands} with {dense}");
            }
        }
    }

    fn hue(color: [f32; 3]) -> (f32, f32) {
        let [r, g, b] = Ink::Cream.under(color);
        let ink = Hsla::from(Rgba { r, g, b, a: 1.0 });
        (ink.h * 360.0, ink.s)
    }

    #[test]
    fn a_shade_is_a_deep_tone_of_what_it_lies_on() {
        for (name, color, hues) in [
            ("blue", [0.35, 0.6, 0.95], 205.0..240.0),
            ("mint", [0.72, 0.94, 0.86], 145.0..175.0),
            ("green", [0.2, 0.62, 0.38], 128.0..150.0),
            ("yellow", [0.95, 0.77, 0.35], 15.0..35.0),
            ("cream", [0.96, 0.93, 0.86], 25.0..50.0),
            ("salmon", [0.95, 0.65, 0.6], 0.0..15.0),
            ("lilac", [0.78, 0.72, 0.92], 245.0..265.0),
        ] {
            let (hue, much) = hue(color);
            assert!(hues.contains(&hue) && much > 0.1, "{name}: {hue} {much}");
            assert!((luminance(Ink::Cream.under(color).map(|part| part.powf(2.2))) - TINT.powf(2.2)).abs() < 0.004, "{name}");
        }
        assert!(hue([0.4, 0.4, 0.4]).1 < 0.01, "a grey picture keeps its grey");
    }

    #[test]
    fn cream_in_a_teal_picture_gets_a_teal_shade_and_a_strong_place_its_own() {
        let teal = [0.05, 0.55, 0.52];
        let strong = Mix::from_iter([(teal, 1.0), ([0.95, 0.97, 0.85], 1.0), ([0.02, 0.05, 0.05], 3.0)]).color();
        assert!((150.0..190.0).contains(&hue(among([0.95, 0.97, 0.85], [0.95, 0.97, 0.85], strong)).0));
        assert!(!(150.0..190.0).contains(&hue([0.95, 0.97, 0.85]).0));
        let orange = [0.95, 0.45, 0.15];
        assert_eq!(among(orange, orange, strong), orange);
    }

    #[test]
    fn paper_between_orange_and_blue_gets_no_colour_that_is_neither() {
        let (orange, blue, paper) = ([0.98, 0.35, 0.2], [0.15, 0.27, 0.87], [0.93, 0.9, 0.87]);
        for share in [0.4, 0.5, 0.6] {
            let strong = Mix::from_iter([(orange, share), (blue, 1.0 - share), (paper, 2.0)]).color();
            let [red, green, violet] = Ink::Cream.under(among(paper, blue, strong));
            assert!(red - violet < 0.12 && violet - red < 0.05 && red.max(violet) - green < 0.1, "{share}: {red} {green} {violet}");
        }
        let warm = Mix::from_iter([(orange, 1.0), ([0.95, 0.77, 0.35], 1.0)]).color();
        assert!(chroma(warm) > 0.4, "relatives keep their colour");
    }

    #[test]
    fn a_dark_picture_gets_none_and_neither_does_a_pale_one_under_dark_words() {
        assert_eq!((Ink::Cream.needs(0.3, LINE), Ink::Cream.needs(0.45, TITLE)), (0.0, 0.0));
        assert_eq!((Ink::Dark.needs(0.6, LINE), Ink::Dark.needs(0.5, TITLE)), (0.0, 0.0));
    }

    #[test]
    fn pale_pictures_take_dark_words_and_no_flicker_between_the_two() {
        let on = |light: f32, now| ink_on([light; 8].into_iter(), now);
        for now in [Ink::Cream, Ink::Dark] {
            assert_eq!((on(0.85, now), on(0.35, now)), (Ink::Dark, Ink::Cream));
        }
        let between = 0.57;
        assert_eq!((on(between, Ink::Cream), on(between, Ink::Dark)), (Ink::Cream, Ink::Dark));
        // Half of it dark: cream needs less than dark words would.
        assert_eq!(ink_on([0.8, 0.1].into_iter(), Ink::Cream), Ink::Cream);
    }
}
