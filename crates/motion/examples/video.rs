//! Makes the loop of a video file and measures it: `cargo run -p freshcoat-motion --example video -- clip.mov target/live/clip-loop.mov`

use std::path::Path;
use std::time::Instant;

use freshcoat_motion::{first_frame, loop_from};
use freshcoat_render::Cancel;

#[path = "../tests/film_common/mod.rs"]
mod film_common;
use film_common::{apart, most_memory, read};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [video, to] = arguments.as_slice() else { return eprintln!("video <file> <loop.mov>") };
    let (video, to) = (Path::new(video), Path::new(to));
    let began = Instant::now();
    let photo = match first_frame(video) {
        Ok(photo) => photo,
        Err(error) => return eprintln!("{}: {error}", video.display()),
    };
    println!("first frame {} after {:.2} s", photo.size().text(), began.elapsed().as_secs_f64());
    let began = Instant::now();
    if let Err(error) = loop_from(video, to, &Cancel::new(), &|_| {}) {
        return eprintln!("{}: {error}", video.display());
    }
    let took = began.elapsed().as_secs_f64();
    let megabytes = std::fs::metadata(to).map_or(0.0, |about| about.len() as f64 / 1e6);
    println!("loop {megabytes:.1} MB in {took:.1} s, {:.0} MB of memory", most_memory());
    let (mut last, mut steps): (Option<Vec<u8>>, Vec<f64>) = (None, Vec::new());
    read(to, |frame| {
        match &last {
            Some(last) => steps.push(apart(last, &frame.bgra).0),
            None => println!("its first frame is {:.2} off the photo", apart(&photo.bgra, &frame.bgra).0),
        }
        last = Some(frame.bgra);
        true
    });
    let seam = apart(&last.unwrap_or_default(), &photo.bgra).0;
    let most = steps.iter().fold(0.0_f64, |most, step| most.max(*step));
    let mean = steps.iter().sum::<f64>() / steps.len().max(1) as f64;
    println!("{} frames; frame to frame {mean:.2} on average, {most:.2} at most, {seam:.2} at the seam", steps.len() + 1);
}
