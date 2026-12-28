//! Draws the picture behind the installer's window: the blue paint of the app's icon behind reeded glass, more of it than the window
//! shows. `scripts/dmg/window.swift` takes the part where one stroke runs from the app to the Applications folder.
//!
//!     installer <picture.heic>

use std::{env, path::PathBuf};

use freshcoat_kit::{EffectKind, Layer, PhotoBaseSource, PixelSize, RGB, Recipe, ShapeKind};
use freshcoat_render::{Cancel, PhotoSource, Quality, WallpaperRenderer};

struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
        None
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = env::args().nth(1).ok_or("installer <picture.heic>")?;
    let colors = [0x060A1E, 0x1B2FA8, 0x2F5BFF, 0x7FA2FF, 0xEAF0FF].map(RGB::code);
    let glass = Layer::with(EffectKind::Reeded, [("count", 40.0), ("amount", 0.7), ("angle", 0.0)]);
    let recipe = Recipe::shaped(ShapeKind::Pour, [("scale", 1.2)], colors).with_seed(46.68).with_grain(0.12).with_layers([glass]);
    let picture = WallpaperRenderer::shared().image(&recipe, PixelSize::new(4686, 2300), Quality::Full, &NoPhotos, &Cancel::new())?;
    picture.write(&PathBuf::from(file), 1.0)?;
    Ok(())
}
