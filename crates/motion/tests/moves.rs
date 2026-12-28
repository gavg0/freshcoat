//! What moves, and that it does so without a jump, a seam or a different picture.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Instant;

use freshcoat_kit::{
    Dice, EffectKind, Fill, Layer, Palette, PhotoBase, PhotoBaseSource, Picture, PixelSize, PosterLayout, Recipe, ShapeKind,
    ShuffleOptions, Shuffler, Starters,
};
use freshcoat_motion::{FRAMES_PER_SECOND, SECONDS, frame, moves};
use freshcoat_render::{Bitmap, Cancel, PhotoSource, Quality, WallpaperRenderer, set_up};

struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
        None
    }
}

fn starters() -> &'static [Picture] {
    static ONCE: LazyLock<()> = LazyLock::new(set_up);
    LazyLock::force(&ONCE);
    Starters::pictures()
}

fn renderer() -> Arc<WallpaperRenderer> {
    WallpaperRenderer::shared()
}

fn at(recipe: &Recipe, share: f32, size: PixelSize, quality: Quality) -> Bitmap {
    frame(&renderer(), recipe, share, size, quality, &NoPhotos, &Cancel::new()).expect("a frame")
}

fn still(recipe: &Recipe, size: PixelSize, quality: Quality) -> Bitmap {
    renderer().image(recipe, size, quality, &NoPhotos, &Cancel::new()).expect("a picture")
}

/// The mean difference of two pictures in steps of 255.
fn away(a: &Bitmap, b: &Bitmap) -> f64 {
    let sum: u64 = a.bgra.iter().zip(b.bgra.iter()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    sum as f64 / (a.width * a.height * 3) as f64
}

/// Every frame of the film against the next one, the last against the first.
fn check_steps(name: &str, recipe: &Recipe, least: f64) -> Vec<String> {
    let count = (SECONDS * f64::from(FRAMES_PER_SECOND)) as usize;
    let film: Vec<Bitmap> =
        (0..count).map(|index| at(recipe, index as f32 / count as f32, PixelSize::new(192, 124), Quality::Full)).collect();
    let steps: Vec<f64> = (0..count).map(|index| away(&film[index], &film[(index + 1) % count])).collect();
    let mean = steps.iter().sum::<f64>() / count as f64;
    let mut wrong = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        // Around it, without itself: movement that gathers pace is fine, a jump isn't.
        let around = (1..=4).flat_map(|k| [steps[(index + k) % count], steps[(index + count - k) % count]]).sum::<f64>() / 8.0;
        if *step > around * 1.5 + 0.06 || *step > mean * 3.0 + 0.06 {
            wrong.push(format!("{name}: frame {index} jumps by {step:.3}, around it {around:.3}, on average {mean:.3}"));
        }
    }
    let range = film.iter().map(|other| away(&film[0], other)).fold(0.0, f64::max);
    if range < least {
        wrong.push(format!("{name}: nobody sees it move ({range:.2})"));
    }
    if mean > 3.0 {
        wrong.push(format!("{name}: too lively ({mean:.2})"));
    }
    wrong
}

#[test]
fn no_starter_jumps() {
    let moving = starters().iter().filter(|picture| moves(&picture.recipe));
    let wrong: Vec<String> = moving.flat_map(|picture| check_steps(&picture.id, &picture.recipe, 1.5)).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn no_shape_jumps_at_the_ends_of_its_ranges() {
    let mut wrong = Vec::new();
    for shape in ShapeKind::ALL {
        for end in [0, 1] {
            let mut recipe = Recipe::shaped(shape, [], shape.palettes()[0].colors).with_seed(17.3);
            if let freshcoat_kit::Base::Shape(_, values) = &mut recipe.base {
                let ends = shape.params().iter().map(|param| [*param.range.start(), *param.range.end()][end]);
                values.extend(shape.params().iter().map(|param| param.id.to_owned()).zip(ends));
            }
            if moves(&recipe) {
                wrong.extend(check_steps(&format!("{shape:?} {end}"), &recipe, 0.4));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_loop_starts_and_ends_with_the_still() {
    let size = PixelSize::new(300, 194);
    for picture in starters() {
        let still = still(&picture.recipe, size, Quality::Full);
        for share in [0.0, 1.0, -2.0] {
            assert!(at(&picture.recipe, share, size, Quality::Full).bgra == still.bgra, "{} at {share}", picture.id);
        }
        // The shader that moves is another one. Without movement it draws the same picture, but for rounding: Pour folds that
        // over and over, which is still far less than anybody sees.
        let near = away(&at(&picture.recipe, 1e-6, size, Quality::Full), &still);
        assert!(near < 0.25, "{}: {near}", picture.id);
    }
}

#[test]
fn what_stands_still_is_the_still_all_the_time() {
    let size = PixelSize::new(200, 130);
    let standing: Vec<_> = starters().iter().filter(|picture| !moves(&picture.recipe)).collect();
    assert_eq!(standing.len(), 5, "{:?}", standing.iter().map(|picture| &picture.id).collect::<Vec<_>>());
    for picture in standing {
        assert!(at(&picture.recipe, 0.4, size, Quality::Draft).bgra == still(&picture.recipe, size, Quality::Draft).bgra, "{}", picture.id);
    }
}

#[test]
fn photos_hard_grids_and_twinkling_prints_stand_still() {
    set_up();
    let sun = Recipe::shaped(ShapeKind::Arch, [], Palette::EMBER.colors);
    assert!(moves(&sun));
    assert!(moves(&sun.clone().with_layers([Layer::new(EffectKind::Spray), Layer::new(EffectKind::Dots)])));
    for kind in [EffectKind::Ascii, EffectKind::Dither, EffectKind::Stipple, EffectKind::FallOut] {
        assert!(!moves(&sun.clone().with_layers([Layer::new(kind)])), "{kind:?}");
        assert!(moves(&sun.clone().with_layers([Layer { is_on: false, ..Layer::new(kind) }])), "{kind:?} is off");
    }
    for shape in [ShapeKind::Blocks, ShapeKind::Phases] {
        assert!(!moves(&Recipe::shaped(shape, [], Palette::EMBER.colors)), "{shape:?}");
    }
    assert!(!moves(&Recipe::plain(PhotoBase::file("a.heic"))));
    assert!(!moves(&Recipe { grain: 0.1, ..Recipe::plain(PhotoBase::file("a.heic")) }));
}

/// Words choose light or dark by what is behind them. That must not change while it moves.
#[test]
fn words_keep_their_place_and_their_ink() {
    set_up();
    let size = PixelSize::new(480, 310);
    let mut dice = Dice::new(5);
    let options = ShuffleOptions { effects: Some(Vec::new()), ..ShuffleOptions::default() };
    let mut checked = 0;
    for recipe in Shuffler::recipes(40, &options, &mut dice) {
        let bare = Recipe { layers: Vec::new(), grain: 0.0, ..recipe };
        let block = PosterLayout::Centre.block(Some("Slow"), None);
        if !moves(&bare) || block.fill != Fill::Color {
            continue;
        }
        let worded = bare.clone().with_layers([Layer::text(block)]);
        let (without, with) = (still(&bare, size, Quality::Full), still(&worded, size, Quality::Full));
        let ink: Vec<usize> = (0..with.bgra.len()).filter(|index| with.bgra[*index].abs_diff(without.bgra[*index]) > 90).collect();
        for share in [0.25, 0.5, 0.75] {
            let later = at(&worded, share, size, Quality::Full);
            let same = ink.iter().filter(|index| with.bgra[**index].abs_diff(later.bgra[**index]) < 6).count();
            assert!(same * 100 >= ink.len() * 85, "{same} of {} at {share}: {worded:?}", ink.len());
        }
        checked += 1;
    }
    assert!(checked >= 15, "{checked}");
}

#[test]
fn asking_costs_nothing() {
    let pictures = starters();
    let started = Instant::now();
    let count: usize = (0..2000).map(|_| pictures.iter().filter(|picture| moves(std::hint::black_box(&picture.recipe))).count()).sum();
    assert!(count > 0);
    assert!(started.elapsed().as_millis() < 500, "{:?} for {} answers", started.elapsed(), 2000 * pictures.len());
}
