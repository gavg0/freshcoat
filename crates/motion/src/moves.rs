use freshcoat_kit::{PixelSize, Recipe};
pub use freshcoat_render::moves;
use freshcoat_render::{Bitmap, Cancel, PhotoSource, Quality, RenderError, WallpaperRenderer};

/// The picture at a share of the loop, 0..1. At 0 it is exactly the still, and 1 would be 0 again.
pub fn frame(
    renderer: &WallpaperRenderer,
    recipe: &Recipe,
    at: f32,
    size: PixelSize,
    quality: Quality,
    photos: &dyn PhotoSource,
    cancel: &Cancel,
) -> Result<Bitmap, RenderError> {
    let share = if moves(recipe) { at.rem_euclid(1.0) } else { 0.0 };
    renderer.image_at(share, recipe, size, quality, photos, cancel)
}
