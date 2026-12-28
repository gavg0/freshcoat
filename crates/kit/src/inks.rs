use crate::{
    collection::SunLight,
    palette::{RGB, linear_rgb, oklab},
    recipe::Recipe,
};

impl SunLight {
    /// What the light does to colours, dark to light.
    pub fn ramp(self) -> [RGB; 5] {
        match self {
            Self::Dawn => [0x2E2F58, 0x7D6A9C, 0xD48FA6, 0xF9B9A0, 0xFFE3CC],
            Self::Morning => [0x3E6C92, 0x79A9CB, 0xB5D3E2, 0xEADFCB, 0xFFF6E6],
            Self::Noon => [0x1258A8, 0x2E8BDB, 0x79C6F2, 0xC4E8F7, 0xFFFFFF],
            Self::Golden => [0x6B2A08, 0xC25A12, 0xF09A2C, 0xFBC765, 0xFFF0C2],
            Self::Sunset => [0x1C1240, 0x6A1F63, 0xC4356A, 0xF56A45, 0xFFB878],
            Self::Night => [0x04060E, 0x0A1530, 0x182C5C, 0x35569C, 0x8FB0EA],
        }
        .map(RGB::code)
    }
}

/// What the shader reads: the five colours in this light, then paper, ink, two spot inks and an empty one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inks {
    pub linear: [[f32; 4]; 10],
}

impl Inks {
    pub fn new(recipe: &Recipe) -> Self {
        let own = recipe.colors.map(|color| color.lab());
        let lit = match recipe.light {
            Some(light) => {
                let keep: f32 = if light == SunLight::Golden { 0.18 } else { 0.32 };
                let days = light.ramp().map(|color| color.lab());
                std::array::from_fn(|index| {
                    let (own, day): ([f32; 3], [f32; 3]) = (own[index], days[index]);
                    let mut c: [f32; 3] = std::array::from_fn(|i| own[i] * keep + day[i] * (1.0 - keep));
                    c[0] = own[0] * 0.1 + day[0] * 0.9;
                    c[1] *= 1.12;
                    c[2] *= 1.12;
                    oklab(linear_rgb(c))
                })
            }
            None => own,
        };
        // Print effects need paper and ink, and not every palette runs from dark to light.
        let mut order = [0, 1, 2, 3, 4];
        order.sort_by(|a, b| lit[*a][0].total_cmp(&lit[*b][0]));
        let mut paper = lit[order[4]];
        let mut ink = lit[order[0]];
        if paper[0] < 0.88 {
            paper = [0.93, paper[1] * 0.22, paper[2] * 0.22 + 0.012];
        }
        ink[0] = ink[0].min(0.26);
        let strength = |index: usize| lit[index][1].hypot(lit[index][2]);
        let mut spots = [order[1], order[2], order[3]];
        spots.sort_by(|a, b| strength(*b).total_cmp(&strength(*a)));
        let mut spots = [spots[0], spots[1]];
        spots.sort_by(|a, b| lit[*a][0].total_cmp(&lit[*b][0]));
        let all = [lit[0], lit[1], lit[2], lit[3], lit[4], paper, ink, lit[spots[0]], lit[spots[1]]];
        let mut linear = [[0.0; 4]; 10];
        for (slot, lab) in linear.iter_mut().zip(all) {
            let [r, g, b] = linear_rgb(lab);
            *slot = [r, g, b, 1.0];
        }
        Self { linear }
    }

    /// The five colours as they look in this light.
    pub fn lit(recipe: &Recipe) -> [RGB; 5] {
        let linear = Self::new(recipe).linear;
        std::array::from_fn(|index| RGB::from_linear([linear[index][0], linear[index][1], linear[index][2]]))
    }
}

impl Recipe {
    /// The five colours in the recipe's light.
    pub fn lit_colors(&self) -> [RGB; 5] {
        if self.light.is_none() { self.colors } else { Inks::lit(self) }
    }

    /// A photo that is seen in its own colours: nothing on it draws with the five.
    pub fn shows_photo_colors(&self) -> bool {
        self.photo().is_some() && !self.layers.iter().any(|layer| layer.is_on && layer.uses_colors())
    }

    /// A strong colour of the picture that reads on a light sheet.
    pub fn accent_ink(&self) -> RGB {
        let mut best: Option<RGB> = None;
        for color in self.lit_colors() {
            let lightness = color.lightness();
            if lightness < 0.72 && lightness > 0.2 && best.is_none_or(|best| best.chroma() < color.chroma()) {
                best = Some(color);
            }
        }
        best.unwrap_or(RGB::DARK)
    }
}
