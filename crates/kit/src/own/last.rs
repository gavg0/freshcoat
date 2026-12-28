//! A picture whose shape or effect isn't here shows how it looked when it was drawn last. These say under which name that is kept.

use sha2::{Digest, Sha256};

use crate::{Layer, Recipe, json};

/// The picture as it is kept: the light of the day, grain and dark corners come when it is shown.
pub fn unfinished(recipe: &Recipe) -> Recipe {
    recipe.lit(None).with_grain(0.0).with_vignette(0.0)
}

/// The same for every recipe that is `unfinished` the same, whatever its shape is called right now.
pub fn last_name(recipe: &Recipe) -> String {
    let mut plain = unfinished(recipe);
    let shown = std::mem::take(&mut plain.layers).into_iter().filter(|layer| layer.is_on);
    plain.layers = shown.map(|layer| Layer { id: Default::default(), ..layer }).collect();
    let mut value = json::to_vec(&plain).ok().and_then(|text| serde_json::from_slice::<serde_json::Value>(&text).ok()).unwrap_or_default();
    for layer in value.get_mut("layers").and_then(|layers| layers.as_array_mut()).into_iter().flatten() {
        layer.as_object_mut().map(|layer| layer.remove("title"));
    }
    Sha256::digest(value.to_string()).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}
