//! What Shuffle has learned from "Keep" and "Not this", and how that loads its dice.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::{effects::EffectKind, palette::RGB, recipe::Recipe, shapes::ShapeKind, shuffler::ShuffleOptions};

/// What somebody can like about a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Shape(ShapeKind),
    Effect(EffectKind),
    /// Nothing on top.
    Plain,
    Colors(Tint),
    Dark,
    Light,
}

/// Colours the way somebody would name them at a glance. There are too many palettes to learn each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tint {
    Warm,
    Green,
    Blue,
    Purple,
    Quiet,
    Colorful,
}

impl Tint {
    pub const ALL: [Self; 6] = [Self::Warm, Self::Green, Self::Blue, Self::Purple, Self::Quiet, Self::Colorful];

    pub fn of(colors: &[RGB; 5]) -> Self {
        let labs = colors.map(|color| color.lab());
        let (a, b) = labs.iter().fold((0.0, 0.0), |(a, b), lab| (a + lab[1], b + lab[2]));
        let whole: f32 = labs.iter().map(|lab| lab[1].hypot(lab[2])).sum();
        if whole < 0.24 {
            return Self::Quiet;
        }
        // Colours from all around take each other away.
        if a.hypot(b) < whole * 0.62 {
            return Self::Colorful;
        }
        match b.atan2(a).to_degrees().rem_euclid(360.0) {
            hue if (100.0..205.0).contains(&hue) => Self::Green,
            hue if (205.0..283.0).contains(&hue) => Self::Blue,
            hue if (283.0..360.0).contains(&hue) || hue < 15.0 => Self::Purple,
            _ => Self::Warm,
        }
    }
}

impl Part {
    pub fn of(recipe: &Recipe) -> Vec<Self> {
        let shown = || recipe.layers.iter().filter(|layer| layer.is_on).map(|layer| layer.kind);
        let mut parts: Vec<_> = recipe.shape().map(ShapeKind::as_listed).map(Self::Shape).into_iter().collect();
        for kind in shown() {
            if !parts.contains(&Self::Effect(kind)) {
                parts.push(Self::Effect(kind));
            }
        }
        if shown().all(|kind| kind == EffectKind::Text) {
            parts.push(Self::Plain);
        }
        parts.push(Self::Colors(Tint::of(&recipe.colors)));
        // Stipple puts every picture on paper.
        let is_light = recipe.shape().is_some_and(ShapeKind::is_on_light_ground) || shown().any(|kind| kind == EffectKind::Stipple);
        parts.push(if is_light { Self::Light } else { Self::Dark });
        parts
    }

    /// Whether somebody chose it, so meeting it says nothing.
    fn is_set(self, options: &ShuffleOptions) -> bool {
        match self {
            Self::Shape(_) | Self::Dark | Self::Light => options.shape.is_some(),
            Self::Effect(EffectKind::Text) => options.text != Default::default(),
            Self::Effect(_) | Self::Plain => options.effects.is_some(),
            Self::Colors(_) => options.colors.is_some(),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Shape(shape) => shape.title(),
            Self::Effect(EffectKind::Text) => "Big letters",
            // There is a shape of that name.
            Self::Effect(EffectKind::Lines) => "Printed lines",
            Self::Effect(kind) => kind.title(),
            Self::Plain => "Nothing on top",
            Self::Colors(Tint::Warm) => "Warm",
            Self::Colors(Tint::Green) => "Green",
            Self::Colors(Tint::Blue) => "Blue",
            Self::Colors(Tint::Purple) => "Pink and purple",
            Self::Colors(Tint::Quiet) => "Quiet colours",
            Self::Colors(Tint::Colorful) => "Many colours",
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }

    /// As it is in the file.
    pub fn key(self) -> String {
        match self {
            Self::Shape(shape) => format!("shape.{}", shape.raw_value()),
            Self::Effect(kind) => format!("effect.{}", kind.raw_value()),
            Self::Plain => "effect.none".into(),
            Self::Colors(tint) => format!("colours.{tint:?}").to_lowercase(),
            Self::Dark => "ground.dark".into(),
            Self::Light => "ground.light".into(),
        }
    }

    pub fn all() -> impl Iterator<Item = Self> {
        let shapes = ShapeKind::all().into_iter().map(Self::Shape);
        let effects = EffectKind::all().into_iter().map(Self::Effect);
        shapes.chain(effects).chain(Tint::ALL.into_iter().map(Self::Colors)).chain([Self::Plain, Self::Dark, Self::Light])
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Count {
    #[serde(default)]
    kept: u32,
    #[serde(default)]
    not: u32,
}

impl Count {
    fn all(self) -> u32 {
        self.kept.saturating_add(self.not)
    }

    fn side(&mut self, is_kept: bool) -> &mut u32 {
        if is_kept { &mut self.kept } else { &mut self.not }
    }
}

/// How often each part was kept and how often not.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Taste {
    answers: Count,
    /// By `Part::key`. What another version wrote stays.
    parts: BTreeMap<String, Count>,
}

impl<'de> Deserialize<'de> for Taste {
    /// Never fails: what can't be read counts as not known.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let read = |value: &Value| Count::deserialize(value).unwrap_or_default();
        let value = Value::deserialize(deserializer)?;
        let parts = value.get("parts").and_then(Value::as_object);
        Ok(Self {
            answers: value.get("answers").map(read).unwrap_or_default(),
            parts: parts.map(|parts| parts.iter().map(|(key, count)| (key.clone(), read(count))).collect()).unwrap_or_default(),
        })
    }
}

impl Taste {
    /// So many answers before it says or does anything.
    pub const ENOUGH: u32 = 5;
    /// Then the old ones count half, so a taste can change.
    const MOST: u32 = 160;
    const LIKES: usize = 3;
    const DISLIKES: usize = 2;

    pub fn is_empty(&self) -> bool {
        self.answers.all() == 0 && self.parts.is_empty()
    }

    pub fn is_known(&self) -> bool {
        self.answers.all() >= Self::ENOUGH
    }

    /// What was learned from the answer, for `unlearn`. Parts somebody chose teach nothing.
    pub fn learn(&mut self, recipe: &Recipe, options: &ShuffleOptions, is_kept: bool) -> Vec<Part> {
        let parts: Vec<_> = Part::of(recipe).into_iter().filter(|part| !part.is_set(options)).collect();
        if self.answers.all() >= Self::MOST {
            for count in self.parts.values_mut().chain([&mut self.answers]) {
                *count = Count { kept: count.kept / 2, not: count.not / 2 };
            }
        }
        *self.answers.side(is_kept) += 1;
        for part in &parts {
            *self.parts.entry(part.key()).or_default().side(is_kept) += 1;
        }
        parts
    }

    pub fn unlearn(&mut self, parts: &[Part], is_kept: bool) {
        let less = |count: &mut Count| {
            let side = count.side(is_kept);
            *side = side.saturating_sub(1);
        };
        less(&mut self.answers);
        for part in parts {
            self.parts.entry(part.key()).and_modify(less);
        }
        self.parts.retain(|_, count| count.all() > 0);
    }

    /// Begins anew with this one.
    pub fn forget(&mut self, part: Part) {
        self.parts.remove(&part.key());
    }

    /// Above 0 it is kept more often than other pictures, below less often. Few answers say little.
    pub fn lean(&self, part: Part) -> f32 {
        let Some(count) = self.parts.get(&part.key()) else { return 0.0 };
        let usual = (self.answers.kept as f32 + 1.0) / (self.answers.all() as f32 + 2.0);
        // Somebody who keeps everything still likes something, and somebody who keeps nothing dislikes it.
        let usual = usual.clamp(0.25, 0.6);
        (count.kept as f32 - usual * count.all() as f32) / (count.all() as f32 + 2.0)
    }

    pub fn likes(&self) -> Vec<Part> {
        self.most(Self::LIKES, |part| Some(self.lean(part)).filter(|lean| *lean >= 0.18))
    }

    pub fn dislikes(&self) -> Vec<Part> {
        self.most(Self::DISLIKES, |part| Some(-self.lean(part)).filter(|lean| *lean >= 0.15))
    }

    fn most(&self, count: usize, how: impl Fn(Part) -> Option<f32>) -> Vec<Part> {
        if !self.is_known() {
            return Vec::new();
        }
        let mut found: Vec<_> = Part::all().filter_map(|part| Some((how(part)?, part))).collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.into_iter().take(count).map(|(_, part)| part).collect()
    }

    /// How much more often than by chance a picture like this should come. 1 without a taste.
    pub fn weight(&self, recipe: &Recipe) -> f32 {
        const PULL: f32 = 4.5;
        (Part::of(recipe).into_iter().map(|part| self.lean(part)).sum::<f32>() * PULL).exp()
    }
}

#[cfg(test)]
mod tests;
