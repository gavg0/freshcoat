//! Plays a loop at its own pace, as the app does, and says how long the frames took: `cargo run -p freshcoat-motion --example reel --
//! loop.mov 2880x1800 [seconds]`

use std::path::Path;
use std::time::{Duration, Instant};

use freshcoat_kit::{PixelSize, Rect};
use freshcoat_motion::Reel;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [file, size, rest @ ..] = arguments.as_slice() else { return eprintln!("reel <loop.mov> <width>x<height> [seconds]") };
    let (width, height) = size.split_once('x').expect("a size");
    let size = PixelSize::new(width.parse().expect("a width"), height.parse().expect("a height"));
    let seconds: f64 = rest.first().map_or(20.0, |seconds| seconds.parse().expect("seconds"));
    let began = Instant::now();
    let mut reel = Reel::open(Path::new(file)).expect("a loop");
    println!("{} at {:.2} a second, {:.2} s long, open after {:.1?}", reel.size().text(), reel.rate(), reel.seconds(), began.elapsed());
    let mut took = Vec::new();
    for index in 0..(seconds * reel.rate()) as u32 {
        let (began, at) = (Instant::now(), f64::from(index) / reel.rate());
        reel.frame(at, size, Rect::new(0.0, 0.0, 1.0, 1.0)).expect("a frame");
        took.push((began.elapsed(), at % reel.seconds()));
        std::thread::sleep(Duration::from_secs_f64(1.0 / reel.rate()).saturating_sub(began.elapsed()));
    }
    took.sort_by_key(|(took, _)| std::cmp::Reverse(*took));
    println!("median {:.1?}; the longest, and where in the loop:", took[took.len() / 2].0);
    took.iter().take(12).for_each(|(took, at)| println!("  {took:.1?} at {at:.2} s"));
}
