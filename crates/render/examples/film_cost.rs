//! What a frame of the film costs on this Mac, picture by picture and way by way.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use freshcoat_kit::{PhotoBaseSource, PixelSize, Samples};
use freshcoat_render::{Cancel, Composer, Face, Passage, PhotoSource, Shot, WallpaperRenderer, Way};

struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
        None
    }
}

fn main() {
    let picture = |name: &str| {
        let id = format!("starter-{name}");
        Face::Picture(Arc::new(Samples::pictures().iter().find(|picture| picture.id == id).expect("a starter").recipe.clone()))
    };
    let renderer = WallpaperRenderer::shared();
    let began = Instant::now();
    renderer.warm_up();
    println!("the first kernels after {:.0} ms", began.elapsed().as_secs_f32() * 1000.0);
    renderer.prepare_film().expect("the shaders");
    let mut composer = Composer::new(renderer, Arc::new(NoPhotos));
    let window = PixelSize::new(2880, 1800);
    let mut run = |shot: &Shot, detail: f32| {
        let mut all = Vec::new();
        for index in 0..12 {
            let began = Instant::now();
            let frame = composer.compose(shot, index as f32 / 16.0, window, detail, &Cancel::new()).expect("a frame");
            if index > 3 {
                all.push((began.elapsed().as_secs_f32() * 1000.0, frame.pictures, frame.join));
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all[all.len() / 2]
    };
    run(&Shot::of(picture("jade")), 0.5);
    println!("the first frame after {:.0} ms", began.elapsed().as_secs_f32() * 1000.0);
    println!("{:<14} {:>30} {:>30} {:>30}", "all, pictures, join", "1440 x 900", "1920 x 1200", "2880 x 1800");
    let names = "ring-halo ember-pour rose-metal cobalt-pour petrol copper-sheet pilot-light nautilus blue-sheets jade black-chrome reeded-sheets moondust mercury soap";
    for name in names.split(' ') {
        let costs = [0.5, 2.0 / 3.0, 1.0].map(|detail| {
            let (all, pictures, join) = run(&Shot::of(picture(name)), detail);
            format!("{all:>9.1} {pictures:>9.1} {join:>9.1}")
        });
        println!("{name:<14} {} {} {}", costs[0], costs[1], costs[2]);
    }
    for way in [Way::Glass, Way::Ring, Way::Grain, Way::Melt, Way::Slices, Way::Soak, Way::Coat, Way::Pull] {
        let passage = Passage { to: picture("rose-metal"), way, done: 0.5, at: [0.5, 0.5] };
        let (all, pictures, join) = run(&Shot { passage: Some(passage), ..Shot::of(picture("ember-pour")) }, 0.5);
        println!("{way:?}: {all:.1} {pictures:.1} {join:.1}");
    }
}
