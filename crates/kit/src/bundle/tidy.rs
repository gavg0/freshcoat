//! Settings from a file someone else made, brought back into what this version draws and shows.

use super::{MAX_DOCUMENTS, MAX_LAYERS, MAX_NAME, MAX_TEXT};
use crate::{
    PictureID,
    collection::WallpaperCollection,
    picture::Picture,
    plain::straight,
    recipe::{Base, Recipe, Values},
};

/// The collection with its pictures under other ids. The ones without an id are taken out.
pub(super) fn with_pictures(collection: &WallpaperCollection, id: impl Fn(&str) -> Option<PictureID>) -> WallpaperCollection {
    let mut copy = collection.clone();
    copy.pictures = collection.pictures.iter().filter_map(|old| id(old)).collect();
    copy.single = collection.single.as_deref().and_then(&id);
    copy.sun.picture = collection.sun.picture.as_deref().and_then(&id);
    copy.sun.swaps = collection.sun.swaps.iter().filter_map(|(light, old)| Some((*light, id(old)?))).collect();
    copy.focus.retain_mut(|rule| id(&rule.picture).map(|new| rule.picture = new).is_some());
    copy
}

fn short(text: &str, longest: usize) -> String {
    text.chars().take(longest).collect()
}

pub(super) fn tidy_collection(mut collection: WallpaperCollection) -> WallpaperCollection {
    collection.name = short(&straight(&collection.name), MAX_NAME);
    collection.pictures.truncate(MAX_DOCUMENTS);
    collection.interval = collection.interval.in_range();
    collection.sun.starts.values_mut().for_each(|start| *start = start.in_range());
    collection
}

/// Settings outside their range could keep the graphics chip busy for minutes.
pub(super) fn tidy(picture: &Picture) -> Picture {
    fn values(values: &mut Values, params: &[crate::Param]) {
        // One of a newer version stays, unless it is too large for a number: written as null, nobody could read it again.
        values.retain(|id, value| value.is_finite() || params.iter().any(|param| param.id == id));
        for (id, value) in values.iter_mut() {
            if let Some(param) = params.iter().find(|param| param.id == id) {
                *value = value.max(*param.range.start()).min(*param.range.end());
            }
        }
    }
    let within = |value: &mut f32, low: f32, high: f32| *value = value.max(low).min(high);
    let mut copy = picture.clone();
    copy.name = short(&straight(&copy.name), MAX_NAME);
    let recipe: &mut Recipe = &mut copy.recipe;
    match &mut recipe.base {
        // What the sliders of one from a file are can change any time, and it has a limit of its own for how much it does.
        Base::Shape(shape, settings) => values(settings, if shape.own().is_some() { &[] } else { shape.params() }),
        Base::Photo(photo) => {
            within(&mut photo.focus_x, 0.0, 1.0);
            within(&mut photo.focus_y, 0.0, 1.0);
            within(&mut photo.zoom, 0.1, 100.0);
        }
    }
    within(&mut recipe.seed, -1e6, 1e6);
    within(&mut recipe.grain, 0.0, 4.0);
    within(&mut recipe.vignette, 0.0, 4.0);
    recipe.layers.truncate(MAX_LAYERS);
    for layer in &mut recipe.layers {
        values(&mut layer.values, if layer.kind.own().is_some() { &[] } else { layer.kind.params() });
        layer.characters = layer.characters.as_deref().map(|characters| short(characters, MAX_TEXT));
        if let Some(text) = &mut layer.text {
            text.words = short(&text.words, MAX_TEXT);
            text.caption = short(&text.caption, MAX_TEXT);
            within(&mut text.x, -4.0, 4.0);
            within(&mut text.y, -4.0, 4.0);
            within(&mut text.size, 0.0, 4.0);
            within(&mut text.width, 50.0, 150.0);
            within(&mut text.spacing, -2.0, 4.0);
        }
    }
    copy
}
