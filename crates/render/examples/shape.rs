//! Tries a shape file and draws it with three palettes: `cargo run -p freshcoat-render --example shape -- rain.metal target/rain.jpg`

use freshcoat_kit::{Base, EffectKind, Layer, Own, OwnFile, Palette, PhotoBaseSource, PixelSize, Recipe, ShapeKind, Values};
use freshcoat_render::{Cancel, ImageFormat, PhotoSource, Quality, WallpaperRenderer, tried};

struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<std::path::PathBuf> {
        None
    }
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (file, out) = (arguments.next().expect("a shape file"), arguments.next().expect("where the picture goes"));
    let text = std::fs::read_to_string(&file).expect("a text");
    let renderer = WallpaperRenderer::shared();
    let tried = tried(&renderer, "tried", &text);
    tried.mistakes.iter().chain(&tried.hints).for_each(|say| println!("{say}"));
    println!("costs {} of {}", tried.most, tried.limit());
    if !tried.works() {
        std::process::exit(1);
    }
    let own = tried.allow(OwnFile::read("tried", &text).expect("it works"));
    let is_effect = own.is_effect;
    let own: Own = Own::put(own);
    for (index, palette) in [Palette::PLUM, Palette::EMBER, Palette::BONE].iter().enumerate() {
        let shape = if is_effect { ShapeKind::Sheets } else { ShapeKind::Own(own) };
        let recipe = Recipe::new(Base::Shape(shape, Values::new()), palette.colors).with_seed(3.0 + index as f32 * 5.0);
        let recipe = if is_effect { recipe.with_layers([Layer::new(EffectKind::Own(own))]) } else { recipe };
        let picture = renderer.image(&recipe, PixelSize::new(1440, 900), Quality::Full, &NoPhotos, &Cancel::new());
        let place = std::path::Path::new(&out).with_extension(format!("{}.jpg", index + 1));
        picture.expect("a picture").write_as(ImageFormat::Jpeg, &place, 0.9).expect("room for it");
        println!("{}", place.display());
    }
}
