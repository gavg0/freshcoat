//! The row under the strips: what is in the library already, to make more like it.

use std::{collections::HashSet, sync::Arc};

use freshcoat_kit::{Picture, PictureID, Recipe, Showing, Style, WallpaperCollection};
use freshcoat_model::{Like, WallpaperModel};
use freshcoat_wall::{Words, is_own};
use gpui::SharedString;

#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub like: Like,
    pub name: SharedString,
    pub line: SharedString,
    /// The first ones of it that have a look.
    pub faces: Vec<Recipe>,
    pub is_on: bool,
}

/// So many stand in the row, and so many of them are collections.
const MOST: usize = 5;
const COLLECTIONS: usize = 3;
const FACES: usize = 4;

fn has_look(recipe: &Recipe) -> bool {
    recipe.shape().is_some() && recipe.missing().is_none()
}

fn looks<'a>(own: &'a WallpaperCollection, model: &'a WallpaperModel) -> impl Iterator<Item = &'a Recipe> {
    own.pictures.iter().filter_map(|id| Some(&model.picture(id)?.recipe)).filter(|recipe| has_look(recipe))
}

impl Own {
    /// What is on, their own from the newest on, single ones that are in none of these, and what Freshcoat brought while there
    /// is room.
    pub fn all(model: &WallpaperModel) -> Vec<Self> {
        let is_theirs = |own: &&WallpaperCollection| is_own(&own.id) || model.is_showing(&Showing::Collection(own.id.clone()));
        let (theirs, brought): (Vec<_>, Vec<_>) = model.collections_in_order().into_iter().partition(is_theirs);
        let theirs: Vec<_> = theirs.into_iter().filter(|own| looks(own, model).next().is_some()).take(COLLECTIONS).collect();
        let shown: HashSet<&PictureID> = theirs.iter().flat_map(|own| &own.pictures).collect();
        let is_on = |picture: &Picture| model.is_showing(&Showing::Picture(picture.id.clone()));
        let mut single: Vec<&Picture> = model
            .pictures()
            .values()
            .filter(|picture| is_own(&picture.id) && has_look(&picture.recipe) && !shown.contains(&picture.id))
            .collect();
        single.sort_by_key(|picture| (!is_on(picture), std::cmp::Reverse(picture.created_at), picture.id.clone()));
        let mut all: Vec<Self> = theirs.into_iter().filter_map(|own| Self::collection(own, model)).collect();
        let room = MOST - all.len();
        all.extend(single.into_iter().take(room).map(|picture| Self::picture(picture, model)));
        let room = MOST - all.len();
        all.extend(brought.into_iter().filter_map(|own| Self::collection(own, model)).take(room));
        all
    }

    pub fn of(like: &Like, model: &WallpaperModel) -> Option<Self> {
        match like {
            Like::Nothing => None,
            Like::Collection(id) => Self::collection(model.collection(id)?, model),
            Like::Picture(id) => model.picture(id).filter(|picture| has_look(&picture.recipe)).map(|picture| Self::picture(picture, model)),
        }
    }

    fn collection(own: &WallpaperCollection, model: &WallpaperModel) -> Option<Self> {
        let faces: Vec<Recipe> = looks(own, model).take(FACES).cloned().collect();
        (!faces.is_empty()).then(|| Self {
            like: Like::Collection(own.id.clone()),
            name: own.name.clone().into(),
            line: Words::facts(own).into(),
            faces,
            is_on: model.is_showing(&Showing::Collection(own.id.clone())),
        })
    }

    fn picture(picture: &Picture, model: &WallpaperModel) -> Self {
        Self {
            like: Like::Picture(picture.id.clone()),
            name: picture.name.clone().into(),
            line: "One picture".into(),
            faces: vec![picture.recipe.clone()],
            is_on: model.is_showing(&Showing::Picture(picture.id.clone())),
        }
    }

    /// What its strip is called by.
    pub fn id(&self) -> String {
        match &self.like {
            Like::Nothing => String::new(),
            Like::Collection(id) => format!("collection/{id}"),
            Like::Picture(id) => format!("picture/{id}"),
        }
    }

    pub fn is_theirs(&self) -> bool {
        matches!(&self.like, Like::Collection(id) | Like::Picture(id) if is_own(id))
    }

    pub fn is_one(&self) -> bool {
        matches!(self.like, Like::Picture(_))
    }

    pub fn style(&self, model: &WallpaperModel) -> Option<Arc<Style>> {
        let recipes: Vec<Recipe> = match &self.like {
            Like::Collection(id) => looks(model.collection(id)?, model).cloned().collect(),
            _ => self.faces.clone(),
        };
        Style::like(self.id(), &self.name, &recipes).map(Arc::new)
    }
}
