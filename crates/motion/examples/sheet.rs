//! Contact sheets of movement, for the eye:
//!
//!     sheet <folder> <words…>      starters with one of these in their id: eight shares of the loop, what changes between
//!                                  them (four times as strong), then one row and one column of the picture over the whole loop
//!     sheet <folder> shapes <names…>  the same for shapes with their standard values, all of them without a name
//!     sheet <folder> lucky <n> <s>  n shuffled pictures that move, from the dice s
//!     sheet <folder> rows <words…>  small: a picture per row, eight shares and its row over the loop, eleven to a sheet
//!     sheet <folder> large <words…> one frame at the size of a display, a third into the loop
//!     sheet <folder> times <words…> how long a frame takes at the size of a display
//!     sheet <folder> wall          every starter as it stands, those that move with a white bar
//!
//! In the row the loop runs downwards, in the column to the right: a jump is a line across, a straight edge a standstill.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use freshcoat_kit::{Dice, PhotoBaseSource, PixelSize, Recipe, Samples, ShapeKind, ShuffleOptions, Shuffler};
use freshcoat_motion::{frame, moves};
use freshcoat_render::{Bitmap, Cancel, PhotoSource, Quality, WallpaperRenderer, set_up};

const SHARES: usize = 8;
const FRAME: PixelSize = PixelSize { width: 384, height: 248 };
const DISPLAY: PixelSize = PixelSize { width: 3456, height: 2234 };
const STEPS: usize = 480;
const GAP: usize = 6;

struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
        None
    }
}

struct Sheet {
    width: usize,
    height: usize,
    bgra: Vec<u8>,
}

impl Sheet {
    fn new(width: usize, height: usize) -> Self {
        Self { width, height, bgra: [16, 16, 16, 255].repeat(width * height) }
    }

    fn put(&mut self, x: usize, y: usize, width: usize, height: usize, pixel: impl Fn(usize, usize) -> [u8; 4]) {
        for row in 0..height.min(self.height.saturating_sub(y)) {
            for column in 0..width.min(self.width.saturating_sub(x)) {
                let at = ((y + row) * self.width + x + column) * 4;
                self.bgra[at..at + 4].copy_from_slice(&pixel(column, row));
            }
        }
    }

    /// Through a bitmap file, because macOS has a converter for those.
    fn save(&self, file: &Path) -> Result<(), Box<dyn Error>> {
        let length = (54 + self.bgra.len()) as u32;
        let mut bytes = b"BM".to_vec();
        for word in [length, 0, 54, 40, self.width as u32, (self.height as u32).wrapping_neg(), 1 | 32 << 16, 0, 0, 2835, 2835, 0, 0] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend(&self.bgra);
        let draft = file.with_extension("bmp");
        std::fs::write(&draft, bytes)?;
        let words = ["-s", "format", "jpeg", "-s", "formatOptions", "82"];
        let done = Command::new("/usr/bin/sips").args(words).arg(&draft).arg("--out").arg(file).output()?;
        std::fs::remove_file(&draft)?;
        if done.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&done.stderr).into()) }
    }
}

fn pixel(picture: &Bitmap, x: usize, y: usize) -> [u8; 4] {
    let at = (y * picture.width + x) * 4;
    [picture.bgra[at], picture.bgra[at + 1], picture.bgra[at + 2], 255]
}

fn draw(recipe: &Recipe, at: f32, size: PixelSize, quality: Quality) -> Result<Bitmap, Box<dyn Error>> {
    frame(&WallpaperRenderer::shared(), recipe, at, size, quality, &NoPhotos, &Cancel::new()).map_err(|error| format!("{error:?}").into())
}

/// The mean and the largest difference of two pictures, in steps of 255.
fn away(a: &Bitmap, b: &Bitmap) -> (f64, u8) {
    let (sum, most) = a.bgra.iter().zip(b.bgra.iter()).fold((0_u64, 0), |(sum, most), (a, b)| {
        let away = a.abs_diff(*b);
        (sum + u64::from(away), most.max(away))
    });
    (sum as f64 / (a.width * a.height * 3) as f64, most)
}

/// How often a point goes back and forth: its whole way over the loop by twice its span. 1 is there and back once, more than a few
/// is flicker.
fn restless(film: &[Bitmap]) -> f64 {
    let (mut way, mut span) = (0_u64, 0_u64);
    for at in (1..film[0].bgra.len()).step_by(4) {
        let values = film.iter().map(|picture| picture.bgra[at]);
        let (low, high) = values.clone().fold((255, 0), |(low, high), value| (low.min(value), high.max(value)));
        // Below this it is rounding.
        if high - low >= 12 {
            way += values.zip(film.iter().cycle().skip(1)).map(|(now, next)| u64::from(now.abs_diff(next.bgra[at]))).sum::<u64>();
            span += 2 * u64::from(high - low);
        }
    }
    way as f64 / span.max(1) as f64
}

fn contact(name: &str, recipe: &Recipe, file: &Path) -> Result<(), Box<dyn Error>> {
    let (width, height) = (FRAME.width as usize, FRAME.height as usize);
    let frames: Vec<Bitmap> =
        (0..SHARES).map(|share| draw(recipe, share as f32 / SHARES as f32, FRAME, Quality::Full)).collect::<Result<_, _>>()?;

    let small = PixelSize::new(FRAME.width, FRAME.height);
    let film: Vec<Bitmap> =
        (0..STEPS).map(|step| draw(recipe, step as f32 / STEPS as f32, small, Quality::Draft)).collect::<Result<_, _>>()?;
    let steps: Vec<(f64, u8)> = (0..STEPS).map(|step| away(&film[step], &film[(step + 1) % STEPS])).collect();
    let mean = steps.iter().map(|step| step.0).sum::<f64>() / STEPS as f64;
    let widest = steps.iter().map(|step| step.0).fold(0.0, f64::max);
    let least = steps.iter().map(|step| step.0).fold(f64::MAX, f64::min);
    let most = steps.iter().map(|step| step.1).max().unwrap_or(0);
    let range = film.iter().map(|other| away(&film[0], other).0).fold(0.0, f64::max);
    println!(
        "{name:28} step mean {mean:5.3} least {least:5.3} widest {widest:5.3}  last to first {:5.3}  most {most:3}  from the still {range:5.2}  restless {:4.2}",
        steps[STEPS - 1].0,
        restless(&film)
    );

    let half = width / 2;
    let mut sheet = Sheet::new(4 * width + 5 * GAP, 2 * height + height / 2 + STEPS / 2 + 5 * GAP);
    for (index, picture) in frames.iter().enumerate() {
        let (x, y) = (GAP + index % 4 * (width + GAP), GAP + index / 4 * (height + GAP));
        sheet.put(x, y, width, height, |x, y| pixel(picture, x, y));
        let next = &frames[(index + 1) % SHARES];
        sheet.put(GAP + index * (half + 3), 3 * GAP + 2 * height, half, height / 2, |x, y| {
            let (a, b) = (pixel(picture, 2 * x, 2 * y), pixel(next, 2 * x, 2 * y));
            let strong = |k: usize| a[k].abs_diff(b[k]).saturating_mul(4);
            [strong(0), strong(1), strong(2), 255]
        });
    }
    let y = 4 * GAP + 2 * height + height / 2;
    sheet.put(GAP, y, 2 * width, STEPS / 2, |x, y| pixel(&film[2 * y], x / 2, height * 45 / 100));
    let left = 2 * GAP + 2 * width;
    sheet.put(left, y, 2 * width, STEPS / 2, |x, y| pixel(&film[x * STEPS / (2 * width)], width * 42 / 100, y * height / (STEPS / 2)));
    sheet.save(file)
}

fn rows(list: &[(String, Recipe)], file: &Path) -> Result<(), Box<dyn Error>> {
    let size = PixelSize::new(208, 134);
    let (width, height) = (size.width as usize, size.height as usize);
    let mut sheet = Sheet::new((SHARES + 1) * (width + 3), list.len() * (height + 3));
    for (row, (name, recipe)) in list.iter().enumerate() {
        println!("{} {name}", file.display());
        for share in 0..SHARES {
            let picture = draw(recipe, share as f32 / SHARES as f32, size, Quality::Full)?;
            sheet.put(share * (width + 3), row * (height + 3), width, height, |x, y| pixel(&picture, x, y));
        }
        let film: Vec<Bitmap> =
            (0..height).map(|step| draw(recipe, step as f32 / height as f32, size, Quality::Draft)).collect::<Result<_, _>>()?;
        sheet.put(SHARES * (width + 3), row * (height + 3), width, height, |x, y| pixel(&film[y], x, height * 45 / 100));
    }
    sheet.save(file)
}

fn wall(file: &Path) -> Result<(), Box<dyn Error>> {
    const COLUMNS: usize = 8;
    let size = PixelSize::new(240, 155);
    let (width, height) = (size.width as usize + GAP, size.height as usize + 2 * GAP);
    let pictures = Samples::pictures();
    let mut sheet = Sheet::new(COLUMNS * width + GAP, pictures.len().div_ceil(COLUMNS) * height + GAP);
    for (index, picture) in pictures.iter().enumerate() {
        let drawn = draw(&picture.recipe, 0.0, size, Quality::Full)?;
        let (x, y) = (GAP + index % COLUMNS * width, GAP + index / COLUMNS * height);
        sheet.put(x, y, drawn.width, drawn.height, |x, y| pixel(&drawn, x, y));
        if moves(&picture.recipe) {
            sheet.put(x, y + drawn.height + 1, drawn.width, 3, |_, _| [255; 4]);
        }
    }
    sheet.save(file)
}

fn main() -> Result<(), Box<dyn Error>> {
    set_up();
    let words: Vec<String> = std::env::args().skip(1).collect();
    let (folder, mut words) = words.split_first().ok_or("Which folder?")?;
    let small = words.first().is_some_and(|word| word == "rows");
    let times = words.first().is_some_and(|word| word == "times");
    let large = words.first().is_some_and(|word| word == "large");
    if small || times || large {
        words = &words[1..];
    }
    let folder = PathBuf::from(folder);
    std::fs::create_dir_all(&folder)?;
    let list: Vec<(String, Recipe)> = match words.first().map(String::as_str) {
        Some("wall") => return wall(&folder.join("wall.jpg")),
        Some("shapes") => {
            let is_wanted = |shape: &ShapeKind| words.len() == 1 || words[1..].iter().any(|word| word == shape.raw_value());
            let standard = |shape: ShapeKind| Recipe::shaped(shape, [], shape.palettes()[0].colors);
            ShapeKind::ALL.into_iter().filter(is_wanted).map(|shape| (format!("shape-{}", shape.raw_value()), standard(shape))).collect()
        }
        Some("lucky") => {
            let count = words.get(1).and_then(|count| count.parse().ok()).unwrap_or(12);
            let made = Shuffler::recipes(
                count * 4,
                &ShuffleOptions::default(),
                &mut Dice::new(words.get(2).and_then(|seed| seed.parse().ok()).unwrap_or(7)),
            );
            made.into_iter().filter(moves).take(count).enumerate().map(|(index, recipe)| (format!("lucky-{index}"), recipe)).collect()
        }
        _ => {
            let wanted = |id: &str| words.is_empty() || words.iter().any(|word| id.contains(word.as_str()));
            Samples::pictures().iter().filter(|p| wanted(&p.id)).map(|p| (p.id.clone(), p.recipe.clone())).collect()
        }
    };
    if small {
        let moving: Vec<_> = list.into_iter().filter(|(_, recipe)| moves(recipe)).collect();
        for (index, some) in moving.chunks(11).enumerate() {
            rows(some, &folder.join(format!("rows-{index}.jpg")))?;
        }
        return Ok(());
    }
    for (name, recipe) in list {
        if !moves(&recipe) {
            println!("{name:28} stands still");
            continue;
        }
        if large {
            let picture = draw(&recipe, 1.0 / 3.0, DISPLAY, Quality::Full)?;
            let mut sheet = Sheet::new(picture.width, picture.height);
            sheet.put(0, 0, picture.width, picture.height, |x, y| pixel(&picture, x, y));
            sheet.save(&folder.join(format!("{name}-large.jpg")))?;
            continue;
        }
        if times {
            // The first one compiles and writes the words.
            draw(&recipe, 0.5, DISPLAY, Quality::Full)?;
            let started = Instant::now();
            for step in 1..=4 {
                draw(&recipe, step as f32 / 9.0, DISPLAY, Quality::Full)?;
            }
            println!("{name:28} {:4.0} ms", started.elapsed().as_secs_f64() * 250.0);
            continue;
        }
        contact(&name, &recipe, &folder.join(format!("{name}.jpg")))?;
    }
    Ok(())
}
