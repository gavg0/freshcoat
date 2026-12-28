use crate::{
    CollectionID, Date, PictureID,
    collection::{PictureSlot, SunLight},
    geometry::PixelSize,
    json,
    recipe::Recipe,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser::SerializeMap};
use serde_json::Value;
use std::collections::BTreeMap;

/// What a display shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Showing {
    Picture(PictureID),
    Collection(CollectionID),
}

impl Serialize for Showing {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(1))?;
        match self {
            Self::Picture(id) => map.serialize_entry("picture", id)?,
            Self::Collection(id) => map.serialize_entry("collection", id)?,
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Showing {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            picture: Option<PictureID>,
            collection: Option<CollectionID>,
        }
        let raw = Raw::deserialize(deserializer)?;
        raw.collection.map(Self::Collection).or(raw.picture.map(Self::Picture)).ok_or_else(|| de::Error::missing_field("picture"))
    }
}

/// Reads a field that may be of another shape in another version: then it counts as missing.
fn lenient<'de, D: Deserializer<'de>, T: for<'a> Deserialize<'a>>(deserializer: D) -> Result<Option<T>, D::Error> {
    Ok(Option::<Value>::deserialize(deserializer)?.and_then(|value| T::deserialize(value).ok()))
}

/// A `Showing` with its rhythm: when it was set and how far it was skipped.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub showing: Showing,
    /// Intervals count from here.
    #[serde(default = "crate::now", serialize_with = "json::date::serialize", deserialize_with = "since")]
    pub since: Date,
    /// Which position of the order `since` stands for.
    #[serde(default, deserialize_with = "offset")]
    pub offset: i64,
    /// Sun: a light picked with Skip, kept until the day reaches it by itself.
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub held_light: Option<SunLight>,
    /// This one of the collection stays up, and its rhythm waits until somebody goes on.
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub stays: Option<PictureSlot>,
}

fn since<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Date, D::Error> {
    json::date_option::deserialize(deserializer).map(|date| date.unwrap_or_else(crate::now))
}

fn offset<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    #[derive(Deserialize)]
    struct Whole(#[serde(deserialize_with = "json::whole")] i64);
    Option::<Whole>::deserialize(deserializer).map(|value| value.map_or(0, |whole| whole.0))
}

impl Running {
    pub fn new(showing: Showing, since: Date) -> Self {
        Self { showing, since, offset: 0, held_light: None, stays: None }
    }

    /// From now on.
    pub fn start(showing: Showing) -> Self {
        Self::new(showing, crate::now())
    }
}

/// What this Mac shows. `None` where nothing was set.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopState {
    /// `None` until you set something: Freshcoat doesn't touch the desktop before that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared: Option<Running>,
    /// One for each display instead of the same everywhere.
    #[serde(default, deserialize_with = "or_default")]
    pub separate: bool,
    /// By display UUID, kept when a display is unplugged.
    #[serde(default, deserialize_with = "or_default")]
    pub displays: BTreeMap<String, DisplayMemory>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub try_on: Option<TryOn>,
    /// Where the sun times are for. `None` uses the time zone's city. Stays on this Mac.
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// What was on when Freshcoat was told to leave the desktop alone. Gone once something is set.
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub left: Option<Left>,
}

/// To go on with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Left {
    #[serde(with = "json::date")]
    pub at: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared: Option<Running>,
    #[serde(default, deserialize_with = "or_default")]
    pub separate: bool,
    /// By display UUID.
    #[serde(default, deserialize_with = "or_default")]
    pub displays: BTreeMap<String, Running>,
    /// Your own wallpaper from before is up again, not the last picture.
    #[serde(default, deserialize_with = "or_default")]
    pub is_own_back: bool,
}

impl Left {
    /// What one display ran, as in `DesktopState::running`.
    pub fn running(&self, display: &str) -> Option<&Running> {
        self.displays.get(display).filter(|_| self.separate).or(self.shared.as_ref())
    }
}

fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(deserializer: D) -> Result<T, D::Error> {
    Option::<T>::deserialize(deserializer).map(Option::unwrap_or_default)
}

impl DesktopState {
    /// What one display should run: its own when separate, otherwise the shared one.
    pub fn running(&self, display: &str) -> Option<&Running> {
        let own = self.displays.get(display).filter(|_| self.separate).and_then(|memory| memory.running.as_ref());
        own.or(self.shared.as_ref())
    }

    /// Whether any display, connected or not, has something of ours.
    pub fn has_something_set(&self) -> bool {
        self.shared.is_some() || (self.separate && self.displays.values().any(|memory| memory.running.is_some()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayMemory {
    pub name: String,
    pub size: PixelSize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<Running>,
}

/// A picture that is only being looked at on the real desktop.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TryOn {
    pub recipe: Recipe,
    /// `None` is every display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// The engine puts the old one back after this, unless the window renews it. When Freshcoat dies meanwhile, that happens
    /// as soon as it starts again.
    #[serde(with = "json::date")]
    pub until: Date,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl Eq for Place {}

impl Place {
    pub fn new(name: impl Into<String>, latitude: f64, longitude: f64) -> Self {
        Self { name: name.into(), latitude, longitude }
    }
}

/// What the wallpaper engine did last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopStatus {
    pub displays: BTreeMap<String, DesktopStatusDisplay>,
    /// The Focus that is on. Always `None`: Freshcoat doesn't read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    pub focus_modes: Vec<FocusMode>,
    pub can_read_focus: bool,
    #[serde(with = "json::date")]
    pub at: Date,
}

impl DesktopStatus {
    pub fn new(displays: BTreeMap<String, DesktopStatusDisplay>, at: Date) -> Self {
        Self { displays, focus: None, focus_modes: Vec::new(), can_read_focus: false, at }
    }
}

/// What one display was given, and when that changes next.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopStatusDisplay {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<PictureSlot>,
    /// The image macOS was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, with = "json::date_option", skip_serializing_if = "Option::is_none")]
    pub next: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FocusMode {
    /// macOS's mode id, for example "com.apple.sleep.sleep-mode".
    pub id: String,
    /// "Sleep"
    pub name: String,
    /// SF Symbol
    pub symbol: String,
}
