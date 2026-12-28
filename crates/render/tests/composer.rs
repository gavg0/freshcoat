//! The film's frames: exact ends of every way, strips, holes and frames that are held.

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use freshcoat_kit::{Base, EffectKind, Layer, Palette, PhotoBase, PhotoBaseSource, PixelSize, Recipe};
use freshcoat_render::{
    Bend, Cancel, Card, Composed, Composer, Face, Passage, PhotoSource, Plate, Print, Quality, RenderError, Shot, Still, Strip,
    WallpaperRenderer, Way, coated, pulled,
};
use objc2_core_graphics::kCGColorSpaceSRGB;

const SIZE: PixelSize = PixelSize { width: 640, height: 400 };
const WAYS: [Way; 8] = [Way::Glass, Way::Ring, Way::Grain, Way::Melt, Way::Slices, Way::Soak, Way::Coat, Way::Pull];

fn composer() -> Composer {
    Composer::new(WallpaperRenderer::shared(), Arc::new(common::OnePhoto("none".into())))
}

fn recipe(name: &str) -> Arc<Recipe> {
    Arc::new(common::starter(name).recipe)
}

fn picture(name: &str) -> Face {
    Face::Picture(recipe(name))
}

fn drawn(composer: &mut Composer, shot: &Shot, share: f32) -> Composed {
    composer.compose(shot, share, SIZE, 1.0, &Cancel::new()).expect("a frame")
}

fn way(from: Face, to: Face, way: Way, done: f32) -> Shot {
    Shot { passage: Some(Passage { to, way, done, at: [0.9, 0.85] }), ..Shot::of(from) }
}

/// The largest and the mean difference of two frames, in steps of 255.
fn apart(a: &[u8], b: &[u8]) -> (u8, f64) {
    assert_eq!(a.len(), b.len());
    let all = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
    (all.clone().max().unwrap_or(0), all.map(f64::from).sum::<f64>() / a.len() as f64)
}

#[test]
fn a_face_is_the_picture_the_renderer_draws() {
    let photos = common::OnePhoto("none".into());
    for name in ["ember-pour", "rose-metal", "moondust", "cobalt-pour", "crescents"] {
        let frame = drawn(&mut composer(), &Shot::of(picture(name)), 0.37);
        let share = if name == "crescents" { 0.0 } else { 0.37 };
        let still = WallpaperRenderer::shared().image_at(share, &recipe(name), SIZE, Quality::Draft, &photos, &Cancel::new());
        let (most, mean) = apart(&frame.bgra, &still.expect("a picture").bgra);
        assert!(most <= 2 && mean < 0.05, "{name}: {most} {mean}");
    }
}

#[test]
fn every_way_begins_and_ends_on_the_plain_faces() {
    let mut composer = composer();
    let (from, to) = (picture("ember-pour"), picture("rose-metal"));
    let ends = [&from, &to].map(|face| drawn(&mut composer, &Shot::of(face.clone()), 0.2).bgra);
    for by in WAYS {
        for (done, end) in [(0.0, &ends[0]), (1.0, &ends[1])] {
            let frame = drawn(&mut composer, &way(from.clone(), to.clone(), by, done), 0.2);
            assert!(frame.bgra == *end, "{by:?} at {done}");
        }
        for (done, end) in [(0.004, &ends[0]), (0.996, &ends[1])] {
            let frame = drawn(&mut composer, &way(from.clone(), to.clone(), by, done), 0.2);
            let (_, mean) = apart(&frame.bgra, end);
            assert!(mean < 0.6, "{by:?} at {done}: {mean}");
        }
    }
}

#[test]
fn wet_paint_hangs_where_it_is_asked_to() {
    let mut composer = composer();
    let grey = drawn(&mut composer, &Shot::of(Face::Grey), 0.2).bgra;
    let aspect = SIZE.aspect() as f32;
    for (way, share) in [Way::Coat, Way::Pull].into_iter().flat_map(|way| [0.25, 0.5, 0.8].map(|share| (way, share))) {
        let done = if way == Way::Coat { coated(share, aspect) } else { pulled(share, aspect) };
        let passage = Passage { to: picture("cobalt-pour"), way, done, at: [0.3, 0.5] };
        let frame = drawn(&mut composer, &Shot { passage: Some(passage), ..Shot::of(Face::Grey) }, 0.2).bgra;
        let is_grey = |(a, b): (&[u8], &[u8])| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) < 60);
        let left = grey.chunks(4).zip(frame.chunks(4)).filter(|pair| is_grey(*pair)).count() as f32 / (640.0 * 400.0);
        assert!((left - share).abs() < 0.17, "{share}: {left}");
    }
}

#[test]
fn a_strip_over_everything_is_the_picture() {
    let mut composer = composer();
    let strip = |right: f32, comes: f32| Strip { recipe: recipe("jade"), left: 0.0, right, shift: 0.0, comes, from_above: true };
    let whole = drawn(&mut composer, &Shot::of(picture("jade")), 0.4);
    let under = || Box::new(picture("petrol"));
    assert!(drawn(&mut composer, &Shot::of(Face::Strips(under(), vec![strip(0.5, 1.0), strip(1.0, 1.0)])), 0.4).bgra == whole.bgra);
    // Just before that it is so close that nobody sees the change.
    let nearly = drawn(&mut composer, &Shot::of(Face::Strips(under(), vec![strip(0.9999, 1.0)])), 0.4);
    assert!(apart(&nearly.bgra, &whole.bgra).1 < 0.3);
}

#[test]
fn strips_next_to_each_other_leave_no_line() {
    let mut composer = composer();
    let ice = recipe("sherbet");
    let edges = [0.0, 0.213, 0.4007, 0.6, 0.81, 1.0];
    let strips = edges.windows(2).map(|edge| Strip {
        recipe: ice.clone(),
        left: edge[0],
        right: edge[1],
        shift: 0.0,
        comes: 1.0,
        from_above: false,
    });
    let frame = drawn(&mut composer, &Shot::of(Face::Strips(Box::new(Face::Black), strips.collect())), 0.1);
    let whole = drawn(&mut composer, &Shot::of(Face::Picture(ice)), 0.1);
    let (most, mean) = apart(&frame.bgra, &whole.bgra);
    assert!(most <= 4 && mean < 0.3, "{most} {mean}");
}

#[test]
fn clear_is_a_hole_and_nothing_is_left_at_the_end() {
    let mut composer = composer();
    for by in WAYS {
        let half = drawn(&mut composer, &way(picture("petrol"), Face::Clear, by, 0.5), 0.0);
        let alphas = || half.bgra.as_chunks::<4>().0.iter().map(|pixel| pixel[3]);
        assert!(alphas().any(|alpha| alpha == 255) && alphas().any(|alpha| alpha < 40), "{by:?}");
        let gone = drawn(&mut composer, &way(picture("petrol"), Face::Clear, by, 1.0), 0.0);
        assert!(gone.bgra.iter().all(|byte| *byte == 0));
    }
}

#[test]
fn a_held_frame_is_the_frame() {
    let mut composer = composer();
    let running = drawn(&mut composer, &way(picture("ember-pour"), picture("jade"), Way::Glass, 0.5), 0.3);
    composer.hold(Some(Still { width: running.width, height: running.height, bgra: &running.bgra })).expect("room for it");
    for face in [Face::Held, Face::Strips(Box::new(Face::Held), vec![])] {
        let held = drawn(&mut composer, &Shot::of(face), 0.9);
        let (most, _) = apart(&held.bgra, &running.bgra);
        assert!(most <= 1, "{most}");
    }
}

#[test]
fn a_hand_bends_the_shape_and_no_hand_changes_nothing() {
    let renderer = WallpaperRenderer::shared();
    renderer.prepare_film().expect("the shaders");
    let mut composer = composer();
    let shot = |strength: f32| Shot { bend: Bend { at: [0.5, 0.5], strength }, ..Shot::of(picture("ember-pour")) };
    let still = drawn(&mut composer, &shot(0.0), 0.3);
    common::eventually("a bent picture", || {
        let bent =
            Composer::new(renderer.clone(), Arc::new(common::OnePhoto("none".into()))).compose(&shot(1.0), 0.3, SIZE, 1.0, &Cancel::new());
        apart(&bent.expect("a frame").bgra, &still.bgra).1 > 2.0
    });
    let barely = drawn(&mut composer, &shot(0.001), 0.3);
    assert!(apart(&barely.bgra, &still.bgra).1 < 0.4);
}

#[test]
fn five_strips_cost_about_a_window() {
    let strips: Vec<_> = (0..5)
        .map(|index| Strip {
            recipe: recipe("pilot-light"),
            left: index as f32 / 5.0,
            right: (index + 1) as f32 / 5.0,
            shift: (index as f32 - 2.0) * 0.18,
            comes: 1.0,
            from_above: false,
        })
        .collect();
    let work: f32 = Composer::work(&Shot::of(Face::Strips(Box::new(Face::Black), strips)), 1.6).iter().map(|(_, part)| part).sum();
    assert!((1.0..1.7).contains(&work), "{work}");
}

#[test]
fn a_layer_comes_out_of_the_picture_without_it() {
    let mut composer = composer();
    for name in ["ember-pour", "moondust", "banknote"] {
        let with = |comes: Option<f32>, is_on: bool| {
            let mut recipe = common::starter(name).recipe;
            recipe.layers[0].is_on = is_on;
            if let Some(comes) = comes {
                recipe.layers[0].values.insert("comes".into(), comes);
            }
            Shot::of(Face::Picture(Arc::new(recipe)))
        };
        let (bare, whole) = (drawn(&mut composer, &with(None, false), 0.2), drawn(&mut composer, &with(None, true), 0.2));
        assert!(apart(&drawn(&mut composer, &with(Some(0.0), true), 0.2).bgra, &bare.bgra).1 < 0.1, "{name}");
        assert!(drawn(&mut composer, &with(Some(1.0), true), 0.2).bgra == whole.bgra, "{name}");
        let half = drawn(&mut composer, &with(Some(0.5), true), 0.2);
        assert!(apart(&half.bgra, &bare.bgra).1 > 0.3 && apart(&half.bgra, &whole.bgra).1 > 0.3, "{name}");
    }
}

/// How far the greens of three neighbours are from a straight line, on the mean, between so many half heights around a ring's edge.
fn roughness(frame: &Composed, at: [f32; 2], from: f32, to: f32) -> f32 {
    let (width, height) = (frame.width as f32, frame.height as f32);
    let green = |x: f32, y: f32| f32::from(frame.bgra[(y as usize * frame.width + x as usize) * 4 + 1]);
    let mut all = Vec::new();
    for step in 0..4000 {
        let (angle, far) = (step as f32 * 2.4, from + (to - from) * (step as f32 / 4000.0));
        // Along the edge: a scratch runs across it.
        let place = |by: f32| {
            let angle = angle + by * 2.0 / (height * far);
            (at[0] * width + angle.cos() * far * height / 2.0, at[1] * height + angle.sin() * far * height / 2.0)
        };
        let three = [-1.5, 0.0, 1.5].map(place);
        if three.iter().all(|(x, y)| (1.0..width - 1.0).contains(x) && (1.0..height - 1.0).contains(y)) {
            let [a, b, c] = three.map(|(x, y)| green(x, y));
            all.push((2.0 * b - a - c).abs());
        }
    }
    assert!(all.len() > 500);
    all.iter().sum::<f32>() / all.len() as f32
}

#[test]
fn the_edge_of_a_ring_is_clear_over_a_picture_full_of_grain() {
    let mut composer = composer();
    let mut grainy = (*recipe("rose-metal")).clone();
    grainy.layers = vec![Layer::with(EffectKind::Spray, [("amount", 0.95)])];
    let (grainy, metal) = (Face::Picture(Arc::new(grainy)), picture("jade"));
    let before = drawn(&mut composer, &Shot::of(grainy.clone()), 0.2);
    composer.hold(Some(Still { width: before.width, height: before.height, bgra: &before.bgra })).expect("room for it");
    let (at, done) = ([0.5, 0.5], 0.5);
    let edge = -0.05 + ((1.6_f32 * 1.6 + 1.0).sqrt() + 0.5 + 0.05) * done * done * (3.0 - 2.0 * done);
    let ring =
        |from: &Face, to: &Face| Shot { passage: Some(Passage { to: to.clone(), way: Way::Ring, done, at }), ..Shot::of(from.clone()) };
    for (name, shot, side) in [
        ("coming in", ring(&metal, &grainy), [-0.2, -0.02]),
        ("going out", ring(&grainy, &metal), [0.02, 0.2]),
        ("held", ring(&Face::Held, &metal), [0.02, 0.2]),
    ] {
        let frame = drawn(&mut composer, &shot, 0.2);
        let rough = roughness(&frame, at, edge + side[0], edge + side[1]);
        let bare = roughness(&before, at, edge + side[0], edge + side[1]);
        println!("{name}: {rough} of {bare}");
        assert!(rough < 2.5 && rough < bare / 6.0, "{name}: {rough} of {bare}");
    }
}

struct Album(common::Library);

impl PhotoSource for Album {
    fn file(&self, photo: &PhotoBaseSource) -> Option<PathBuf> {
        let PhotoBaseSource::File(name) = photo else { return None };
        Some(self.0.file(name)).filter(|file| file.exists())
    }
}

fn photo(name: &str) -> Arc<Recipe> {
    Arc::new(Recipe::new(Base::Photo(PhotoBase::file(name)), Palette::RING.colors))
}

/// Strips side by side, each with a photo of its own.
fn album(names: &[&str]) -> Face {
    let count = names.len() as f32;
    let strips = names.iter().enumerate().map(|(i, name)| Strip {
        recipe: photo(name),
        left: i as f32 / count,
        right: (i + 1) as f32 / count,
        shift: 0.0,
        comes: 1.0,
        from_above: true,
    });
    Face::Strips(Box::new(picture("petrol")), strips.collect())
}

#[test]
fn a_strip_whose_photo_is_gone_takes_nothing_else_with_it() {
    let library = common::Library::new();
    // SAFETY: a constant of CoreGraphics.
    let space = unsafe { kCGColorSpaceSRGB };
    ["a.heic", "c.heic"].iter().for_each(|name| common::photo(&library.file(name), "public.heic", 320, 200, space));
    std::fs::write(library.file("broken.heic"), "half a photo").expect("a file");
    let mut composer = Composer::new(WallpaperRenderer::shared(), Arc::new(Album(library)));
    let mut shot = |names: [&str; 3]| drawn(&mut composer, &Shot::of(album(&names)), 0.2).bgra;
    let whole = shot(["a.heic", "c.heic", "a.heic"]);
    for name in ["gone.heic", "broken.heic"] {
        let frame = shot(["a.heic", name, "a.heic"]);
        let differs = |from: usize, to: usize| (from..to).any(|x| frame[x * 4..x * 4 + 4] != whole[x * 4..x * 4 + 4]);
        assert!(!differs(0, 200) && differs(230, 410) && !differs(440, 640), "{name}");
    }
}

#[test]
fn more_photos_than_fit_are_not_read_for_every_frame() {
    let library = common::Library::new();
    let names = ["a.heic", "b.heic", "c.heic"];
    // SAFETY: a constant of CoreGraphics.
    let space = unsafe { kCGColorSpaceSRGB };
    names.iter().for_each(|name| common::photo(&library.file(name), "public.heic", 2400, 1500, space));
    let renderer = Arc::new(WallpaperRenderer::default());
    let mut composer = Composer::new(renderer.clone(), Arc::new(Album(library)));
    let mut held = |hurries| {
        renderer.release_photos();
        composer.hurries = hurries;
        let size = PixelSize::new(1600, 1000);
        composer.compose(&Shot::of(album(&names)), 0.2, size, 1.0, &Cancel::new()).expect("a frame");
        renderer.photos_held()
    };
    assert_eq!((held(false), held(true)), (2, 3));
}

#[test]
fn a_photo_that_is_gone_or_broken_never_ends_the_film() {
    let library = common::Library::new();
    std::fs::write(library.file("broken.heic"), "half a photo").expect("a file");
    let mut composer = Composer::new(WallpaperRenderer::shared(), Arc::new(Album(library)));
    let mut frame = |shot: &Shot| drawn(&mut composer, shot, 0.2).bgra;
    let black = |bgra: &[u8]| bgra.as_chunks::<4>().0.iter().all(|pixel| *pixel == [0x11, 0x10, 0x12, 255]);
    let petrol = frame(&Shot::of(picture("petrol")));
    for name in ["gone.heic", "broken.heic"] {
        assert!(black(&frame(&Shot::of(Face::Picture(photo(name))))), "{name} alone");
        assert!(black(&frame(&Shot::of(album(&[name])))), "{name} in a strip over everything");
        let strip = Strip { recipe: recipe("petrol"), left: 0.0, right: 0.5, shift: 0.0, comes: 1.0, from_above: true };
        let over = frame(&Shot::of(Face::Strips(Box::new(Face::Picture(photo(name))), vec![strip])));
        let half = |bgra: &[u8], from: usize| -> Vec<u8> {
            bgra.chunks(640 * 4).flat_map(|row| row[from * 4..(from + 300) * 4].to_vec()).collect()
        };
        assert!(apart(&half(&over, 0), &half(&petrol, 0)).1 < 0.3 && black(&half(&over, 330)), "{name} under a strip");
        for by in WAYS {
            frame(&way(picture("petrol"), Face::Picture(photo(name)), by, 0.5));
        }
    }
}

/// Nobody waits for the still any more as soon as its first photo is asked for.
struct Impatient(Album, Cancel, AtomicUsize);

impl PhotoSource for Impatient {
    fn file(&self, photo: &PhotoBaseSource) -> Option<PathBuf> {
        self.1.cancel();
        self.2.fetch_add(1, Ordering::Relaxed);
        self.0.file(photo)
    }
}

#[test]
fn small_photos_stay_next_to_the_large_ones_of_a_still_and_it_stops_between_two() {
    let library = common::Library::new();
    let names = ["a.heic", "b.heic", "c.heic", "d.heic", "e.heic"];
    // SAFETY: a constant of CoreGraphics.
    let space = unsafe { kCGColorSpaceSRGB };
    names.iter().for_each(|name| common::photo(&library.file(name), "public.heic", 2400, 1500, space));
    let renderer = Arc::new(WallpaperRenderer::default());
    let mut composer = Composer::new(renderer.clone(), Arc::new(Album(library)));
    let (shot, size) = (Shot::of(album(&names)), PixelSize::new(1600, 1000));
    for hurries in [true, false] {
        composer.hurries = hurries;
        composer.compose(&shot, 0.2, size, 1.0, &Cancel::new()).expect("a frame");
    }
    assert_eq!(renderer.photos_held(), 5 + 2);

    let cancel = Cancel::new();
    let photos = Arc::new(Impatient(Album(common::Library::new()), cancel.clone(), AtomicUsize::new(0)));
    let stopped = Composer::new(renderer, photos.clone()).compose(&shot, 0.2, size, 1.0, &cancel);
    assert_eq!((stopped.err(), photos.2.load(Ordering::Relaxed)), (Some(RenderError::Cancelled), 1));
}

#[test]
fn the_edge_of_a_grainy_strip_lies_between_the_strip_and_what_is_behind_it() {
    let mut composer = composer();
    composer.hold(Some(Still { width: 640, height: 400, bgra: &[255; 640 * 400 * 4] })).expect("room for it");
    for (grain, comes, detail) in [0.2, 0.34, 0.5].into_iter().flat_map(|grain| {
        // It ends on a whole row, and at 200.8 of them.
        [(grain, 0.5, 1.0), (grain, 0.502, 1.0), (grain, 0.5, 0.6), (grain, 0.502, 0.6)]
    }) {
        let recipe = Arc::new((*recipe("sherbet")).clone().with_grain(grain));
        let strip = Strip { recipe, left: 0.0, right: 1.0, shift: 0.0, comes, from_above: true };
        let shot = Shot::of(Face::Strips(Box::new(Face::Held), vec![strip]));
        let frame = composer.compose(&shot, 0.2, SIZE, detail, &Cancel::new()).expect("a frame");
        let rows: Vec<f64> = (194..=206)
            .map(|row| {
                let row = &frame.bgra[row * 640 * 4..(row + 1) * 640 * 4];
                row.iter().map(|part| f64::from(*part)).sum::<f64>() / row.len() as f64
            })
            .collect();
        let is_rising = rows.windows(2).all(|two| two[1] > two[0] - 1.0);
        assert!(is_rising && rows[0] < 240.0 && rows[12] > 254.0, "{grain} {comes} {detail}: {rows:.0?}");
    }
}

/// The colour of one pixel, blue first.
fn pixel(frame: &Composed, x: usize, y: usize) -> [u8; 4] {
    let at = (y * frame.width + x) * 4;
    frame.bgra[at..at + 4].try_into().expect("four bytes")
}

fn plate(color: [u8; 4]) -> Print {
    Print::Plate(Arc::new(Plate::new(64, 40, color.repeat(64 * 40)).expect("a plate")))
}

#[test]
fn a_card_over_everything_is_its_picture() {
    let mut composer = composer();
    let whole = drawn(&mut composer, &Shot::of(picture("jade")), 0.4);
    let card = Card::new(Print::Picture(recipe("jade")), [0.5; 2], [1.62, 1.02]);
    let laid = drawn(&mut composer, &Shot { cards: vec![Card { size: [1.6, 1.0], ..card }], ..Shot::of(picture("petrol")) }, 0.4);
    let inside = |frame: &Composed| (8..392).flat_map(|y| frame.bgra[(y * 640 + 8) * 4..(y * 640 + 632) * 4].to_vec()).collect::<Vec<u8>>();
    let (most, mean) = apart(&inside(&whole), &inside(&laid));
    assert!(most <= 2 && mean < 0.05, "{most} {mean}");
}

#[test]
fn a_bent_card_is_a_piece_of_a_ring() {
    let red = [0, 0, 255, 255];
    // The ring's middle is the window's, its radius 100 pixels, and the card a sixth of it at three o'clock.
    let around = std::f32::consts::TAU * 0.25;
    let size = [0.25 * std::f32::consts::TAU / 6.0, 0.1];
    let card = Card { turn: around, curve: 4.0, ..Card::new(plate(red), [0.5 + 0.25 / 1.6, 0.5], size) };
    let frame = drawn(&mut composer(), &Shot { cards: vec![card], ..Shot::of(Face::Black) }, 0.0);
    let at = |angle: f32, radius: f32| pixel(&frame, (320.0 + radius * angle.cos()) as usize, (200.0 + radius * angle.sin()) as usize);
    for angle in [-0.48, 0.0, 0.48] {
        assert!(at(angle, 84.0) == red && at(angle, 116.0) == red, "{angle}");
        assert!(at(angle, 76.0) != red && at(angle, 124.0) != red, "{angle}");
    }
    assert!(at(0.57, 100.0) != red && at(-0.57, 100.0) != red);
}

#[test]
fn a_running_change_is_also_there_without_its_cards() {
    let mut composer = composer();
    let plain = way(picture("jade"), picture("petrol"), Way::Glass, 0.4);
    let cards = vec![Card::new(plate([9, 9, 9, 255]), [0.5; 2], [0.4, 0.3])];
    let (bare, laid) = (drawn(&mut composer, &plain, 0.1), drawn(&mut composer, &Shot { cards, ..plain.clone() }, 0.1));
    assert!(bare.bare.is_none() && laid.bare.as_ref() == Some(&bare.bgra) && laid.bgra != bare.bgra);
}

#[test]
fn a_plate_that_lies_straight_is_there_pixel_by_pixel_and_its_holes_show_what_is_below() {
    let noise: Vec<u8> =
        (0..640 * 400_u32).flat_map(|at| [(at * 97 % 251) as u8, (at * 31 % 241) as u8, (at % 7) as u8 * 30, 255]).collect();
    let whole = |print: Print| Card::new(print, [0.5; 2], [1.6, 1.0]);
    let fine = Print::Plate(Arc::new(Plate::new(640, 400, noise.clone()).expect("a plate")));
    let half = plate([0, 0, 100, 128]);
    let mut composer = composer();
    let frame = drawn(&mut composer, &Shot { cards: vec![whole(fine.clone())], ..Shot::of(Face::Black) }, 0.0);
    assert!(apart(&frame.bgra, &noise).0 <= 1);
    let frame = drawn(&mut composer, &Shot { cards: vec![whole(plate([200, 0, 0, 255])), whole(half)], ..Shot::of(Face::Black) }, 0.0);
    let [blue, green, red, alpha] = pixel(&frame, 320, 200);
    assert!(blue.abs_diff(100) <= 2 && green == 0 && red.abs_diff(100) <= 2 && alpha == 255, "{blue} {green} {red} {alpha}");
}
