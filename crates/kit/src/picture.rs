use crate::{Date, PictureID, collection::SunLight, json, new_id, photo_base::PhotoBaseSource, recipe::Recipe};
use serde::{Deserialize, Serialize};

/// One picture in the library.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Picture {
    pub id: PictureID,
    pub name: String,
    pub recipe: Recipe,
    /// Your word on whether it is a dark picture. `None`: it is measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts_as_dark: Option<bool>,
    #[serde(with = "json::date")]
    pub created_at: Date,
    #[serde(with = "json::date")]
    pub updated_at: Date,
    /// Set when deleted. The document stays, so a starter doesn't come back.
    #[serde(default, with = "json::date_option", skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<Date>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PictureKind {
    /// Drawn from a shape.
    Drawn,
    Mac,
    Photo,
}

impl PictureKind {
    pub const ALL: [Self; 3] = [Self::Drawn, Self::Mac, Self::Photo];

    pub fn title(self) -> &'static str {
        match self {
            Self::Drawn => "Made by Freshcoat",
            Self::Mac => "macOS",
            Self::Photo => "My photos",
        }
    }
}

impl Picture {
    /// A new one, made now.
    pub fn new(name: impl Into<String>, recipe: Recipe) -> Self {
        let now = crate::now();
        Self { id: new_id(), name: name.into(), recipe, counts_as_dark: None, created_at: now, updated_at: now, deleted_at: None }
    }

    /// `counts_as_dark` where it applies: a light changes how dark the picture is, so there it is always measured.
    pub fn counts_as_dark_in(&self, light: Option<SunLight>) -> Option<bool> {
        if light.is_none() { self.counts_as_dark } else { None }
    }

    pub fn kind(&self) -> PictureKind {
        match self.recipe.photo().map(|photo| &photo.source) {
            None => PictureKind::Drawn,
            Some(PhotoBaseSource::Mac(_)) => PictureKind::Mac,
            Some(PhotoBaseSource::File(_)) => PictureKind::Photo,
        }
    }
}
