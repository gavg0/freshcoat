//! The loops on the lock screen are drawn by the moving kernel, and nothing that was added for the introduction may change them.

mod common;

use std::path::Path;

use freshcoat_kit::{PixelSize, Recipe, Samples, ShapeKind, Starters};
use freshcoat_render::{Cancel, Quality, WallpaperRenderer};
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};
use sha2::{Digest, Sha256};

const RECORD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/moving.txt");

/// `moving.txt` was written before the picture could be bent. `FRESHCOAT_RECORD_MOVING=1` writes it again.
#[test]
fn every_frame_of_a_loop_is_what_it_was() {
    let chip = MTLCreateSystemDefaultDevice().expect("a graphics chip").name();
    let system = std::process::Command::new("/usr/bin/sw_vers").arg("-productVersion").output().expect("macOS").stdout;
    let mut lines = vec![format!("{chip}, macOS {}", String::from_utf8_lossy(&system).trim())];
    let renderer = WallpaperRenderer::shared();
    let photos = common::OnePhoto("none".into());
    let shapes =
        ShapeKind::ALL.map(|shape| (format!("shape-{}", shape.raw_value()), Recipe::shaped(shape, [], shape.palettes()[0].colors)));
    let samples = Samples::pictures();
    let later = Starters::pictures().iter().filter(|picture| samples.iter().all(|known| known.id != picture.id));
    let starters = samples.iter().chain(later).filter(|picture| picture.recipe.shape().is_some());
    for (name, recipe) in shapes.into_iter().chain(starters.map(|picture| (picture.id.clone(), picture.recipe.clone()))) {
        for (share, size, quality) in [(0.3, PixelSize::new(480, 300), Quality::Full), (0.71, PixelSize::new(700, 452), Quality::Draft)] {
            let picture = renderer.image_at(share, &recipe, size, quality, &photos, &Cancel::new()).expect("a picture");
            let hash: String = Sha256::digest(&picture.bgra).iter().take(8).map(|byte| format!("{byte:02x}")).collect();
            lines.push(format!("{name} {share} {hash}"));
        }
    }
    if std::env::var_os("FRESHCOAT_RECORD_MOVING").is_some() {
        std::fs::write(Path::new(RECORD), lines.join("\n") + "\n").expect("the record");
        return;
    }
    let record = std::fs::read_to_string(RECORD).expect("the record");
    let known: Vec<&str> = record.lines().collect();
    if known[0] != lines[0] {
        eprintln!("recorded on {}, this is {}: not compared", known[0], lines[0]);
        return;
    }
    assert_eq!(known.len(), lines.len());
    let changed: Vec<_> = lines.iter().zip(&known).filter(|(now, then)| now != then).map(|(now, _)| now).collect();
    assert!(changed.is_empty(), "{changed:#?}");
}
