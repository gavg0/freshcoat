use crate::{geometry::Rect, json::bits};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser::SerializeMap};
use std::hash::{Hash, Hasher};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PhotoBaseSource {
    /// `DefaultWallpaper.id`, for example "Big Sur".
    Mac(String),
    /// File name in the library's photos folder: `<sha256>.<extension>`.
    File(String),
}

/// A photo under the layers: one of macOS's own wallpapers or a file dropped into the library.
#[derive(Clone, Debug, PartialEq)]
pub struct PhotoBase {
    pub source: PhotoBaseSource,
    /// The image inside a dynamic wallpaper.
    pub frame: i64,
    /// What stays in view on every display: 0…1 from the left and the top.
    pub focus_x: f32,
    pub focus_y: f32,
    /// 1 fills the display, 3 is three times closer.
    pub zoom: f32,
}

impl Eq for PhotoBase {}

impl Hash for PhotoBase {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (&self.source, self.frame, [self.focus_x, self.focus_y, self.zoom].map(bits)).hash(state);
    }
}

impl PhotoBase {
    pub fn new(source: PhotoBaseSource) -> Self {
        Self { source, frame: 0, focus_x: 0.5, focus_y: 0.5, zoom: 1.0 }
    }

    pub fn mac(id: impl Into<String>) -> Self {
        Self::new(PhotoBaseSource::Mac(id.into()))
    }

    pub fn file(name: impl Into<String>) -> Self {
        Self::new(PhotoBaseSource::File(name.into()))
    }

    /// The part of the photo a display shows, in shares of the photo, y down.
    pub fn crop(&self, photo_aspect: f32, display_aspect: f32) -> Rect {
        let zoom = self.zoom.max(1.0);
        let width = (display_aspect / photo_aspect).min(1.0) / zoom;
        let height = (photo_aspect / display_aspect).min(1.0) / zoom;
        let x = self.focus_x.max(width / 2.0).min(1.0 - width / 2.0);
        let y = self.focus_y.max(height / 2.0).min(1.0 - height / 2.0);
        Rect::new((x - width / 2.0).into(), (y - height / 2.0).into(), width.into(), height.into())
    }
}

impl Serialize for PhotoBase {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        match &self.source {
            PhotoBaseSource::Mac(id) => map.serialize_entry("mac", id)?,
            PhotoBaseSource::File(name) => map.serialize_entry("file", name)?,
        }
        if self.frame != 0 {
            map.serialize_entry("frame", &self.frame)?;
        }
        map.serialize_entry("focusX", &self.focus_x)?;
        map.serialize_entry("focusY", &self.focus_y)?;
        map.serialize_entry("zoom", &self.zoom)?;
        map.end()
    }
}

impl<'de> Deserialize<'de> for PhotoBase {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            mac: Option<String>,
            file: Option<String>,
            frame: Option<f64>,
            focus_x: Option<f32>,
            focus_y: Option<f32>,
            zoom: Option<f32>,
        }
        let raw = Raw::deserialize(deserializer)?;
        let source = match (raw.mac, raw.file) {
            (Some(id), _) => PhotoBaseSource::Mac(id),
            (None, Some(name)) => PhotoBaseSource::File(name),
            (None, None) => return Err(de::Error::missing_field("file")),
        };
        Ok(Self {
            source,
            frame: raw.frame.unwrap_or(0.0) as i64,
            focus_x: raw.focus_x.unwrap_or(0.5),
            focus_y: raw.focus_y.unwrap_or(0.5),
            zoom: raw.zoom.unwrap_or(1.0),
        })
    }
}
