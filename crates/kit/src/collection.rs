use crate::{CollectionID, Date, PictureID, json, new_id};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

/// The six lights of a day, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SunLight {
    Dawn,
    Morning,
    Noon,
    Golden,
    Sunset,
    Night,
}

impl SunLight {
    pub const ALL: [Self; 6] = [Self::Dawn, Self::Morning, Self::Noon, Self::Golden, Self::Sunset, Self::Night];

    pub fn title(self) -> &'static str {
        match self {
            Self::Dawn => "Dawn",
            Self::Morning => "Morning",
            Self::Noon => "Noon",
            Self::Golden => "Golden hour",
            Self::Sunset => "Sunset",
            Self::Night => "Night",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Single,
    #[default]
    Interval,
    Sun,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Single, Self::Interval, Self::Sun];

    pub fn title(self) -> &'static str {
        match self {
            Self::Single => "Single",
            Self::Interval => "Interval",
            Self::Sun => "Sun",
        }
    }

    /// SF Symbol
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Single => "photo",
            Self::Interval => "timer",
            Self::Sun => "sun.max",
        }
    }
}

/// Pictures that share a rhythm. Each mode keeps its own setup, so switching back and forth loses nothing.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperCollection {
    pub id: CollectionID,
    pub name: String,
    pub mode: Mode,
    /// In order. Every picture any mode uses is in here.
    pub pictures: Vec<PictureID>,
    /// Single: which one stays up. `None` is the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub single: Option<PictureID>,
    pub interval: IntervalSetup,
    pub sun: SunSetup,
    /// Pictures for macOS's Focus modes. Kept in the document, never shown or acted on.
    pub focus: Vec<FocusRule>,
    /// While macOS is dark, only the pictures that are dark already. See `in_dark`.
    #[serde(default, deserialize_with = "or_false", skip_serializing_if = "std::ops::Not::not")]
    pub dark_only: bool,
    #[serde(with = "json::date")]
    pub created_at: Date,
    #[serde(with = "json::date")]
    pub updated_at: Date,
    #[serde(default, with = "json::date_option", skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<Date>,
    /// What `in_dark` shows in lights that aren't dark. Not part of the document, public only so
    /// `..collection` works elsewhere.
    #[doc(hidden)]
    #[serde(skip)]
    pub stand_ins: BTreeMap<SunLight, PictureSlot>,
}

fn or_false<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Option::<bool>::deserialize(deserializer).map(|value| value.unwrap_or(false))
}

impl WallpaperCollection {
    /// A new one, made now, as an interval.
    pub fn new(name: impl Into<String>, pictures: impl Into<Vec<PictureID>>) -> Self {
        let now = crate::now();
        Self {
            id: new_id(),
            name: name.into(),
            mode: Mode::Interval,
            pictures: pictures.into(),
            single: None,
            interval: IntervalSetup::default(),
            sun: SunSetup::default(),
            focus: Vec::new(),
            dark_only: false,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            stand_ins: BTreeMap::new(),
        }
    }

    /// The picture whose six lights the sun mode shows.
    pub fn sun_picture(&self) -> Option<&PictureID> {
        self.sun.picture.as_ref().or(self.pictures.first())
    }

    /// What the sun mode shows in one light: a swapped picture as it is, or the main one in that light.
    pub fn sun_slot(&self, light: SunLight) -> Option<PictureSlot> {
        if let Some(stand_in) = self.stand_ins.get(&light) {
            return Some(stand_in.clone());
        }
        if let Some(swapped) = self.sun.swaps.get(&light) {
            return Some(PictureSlot::new(swapped.clone()));
        }
        self.sun_picture().map(|picture| PictureSlot { picture: picture.clone(), light: Some(light) })
    }

    /// Everything its mode puts on the desktop: what has to be measured before `in_dark` can choose.
    pub fn shows(&self) -> Vec<PictureSlot> {
        let outside = self.single.iter().filter(|single| self.mode == Mode::Single && !self.pictures.contains(single));
        match self.mode {
            Mode::Sun => SunLight::ALL.into_iter().filter_map(|light| self.sun_slot(light)).collect(),
            Mode::Interval | Mode::Single => self.pictures.iter().chain(outside).cloned().map(PictureSlot::new).collect(),
        }
    }

    /// What it runs while macOS is dark: with `dark_only`, just the pictures that are dark already. When none is, all of
    /// them, as in light mode.
    ///
    /// Only for showing. Never save the result: pictures are missing from it.
    pub fn in_dark(&self, mut is_dark: impl FnMut(&PictureSlot) -> bool) -> Self {
        let mut copy = self.clone();
        if !self.dark_only {
            return copy;
        }
        match self.mode {
            Mode::Interval => {
                let dark: Vec<_> = self.pictures.iter().filter(|id| is_dark(&PictureSlot::new((*id).clone()))).cloned().collect();
                if !dark.is_empty() {
                    copy.pictures = dark;
                }
            }
            Mode::Single => {
                let start = self.single.as_ref().and_then(|single| self.pictures.iter().position(|id| id == single)).unwrap_or(0);
                // The chosen one can be a picture that isn't in the list.
                let mut ring = self.single.iter().chain(&self.pictures[start..]).chain(&self.pictures[..start]);
                if let Some(dark) = ring.find(|id| is_dark(&PictureSlot::new((*id).clone()))) {
                    copy.single = Some(dark.clone());
                }
            }
            Mode::Sun => {
                let Some(night) = self.sun_slot(SunLight::Night).filter(|night| is_dark(night)) else { return copy };
                for light in SunLight::ALL {
                    if self.sun_slot(light).is_some_and(|slot| !is_dark(&slot)) {
                        copy.stand_ins.insert(light, night.clone());
                    }
                }
            }
        }
        copy
    }
}

/// A picture, and the light it is shown in.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PictureSlot {
    pub picture: PictureID,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<SunLight>,
}

impl PictureSlot {
    /// The picture as it is.
    pub fn new(picture: impl Into<PictureID>) -> Self {
        Self { picture: picture.into(), light: None }
    }

    pub fn lit(picture: impl Into<PictureID>, light: SunLight) -> Self {
        Self { picture: picture.into(), light: Some(light) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntervalSetup {
    #[serde(deserialize_with = "json::whole")]
    pub minutes: i64,
    pub random: bool,
    /// Intervals of a day or more change at this minute of the day (540 is 09:00).
    #[serde(deserialize_with = "json::whole")]
    pub day_start: i64,
}

impl Default for IntervalSetup {
    fn default() -> Self {
        Self { minutes: 120, random: false, day_start: 540 }
    }
}

impl IntervalSetup {
    /// The steps − and + go through, in minutes: 5 min to 7 days.
    pub const STEPS: [i64; 14] = [5, 10, 15, 30, 60, 120, 180, 240, 360, 480, 720, 1440, 2880, 10080];

    pub fn new(minutes: i64) -> Self {
        Self { minutes: minutes.max(1), ..Self::default() }
    }

    /// A document from elsewhere can hold anything: a century is long enough, and a day has 1440 minutes.
    pub fn in_range(&self) -> Self {
        Self { minutes: self.minutes.clamp(1, 1440 * 36_525), day_start: self.day_start.rem_euclid(1440), ..*self }
    }

    /// "every 2 h", "every day"
    pub fn text(&self) -> String {
        if self.minutes == 1440 { "every day".to_owned() } else { format!("every {}", self.short()) }
    }

    /// "2 h", "1 day", "7 days"
    pub fn short(&self) -> String {
        match self.in_range().minutes {
            m if m < 1440 => span(m),
            1440 => "1 day".to_owned(),
            m => format!("{} days", m / 1440),
        }
    }

    pub fn stepped(&self, direction: i64) -> Self {
        let step = if direction > 0 {
            Self::STEPS.iter().find(|step| **step > self.minutes)
        } else {
            Self::STEPS.iter().rfind(|step| **step < self.minutes)
        };
        Self { minutes: step.copied().unwrap_or(self.minutes), ..*self }
    }
}

/// "45 min", "2 h", "1 h 8 min"
fn span(m: i64) -> String {
    match (m / 60, m % 60) {
        (0, _) => format!("{m} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, rest) => format!("{hours} h {rest} min"),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SunSetup {
    /// Shown in six lights. `None` is the collection's first picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PictureID>,
    /// Lights that show another picture, as it is.
    #[serde(default, deserialize_with = "by_light")]
    pub swaps: BTreeMap<SunLight, PictureID>,
    /// Lights whose start you moved. The others use `LightStart::standard`.
    #[serde(default, deserialize_with = "by_light")]
    pub starts: BTreeMap<SunLight, LightStart>,
}

/// Lights a newer version knows are left out.
fn by_light<'de, D: Deserializer<'de>, V: Deserialize<'de>>(deserializer: D) -> Result<BTreeMap<SunLight, V>, D::Error> {
    let raw = Option::<BTreeMap<String, V>>::deserialize(deserializer)?.unwrap_or_default();
    let light = |name: &str| SunLight::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name)).ok();
    Ok(raw.into_iter().filter_map(|(name, value)| Some((light(&name)?, value))).collect())
}

impl SunSetup {
    pub fn start(&self, light: SunLight) -> LightStart {
        self.starts.get(&light).copied().unwrap_or(LightStart::standard(light))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Anchor {
    Sunrise,
    Noon,
    Sunset,
}

/// When a light starts: minutes from a moment of the sun, so it moves with the seasons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LightStart {
    pub anchor: Anchor,
    #[serde(deserialize_with = "json::whole")]
    pub minutes: i64,
}

impl LightStart {
    pub const fn new(anchor: Anchor, minutes: i64) -> Self {
        Self { anchor, minutes }
    }

    pub const fn standard(light: SunLight) -> Self {
        match light {
            SunLight::Dawn => Self::new(Anchor::Sunrise, -34),
            SunLight::Morning => Self::new(Anchor::Sunrise, 30),
            SunLight::Noon => Self::new(Anchor::Noon, -83),
            SunLight::Golden => Self::new(Anchor::Sunset, -117),
            SunLight::Sunset => Self::new(Anchor::Sunset, -22),
            SunLight::Night => Self::new(Anchor::Sunset, 68),
        }
    }

    /// No light starts more than a day away from its moment.
    pub fn in_range(&self) -> Self {
        Self { minutes: self.minutes.clamp(-1440, 1440), ..*self }
    }

    /// "1 h 8 min after sunset"
    pub fn text(&self) -> String {
        let name = match self.anchor {
            Anchor::Sunrise => "sunrise",
            Anchor::Noon => "solar noon",
            Anchor::Sunset => "sunset",
        };
        if self.minutes == 0 {
            return format!("at {name}");
        }
        format!("{} {} {name}", span(self.minutes.saturating_abs()), if self.minutes < 0 { "before" } else { "after" })
    }
}

/// A picture that takes over while a Focus is on. Only data here.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FocusRule {
    /// macOS's mode id, for example "com.apple.sleep.sleep-mode".
    pub focus: String,
    /// "Sleep"
    pub name: String,
    pub picture: PictureID,
}
