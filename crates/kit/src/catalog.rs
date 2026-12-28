use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParamStyle {
    /// 0.54 → "54 %"
    Percent,
    Number,
    Whole,
    Degrees,
    /// Named steps; the value is the index.
    Choice(&'static [&'static str]),
}

/// One setting of a shape or an effect: what the slider is called, its range and where the shader reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub id: &'static str,
    pub title: &'static str,
    pub range: RangeInclusive<f32>,
    pub standard: f32,
    pub style: ParamStyle,
    /// 0–3 → `a`, 4–7 → `b`.
    pub slot: usize,
    /// What a shuffle picks from. Narrower than `range` where the edges rarely look good.
    pub lucky: RangeInclusive<f32>,
}

pub(crate) const fn param(
    id: &'static str,
    title: &'static str,
    range: RangeInclusive<f32>,
    standard: f32,
    style: ParamStyle,
    slot: usize,
) -> Param {
    let lucky = RangeInclusive::new(*range.start(), *range.end());
    Param { id, title, range, standard, style, slot, lucky }
}

impl Param {
    pub(crate) const fn lucky(self, lucky: RangeInclusive<f32>) -> Self {
        let range = RangeInclusive::new(*self.range.start(), *self.range.end());
        Self { id: self.id, title: self.title, range, standard: self.standard, style: self.style, slot: self.slot, lucky }
    }

    pub fn snapped(&self, value: f32) -> f32 {
        let v = value.max(*self.range.start()).min(*self.range.end());
        match self.style {
            ParamStyle::Whole | ParamStyle::Degrees | ParamStyle::Choice(_) => v.round(),
            ParamStyle::Percent | ParamStyle::Number => v,
        }
    }

    pub fn text(&self, value: f32) -> String {
        match self.style {
            ParamStyle::Percent => format!("{} %", (value * 100.0).round() as i64),
            ParamStyle::Number => format!("{value:.2}"),
            ParamStyle::Whole => format!("{}", value.round() as i64),
            ParamStyle::Degrees => format!("{}°", value.round() as i64),
            ParamStyle::Choice(names) => {
                let index = (value.round().max(0.0) as usize).min(names.len().saturating_sub(1));
                names.get(index).copied().unwrap_or_default().to_owned()
            }
        }
    }
}

/// Characters from dark to light. The first one is a space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CharacterRamp {
    pub id: &'static str,
    pub title: &'static str,
    pub characters: &'static str,
}

impl CharacterRamp {
    pub const ALL: [Self; 8] = [
        Self { id: "plain", title: "Plain", characters: " .:-=+*#%@" },
        Self { id: "code", title: "Code", characters: " .,:;i1tfLCG08@" },
        Self { id: "shade", title: "Shade", characters: " \u{2591}\u{2592}\u{2593}\u{2588}" },
        Self { id: "bits", title: "Bits", characters: " 01" },
        Self { id: "kana", title: "Kana", characters: " \u{30fb}\u{30ce}\u{30b7}\u{30cf}\u{30e9}\u{30ed}\u{30f2}\u{30cd}\u{7fd4}" },
        Self { id: "shapes", title: "Shapes", characters: " \u{00b7}\u{25e6}\u{25cb}\u{25d0}\u{25cf}" },
        Self { id: "beads", title: "Beads", characters: " \u{00b7}\u{2219}\u{2022}\u{25cf}" },
        Self { id: "strokes", title: "Strokes", characters: " \u{00b7}-+=\u{2261}#" },
    ];

    pub const PLAIN: Self = Self::ALL[0];
}
