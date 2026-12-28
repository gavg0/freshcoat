//! Draws sheets of styles, to look at one before it comes along: `cargo run --release -p freshcoat-render --example styles --
//! target/sheets rain`. More than one id draws every pair of them, `covers` the paint card, `all` each style by itself.
//! `wild=0.9`, `hue=blue`, `seed=3` and `count=12` say how.

use std::{path::Path, sync::Arc};

use freshcoat_kit::{
    Dice, Hue, PhotoBaseSource, PixelSize, Recipe, Style, Wish,
    styles::{deal, order},
};
use freshcoat_render::{Cancel, Cell, ImageFormat, PhotoSource, Quality, WallpaperRenderer, sheet};

struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<std::path::PathBuf> {
        None
    }
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let out = arguments.next().expect("a folder for the sheets");
    std::fs::create_dir_all(&out).expect("room for it");
    let (said, ids): (Vec<_>, Vec<_>) = arguments.partition(|text| text.contains('='));
    let of = |key: &str| said.iter().find_map(|text| text.strip_prefix(key)?.strip_prefix('='));
    let wish = Wish {
        hue: of("hue").map(|text| Hue::named(text).expect("a colour")),
        wild: of("wild").map_or(Wish::MIDDLE, |text| text.parse().expect("a number")),
    };
    let seed = of("seed").map_or(7, |text| text.parse().expect("a number"));
    let count = of("count").map_or(12, |text| text.parse().expect("a number"));
    let small = PixelSize::new(480, 300);
    let renderer = WallpaperRenderer::shared();
    let draw =
        |recipe: &Recipe, size: PixelSize| renderer.image(recipe, size, Quality::Full, &NoPhotos, &Cancel::new()).expect("a picture");
    let put = |name: &str, cells: Vec<Cell>, size| {
        let place = Path::new(&out).join(format!("{name}.jpg"));
        let whole = sheet(&cells, if cells.len() > 11 { 4 } else { cells.len() }, size).expect("a sheet");
        whole.write_as(ImageFormat::Jpeg, &place, 0.86).expect("room for it");
        println!("{}", place.display());
    };
    let wall = |style: &Arc<Style>| {
        let mut made: Vec<_> = deal(style, count, &mut Dice::new(seed)).iter().map(|card| card.make(&wish)).collect();
        made.sort_by(|a, b| order(&a.recipe, wish.hue).total_cmp(&order(&b.recipe, wish.hue)));
        let cells = made.iter().map(|made| Cell { picture: Some(draw(&made.recipe, small)), words: made.name(|_| false) }).collect();
        put(&style.id.replace('+', "-"), cells, small);
    };
    let named = |id: &String| Style::named(id).unwrap_or_else(|| panic!("there is no style {id}"));
    let styles: Vec<_> = match &ids[..] {
        [one] if one == "covers" => {
            let tall = PixelSize::new(260, 620);
            let cells = Style::all().iter().map(|style| Cell { picture: Some(draw(&style.covers[0], tall)), words: style.name.clone() });
            return put("covers", cells.collect(), tall);
        }
        [one] if one == "all" => Style::all().to_vec(),
        [one] => vec![named(one)],
        _ => {
            let all: Vec<_> = if ids.is_empty() { Style::all().to_vec() } else { ids.iter().map(named).collect() };
            let pairs = |at: usize| all[at + 1..].iter().map(move |other| (at, other));
            (0..all.len()).flat_map(pairs).map(|(at, other)| Arc::new(Style::both(&all[at], other))).collect()
        }
    };
    styles.iter().for_each(wall);
}
