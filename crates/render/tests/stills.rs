//! Movement on the lock screen came later, and no picture on the desktop may look different for it.

mod common;

use std::fmt::Write;
use std::path::Path;
use std::process::Command;

use freshcoat_kit::{Base, EffectKind, Layer, Palette, PhotoBase, PixelSize, PosterLayout, Recipe, Samples, ShapeKind, Starters};
use freshcoat_render::{Cancel, Quality, WallpaperRenderer};
use objc2_core_graphics::kCGColorSpaceSRGB;
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};
use sha2::{Digest, Sha256};

const RECORD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/stills.txt");

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().take(8).fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn recipes() -> Vec<(String, Recipe)> {
    let samples = Samples::pictures();
    // Libraries of 0.3 still hold those.
    let later = Starters::pictures().iter().filter(|picture| samples.iter().all(|known| known.id != picture.id));
    let mut all: Vec<_> = samples.iter().chain(later).map(|picture| (picture.id.clone(), picture.recipe.clone())).collect();
    all.extend(ShapeKind::ALL.map(|shape| (format!("shape-{}", shape.raw_value()), Recipe::shaped(shape, [], shape.palettes()[0].colors))));
    all.extend(EffectKind::ALL.map(|kind| {
        let layer = if kind == EffectKind::Text { Layer::text(PosterLayout::Centre.block(Some("Halo"), None)) } else { Layer::new(kind) };
        let recipe = Recipe::shaped(ShapeKind::Halo, [], Palette::EMBER.colors).with_layers([layer]);
        (format!("effect-{}", kind.raw_value()), recipe)
    }));
    all.push(("photo".into(), Recipe::new(Base::Photo(PhotoBase::file("steps.png")), Palette::EMBER.colors)));
    all
}

/// Graphics chip and macOS: another pair may round differently.
fn machine() -> String {
    let chip = MTLCreateSystemDefaultDevice().expect("a graphics chip").name();
    let system = Command::new("/usr/bin/sw_vers").arg("-productVersion").output().expect("macOS").stdout;
    format!("{chip}, macOS {}", String::from_utf8_lossy(&system).trim())
}

/// The shader without what only the moving kernel gets.
fn without_movement(shader: &str) -> String {
    let start = shader.find("#ifdef MOVING").expect("the helpers");
    let end = start + shader[start..].find("#endif\n").expect("their end") + 7;
    let shader = [&shader[..start], &shader[end..]].concat();
    let mut left = String::new();
    let mut rest = shader.as_str();
    while let Some(at) = rest.find("M(") {
        let is_macro = !rest[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let inside = &rest[at + 2..];
        if !is_macro {
            left += &rest[..at + 2];
            rest = inside;
            continue;
        }
        left += rest[..at].strip_suffix(' ').unwrap_or(&rest[..at]);
        let mut depth = 1;
        let length = inside.find(|c| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            depth == 0
        });
        rest = &inside[length.expect("the end of M()") + 1..];
    }
    left + rest
}

/// This holds on every Mac: Metal compiles the stills from the very words of Freshcoat 0.2. When a still changes on purpose, this and
/// `stills.txt` change with it, and `WallpaperRenderer::VERSION` goes up. A new shape or effect changes the hash and only adds lines
/// to the records: AGENTS.md says how, and the version stays.
#[test]
fn the_stills_are_drawn_by_the_shader_they_always_had() {
    let now = hash(without_movement(include_str!("../src/shader.metal")).as_bytes());
    assert_eq!(now, "b55635748bad7d08", "a new shape or effect? See \"Record pictures again\" in AGENTS.md");
}

/// `stills.txt` was written before the shader learned to move. `FRESHCOAT_RECORD_STILLS=1` writes it again.
#[test]
fn every_still_is_what_it_was() {
    let library = common::Library::new();
    let photo = common::OnePhoto(library.file("steps.png"));
    // SAFETY: a constant of macOS.
    common::photo(&photo.0, "public.png", 900, 600, unsafe { kCGColorSpaceSRGB });
    let renderer = WallpaperRenderer::shared();
    let halo = Recipe::shaped(ShapeKind::Halo, [], Palette::EMBER.colors);
    renderer.image_at(0.3, &halo, PixelSize::new(48, 30), Quality::Draft, &photo, &Cancel::new()).expect("a picture that moves");
    let mut lines = vec![machine()];
    for (name, recipe) in recipes() {
        for (size, quality) in [(PixelSize::new(480, 300), Quality::Full), (PixelSize::new(700, 452), Quality::Draft)] {
            let picture = renderer.image(&recipe, size, quality, &photo, &Cancel::new()).expect("a picture");
            lines.push(format!("{name} {quality:?} {}", hash(&picture.bgra)));
        }
    }
    if std::env::var_os("FRESHCOAT_RECORD_STILLS").is_some() {
        std::fs::write(Path::new(RECORD), lines.join("\n") + "\n").expect("the record");
        return;
    }
    let record = std::fs::read_to_string(RECORD).expect("the record");
    let known: Vec<&str> = record.lines().collect();
    if known[0] != lines[0] {
        eprintln!("recorded on {}, this is {}: not compared", known[0], lines[0]);
        return;
    }
    let is_known = |line: &&String| known.iter().any(|known| known.split(' ').next() == line.split(' ').next());
    let new: Vec<_> = lines.iter().skip(1).filter(|line| !is_known(line)).collect();
    assert!(new.is_empty(), "not recorded yet, see \"Record pictures again\" in AGENTS.md: {new:#?}");
    assert_eq!(known.len(), lines.len());
    let changed: Vec<_> = lines.iter().zip(&known).filter(|(now, then)| now != then).map(|(now, _)| now).collect();
    assert!(changed.is_empty(), "{changed:#?}");
}
