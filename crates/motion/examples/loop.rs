//! Makes loops of starters and measures them. Without seconds it is the whole loop as the app makes it, in `live/loops` in the
//! folder; with some only its beginning.
//!
//! `cargo run -p freshcoat-motion --example loop -- slow-halo 3456x2234 target/live [seconds]`, or `all` for every one that moves

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use freshcoat_kit::{Picture, PixelSize, Samples, WallpaperFolder};
use freshcoat_motion::{FRAMES_PER_SECOND, Loops, SECONDS, frame, moves};
use freshcoat_render::{Cancel, Quality, WallpaperRenderer};

#[path = "../tests/film_common/mod.rs"]
mod film_common;
use film_common::{NoPhotos, apart, apart_softly, most_memory, read};

fn main() {
    freshcoat_render::set_up();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let name = arguments.first().map_or("slow-halo", String::as_str);
    let (width, height) = arguments.get(1).and_then(|size| size.split_once('x')).unwrap_or(("3456", "2234"));
    let size = PixelSize::new(width.parse().expect("a width"), height.parse().expect("a height"));
    let folder = Path::new(arguments.get(2).map_or("target/live", String::as_str));
    let seconds = arguments.get(3).map(|seconds| seconds.parse().expect("seconds"));
    let mut all = Samples::pictures().iter().filter(|picture| moves(&picture.recipe));
    if name == "all" {
        all.for_each(|picture| film(picture, size, folder, seconds));
    } else {
        film(all.find(|picture| picture.id == format!("starter-{name}")).expect("a starter that moves"), size, folder, seconds);
    }
}

fn film(picture: &Picture, size: PixelSize, folder: &Path, seconds: Option<f64>) {
    let whole = (SECONDS * f64::from(FRAMES_PER_SECOND)) as u32;
    let name = picture.id.trim_start_matches("starter-");
    let (renderer, cancel) = (WallpaperRenderer::shared(), Cancel::new());
    let draw = |index| frame(&renderer, &picture.recipe, index as f32 / whole as f32, size, Quality::Full, &NoPhotos, &cancel);
    let still = draw(0).expect("a picture");
    let began = Instant::now();
    let file = if let Some(seconds) = seconds {
        let file = folder.join(format!("{name}.mov"));
        let count = (seconds * f64::from(FRAMES_PER_SECOND)) as u32;
        freshcoat_motion::write(&file, size, count, &cancel, &|_| {}, &mut |index| draw(index)).expect("a film");
        file
    } else {
        let loops = Loops::new(&WallpaperFolder::new(folder), renderer.clone(), Arc::new(NoPhotos));
        loops.make(&picture.recipe, size, &cancel, &|_| {}).expect("a loop")
    };
    let took = began.elapsed().as_secs_f64();
    let memory = most_memory();
    let megabytes = std::fs::metadata(&file).expect("the loop").len() as f64 / 1e6;

    let (mut last, mut first, mut shown): (Option<Vec<u8>>, Option<Vec<u8>>, f64) = (None, None, 0.0);
    let (mut soft_keys, mut soft_others) = (Vec::new(), Vec::new());
    let (mut keys, mut others) = (Vec::new(), Vec::new());
    read(&file, |frame| {
        if let Some(last) = &last {
            let step = apart(last, &frame.bgra).0;
            let soft = apart_softly(last, &frame.bgra, frame.width).0;
            let is_key = frame.index % FRAMES_PER_SECOND as usize == 0;
            (if is_key { &mut keys } else { &mut others }).push(step);
            (if is_key { &mut soft_keys } else { &mut soft_others }).push(soft);
        } else {
            shown = apart(&still.bgra, &frame.on_screen()).0;
            first = Some(frame.bgra.clone());
        }
        last = Some(frame.bgra);
        true
    });
    let mean = |list: &[f64]| list.iter().sum::<f64>() / list.len().max(1) as f64;
    println!(
        "{name:<20} {took:5.1} s, {megabytes:5.1} MB, first frame {shown:.2} off, frame to frame {:.2} (softly {:.3}), \
         at key frames {:.2} ({:.3}), at the seam {:.2}, most memory {:.0} MB",
        mean(&others),
        mean(&soft_others),
        mean(&keys),
        mean(&soft_keys),
        apart(&last.expect("frames"), &first.expect("frame 0")).0,
        memory
    );
}
