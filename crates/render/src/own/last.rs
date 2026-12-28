//! A picture whose shape or effect isn't here shows how it looked when it was drawn last, like a photo of itself.

use freshcoat_kit::{Base, Layer, PhotoBase, PhotoBaseSource, Recipe, ShapeKind, Values};

use crate::easel::{Easel, Sitting};
use crate::gpu::{Movement, Parameters, Texture};
use crate::{PhotoSource, RenderError, WallpaperRenderer};

/// The last picture where a photo is asked for.
struct Last<'a>(&'a std::path::Path);

impl PhotoSource for Last<'_> {
    fn file(&self, _: &PhotoBaseSource) -> Option<std::path::PathBuf> {
        Some(self.0.to_owned())
    }
}

impl WallpaperRenderer {
    pub(crate) fn without_file(
        &self,
        sitting: &Sitting,
        easel: &mut impl Easel,
        recipe: &Recipe,
        layers: &[Layer],
        words: Vec<Texture>,
    ) -> Result<Texture, RenderError> {
        if let Some(file) = sitting.photos.last(recipe) {
            let photo = PhotoBase::file("last");
            let longest = if sitting.saves { 0 } else { sitting.width.max(sitting.height) };
            let picture = self.photo_texture(sitting.gpu, &photo, &Last(&file), longest)?;
            let mut p = Parameters { kind: 99, size: [sitting.width as f32, sitting.height as f32], ..Default::default() };
            p.pal.iter_mut().zip(freshcoat_kit::Inks::new(recipe).linear).for_each(|(slot, ink)| *slot = ink);
            let crop = photo.crop(picture.width() as f32 / picture.height() as f32, sitting.size.aspect() as f32);
            p.a = [1.0, crop.mid_x() as f32 - 0.5, crop.mid_y() as f32 - 0.5, 0.0];
            p.phase = if recipe.light.is_none() { 0.0 } else { 1.12 };
            let front = easel.canvas()?;
            easel.run(&sitting.gpu.shape(ShapeKind::Pour, Movement::Still)?, &[&front, &picture], p, 0.0)?;
            return Ok(front);
        }
        // Nobody has seen it here. Its colours on a shape that is there say more than nothing.
        let mut other = recipe.clone();
        if recipe.shape().and_then(ShapeKind::own).is_some_and(|own| !own.is_here()) {
            other.base = Base::Shape(ShapeKind::Pour, Values::new());
        }
        let is_here = |layer: &&Layer| !layer.is_on || layer.kind.own().is_none_or(|own| own.is_here());
        let layers: Vec<Layer> = layers.iter().filter(is_here).cloned().collect();
        other.layers.clone_from(&layers);
        self.layered(sitting, easel, &other, &layers, words)
    }
}
