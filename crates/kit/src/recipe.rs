use crate::{
    collection::SunLight,
    effects::EffectKind,
    json::{bits, doubles},
    own::Own,
    palette::{Palette, RGB},
    photo_base::PhotoBase,
    shapes::ShapeKind,
    text_block::TextBlock,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser::SerializeMap};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    hash::{Hash, Hasher},
};
use uuid::Uuid;

/// Settings of a shape or an effect by `Param::id`. A missing one uses the param's standard.
pub type Values = BTreeMap<String, f32>;

/// `values([("count", 8.0)])`
pub fn values<const N: usize>(pairs: [(&str, f32); N]) -> Values {
    pairs.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()
}

fn value_bits(values: &Values) -> Vec<(&String, u32)> {
    values.iter().map(|(key, value)| (key, bits(*value))).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Base {
    Shape(ShapeKind, Values),
    Photo(PhotoBase),
}

impl Eq for Base {}

impl Hash for Base {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Shape(kind, values) => (0, kind, value_bits(values)).hash(state),
            Self::Photo(photo) => (1, photo).hash(state),
        }
    }
}

/// One step on top of the base.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(from = "LayerFile")]
pub struct Layer {
    pub id: Uuid,
    pub is_on: bool,
    pub kind: EffectKind,
    pub values: Values,
    /// ASCII only: the characters from dark to light. `None` uses `CharacterRamp::PLAIN`.
    pub characters: Option<String>,
    /// Text only.
    pub text: Option<TextBlock>,
}

/// `Layer` in a document.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LayerFile {
    #[serde(deserialize_with = "layer_id::deserialize")]
    id: Uuid,
    is_on: bool,
    kind: EffectKind,
    /// What an effect from a file is called.
    title: Option<String>,
    values: Values,
    characters: Option<String>,
    text: Option<TextBlock>,
}

impl From<LayerFile> for Layer {
    fn from(LayerFile { id, is_on, kind, title, values, characters, text }: LayerFile) -> Self {
        if let (Some(own), Some(title)) = (kind.own(), title) {
            own.remember_title(&title);
        }
        Self { id, is_on, kind, values, characters, text }
    }
}

impl Serialize for Layer {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct File<'a> {
            #[serde(serialize_with = "layer_id::serialize")]
            id: &'a Uuid,
            is_on: bool,
            kind: EffectKind,
            #[serde(skip_serializing_if = "Option::is_none")]
            title: Option<&'static str>,
            values: &'a Values,
            #[serde(skip_serializing_if = "Option::is_none")]
            characters: &'a Option<String>,
            #[serde(skip_serializing_if = "Option::is_none")]
            text: &'a Option<TextBlock>,
        }
        let Self { id, is_on, kind, values, characters, text } = self;
        File { id, is_on: *is_on, kind: *kind, title: kind.own().map(Own::title), values, characters, text }.serialize(serializer)
    }
}

/// A shape from a file, as the first entry in a picture's `layers`. A version that doesn't know them keeps a layer it can't
/// read just as it is, and shows the shape in `over` until this one is back.
#[derive(Serialize, Deserialize)]
struct OwnShape {
    kind: OwnShapeKind,
    shape: String,
    #[serde(default)]
    title: String,
    /// What stands in `shape` for it. Something else there means that somebody chose another shape since.
    over: ShapeKind,
    #[serde(default)]
    values: Values,
}

#[derive(Serialize, Deserialize)]
enum OwnShapeKind {
    #[serde(rename = "ownShape")]
    OwnShape,
}

const STAND_IN: ShapeKind = ShapeKind::Pour;

impl Eq for Layer {}

impl Hash for Layer {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.id, self.is_on, self.kind, value_bits(&self.values), &self.characters, &self.text).hash(state);
    }
}

impl Layer {
    /// Draws with the recipe's five colours, not only with what is under it.
    pub fn uses_colors(&self) -> bool {
        match self.kind {
            EffectKind::Dither | EffectKind::Engraving | EffectKind::Stipple | EffectKind::Riso | EffectKind::Recolour => true,
            EffectKind::Ascii => self.values.get("ink").is_some_and(|ink| *ink > 0.0),
            _ => false,
        }
    }

    pub fn new(kind: EffectKind) -> Self {
        Self { id: Uuid::new_v4(), is_on: true, kind, values: Values::new(), characters: None, text: None }
    }

    /// `Layer::with(EffectKind::Reeded, [("count", 9.0)])`
    pub fn with<const N: usize>(kind: EffectKind, pairs: [(&str, f32); N]) -> Self {
        Self { values: values(pairs), ..Self::new(kind) }
    }

    pub fn text(block: TextBlock) -> Self {
        Self { text: Some(block), ..Self::new(EffectKind::Text) }
    }

    pub fn value(&self, param: &crate::Param) -> f32 {
        self.values.get(param.id).copied().unwrap_or(param.standard)
    }
}

mod layer_id {
    use super::*;

    pub fn serialize<S: Serializer>(id: &Uuid, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(id.hyphenated().encode_upper(&mut Uuid::encode_buffer()))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Uuid, D::Error> {
        let text = String::deserialize(deserializer)?;
        let id = if text.len() == 36 { Uuid::try_parse(&text).ok() } else { None };
        id.ok_or_else(|| de::Error::custom(format!("Not a UUID: {text}")))
    }
}

/// A layer made on a newer version. It isn't drawn here, and it stays in the document at its place.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Unread {
    pub index: usize,
    pub layer: Value,
}

/// A picture as the library keeps it: one shape or photo, layers on top, five colours and a seed.
/// It holds no pixels. The renderer draws it at the exact size of each display.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub base: Base,
    /// Moves the noise: the same recipe with another seed is a sibling.
    pub seed: f32,
    pub colors: [RGB; 5],
    /// Bottom to top. Text below glass bends with it, text above stays clean.
    pub layers: Vec<Layer>,
    pub grain: f32,
    pub vignette: f32,
    /// Pulls the colours towards one time of day and leaves the shape alone.
    pub light: Option<SunLight>,
    /// Public only so `..recipe` works elsewhere.
    #[doc(hidden)]
    pub unread: Vec<Unread>,
}

impl Eq for Recipe {}

impl Hash for Recipe {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let numbers = [self.seed, self.grain, self.vignette].map(bits);
        (&self.base, numbers, &self.colors, &self.layers, self.light, &self.unread).hash(state);
    }
}

impl Recipe {
    pub fn new(base: Base, colors: impl AsRef<[RGB]>) -> Self {
        Self {
            base,
            seed: 1.0,
            colors: five(colors.as_ref()),
            layers: Vec::new(),
            grain: 0.1,
            vignette: 0.25,
            light: None,
            unread: Vec::new(),
        }
    }

    /// A shape with its settings, everything else as standard.
    pub fn shaped<const N: usize>(kind: ShapeKind, pairs: [(&str, f32); N], colors: impl AsRef<[RGB]>) -> Self {
        Self::new(Base::Shape(kind, values(pairs)), colors)
    }

    pub fn with_seed(self, seed: f32) -> Self {
        Self { seed, ..self }
    }

    /// The seed as a number to read and to type: 18.15 is 1815. One with more decimals only shows the nearest.
    pub fn pattern(&self) -> u32 {
        (self.seed * 100.0).round() as u32
    }

    /// From 100 to 6000.
    pub fn with_pattern(self, pattern: u32) -> Self {
        self.with_seed(pattern.clamp(100, 6000) as f32 / 100.0)
    }

    pub fn with_layers(self, layers: impl Into<Vec<Layer>>) -> Self {
        Self { layers: layers.into(), ..self }
    }

    pub fn with_grain(self, grain: f32) -> Self {
        Self { grain, ..self }
    }

    pub fn with_vignette(self, vignette: f32) -> Self {
        Self { vignette, ..self }
    }

    /// The picture in another light.
    pub fn lit(&self, light: Option<SunLight>) -> Self {
        Self { light, ..self.clone() }
    }

    /// For a place where a name stands on it.
    pub fn without_words(mut self) -> Self {
        self.layers.retain(|layer| layer.kind != EffectKind::Text);
        self
    }

    pub fn photo(&self) -> Option<&PhotoBase> {
        match &self.base {
            Base::Photo(photo) => Some(photo),
            Base::Shape(..) => None,
        }
    }

    pub fn photo_mut(&mut self) -> Option<&mut PhotoBase> {
        match &mut self.base {
            Base::Photo(photo) => Some(photo),
            Base::Shape(..) => None,
        }
    }

    pub fn shape(&self) -> Option<ShapeKind> {
        match &self.base {
            Base::Shape(kind, _) => Some(*kind),
            Base::Photo(_) => None,
        }
    }

    /// The shapes and effects from files that it is drawn with.
    pub fn own(&self) -> impl Iterator<Item = Own> + '_ {
        let layers = self.layers.iter().filter(|layer| layer.is_on).filter_map(|layer| layer.kind.own());
        self.shape().and_then(ShapeKind::own).into_iter().chain(layers)
    }

    /// Those of layers that are off as well.
    pub fn every_own(&self) -> impl Iterator<Item = Own> + '_ {
        self.shape().and_then(ShapeKind::own).into_iter().chain(self.layers.iter().filter_map(|layer| layer.kind.own()))
    }

    /// The same picture with other names for its shapes and effects from files.
    pub fn rename_own(&mut self, name: impl Fn(Own) -> Own) {
        if let Base::Shape(ShapeKind::Own(own), _) = &mut self.base {
            *own = name(*own);
        }
        for layer in &mut self.layers {
            if let EffectKind::Own(own) = &mut layer.kind {
                *own = name(*own);
            }
        }
    }

    /// Its shape is the included one that was made from the file.
    pub(crate) fn take_included(&mut self, own: Own, included: ShapeKind) {
        if let Base::Shape(shape, _) = &mut self.base
            && *shape == ShapeKind::Own(own)
        {
            *shape = included;
        }
    }

    /// The first of them that isn't here. Then the picture can't be drawn.
    pub fn missing(&self) -> Option<Own> {
        self.own().find(|own| !own.is_here())
    }

    /// Another one whenever the picture is drawn differently although nothing in the recipe changed: a file did. 0 without one.
    pub fn stamp(&self) -> u64 {
        self.own().fold(0, |sum: u64, own| sum.rotate_left(7) ^ own.stamp())
    }

    /// A photo exactly as it is: nothing on top, no grain.
    pub fn plain(photo: PhotoBase) -> Self {
        Self::new(Base::Photo(photo), Palette::BONE.colors).with_grain(0.0).with_vignette(0.0)
    }

    /// Shown straight from the file, in its own colours.
    pub fn is_plain_photo(&self) -> bool {
        self.photo().is_some() && self.light.is_none() && self.grain == 0.0 && self.vignette == 0.0 && !self.layers.iter().any(|l| l.is_on)
    }
}

/// Always five: missing ones repeat the last.
pub(crate) fn five(colors: &[RGB]) -> [RGB; 5] {
    let filled = if colors.is_empty() { &Palette::BONE.colors[..] } else { colors };
    std::array::from_fn(|index| filled[index.min(filled.len() - 1)])
}

impl Serialize for Recipe {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(untagged)]
        enum Entry<'a> {
            Own(OwnShape),
            Known(&'a Layer),
            Unread(&'a Value),
        }
        let mut stack = Vec::with_capacity(self.layers.len() + self.unread.len());
        let (mut known, mut left) = (self.layers.iter().peekable(), self.unread.iter().peekable());
        loop {
            if let Some(next) = left.next_if(|next| next.index <= stack.len() || known.peek().is_none()) {
                stack.push(Entry::Unread(&next.layer));
            } else if let Some(layer) = known.next() {
                stack.push(Entry::Known(layer));
            } else {
                break;
            }
        }
        let mut map = serializer.serialize_map(None)?;
        match &self.base {
            Base::Shape(ShapeKind::Own(own), values) => {
                map.serialize_entry("shape", &STAND_IN)?;
                let (shape, title, values) = (own.id().to_owned(), own.title().to_owned(), values.clone());
                stack.insert(0, Entry::Own(OwnShape { kind: OwnShapeKind::OwnShape, shape, title, over: STAND_IN, values }));
            }
            Base::Shape(kind, values) => {
                map.serialize_entry("shape", kind)?;
                if !values.is_empty() {
                    map.serialize_entry("values", values)?;
                }
            }
            Base::Photo(photo) => map.serialize_entry("photo", photo)?,
        }
        map.serialize_entry("seed", &self.seed)?;
        map.serialize_entry("colors", &self.colors)?;
        map.serialize_entry("layers", &stack)?;
        map.serialize_entry("grain", &self.grain)?;
        map.serialize_entry("vignette", &self.vignette)?;
        if let Some(light) = self.light {
            map.serialize_entry("light", &light)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Recipe {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            shape: Option<Value>,
            values: Option<Value>,
            photo: Option<PhotoBase>,
            seed: Option<f32>,
            colors: Option<Vec<RGB>>,
            layers: Option<Vec<Value>>,
            grain: Option<f32>,
            vignette: Option<f32>,
            light: Option<SunLight>,
        }
        let raw = Raw::deserialize(deserializer)?;
        let mut layers = raw.layers.unwrap_or_default();
        let own = layers.iter().enumerate().find_map(|(at, layer)| {
            let own = OwnShape::deserialize(layer).ok()?;
            Some((at, Own::checked(&own.shape)?, own))
        });
        // It isn't one of the layers, whether it still counts or not.
        if let Some((at, ..)) = own {
            layers.remove(at);
        }
        let base = match (raw.photo, raw.shape) {
            (Some(photo), _) => Base::Photo(photo),
            (None, Some(shape)) => {
                let kind = serde_json::from_value(shape).map_err(de::Error::custom)?;
                let values = raw.values.map(serde_json::from_value::<Option<Values>>).transpose().map_err(de::Error::custom)?;
                match own {
                    Some((_, name, own)) if own.over == kind => {
                        name.remember_title(&own.title);
                        Base::Shape(ShapeKind::Own(name), own.values)
                    }
                    _ => Base::Shape(kind, values.flatten().unwrap_or_default()),
                }
            }
            (None, None) => return Err(de::Error::missing_field("shape")),
        };
        let mut recipe = Self::new(base, raw.colors.unwrap_or_default());
        for (index, layer) in layers.into_iter().enumerate() {
            match Layer::deserialize(&layer) {
                Ok(layer) => recipe.layers.push(layer),
                Err(_) => recipe.unread.push(Unread { index, layer: doubles(layer) }),
            }
        }
        recipe.seed = raw.seed.unwrap_or(1.0);
        recipe.grain = raw.grain.unwrap_or(0.1);
        recipe.vignette = raw.vignette.unwrap_or(0.25);
        recipe.light = raw.light;
        Ok(recipe)
    }
}
