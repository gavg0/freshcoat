//! How bright a picture is, and which accent fits it.

mod common;

use std::collections::{BTreeMap, HashSet};
use std::fs;

use common::{Library, draw, starter};
use freshcoat_kit::{EffectKind, Layer, Palette, PhotoBase, PixelSize, Recipe, Samples, ShapeKind, Starters, SunLight};
use freshcoat_render::{Cancel, Hues, MacAccent, PictureTone, ToneMeter, WallpaperRenderer};

type Tones = BTreeMap<String, PictureTone>;

fn meter(library: &Library) -> ToneMeter {
    ToneMeter::new(library.0.clone(), library.shelf(), WallpaperRenderer::shared())
}

fn measure(meter: &ToneMeter, recipe: &Recipe) -> PictureTone {
    meter.measure(recipe, &Cancel::new()).expect("a measurement")
}

#[test]
fn pictures_measure_what_they_look_like() {
    let library = Library::new();
    let meter = meter(&library);
    let recipe = |name| starter(name).recipe;
    let measured = [
        (recipe("ember-pour"), 0.31),
        (recipe("lined-drops"), 0.18),
        (recipe("golden-pour"), 0.43),
        (recipe("sky-arch"), 0.74),
        (recipe("night-drops"), 0.30),
        (recipe("slow-halo").lit(Some(SunLight::Night)), 0.22),
        (recipe("quiet-sun"), 0.80),
        (recipe("slow-halo").lit(Some(SunLight::Sunset)), 0.38),
    ];
    for (recipe, expected) in measured {
        let tone = measure(&meter, &recipe);
        assert!((tone.brightness - expected).abs() < 0.01, "{tone:?} instead of {expected}");
        assert!(tone.is_dark() == (expected < PictureTone::LIMIT) && meter.known(&recipe) == Some(tone));
    }
    assert!(!measure(&meter, &recipe("ember-halo")).is_dark());
}

/// Drawn small they are a middling grey, on the desktop they are mostly ground.
#[test]
fn fine_patterns_count_as_they_look_on_the_desktop() {
    let library = Library::new();
    for (shape, palette, effect) in [
        (ShapeKind::Drops, Palette::COBALT, EffectKind::Engraving),
        (ShapeKind::Cloth, Palette::FOIL, EffectKind::Riso),
        (ShapeKind::Sheets, Palette::EMBER, EffectKind::Lines),
    ] {
        let fine = Recipe::shaped(shape, [], palette.colors).with_seed(3.0).with_layers([Layer::new(effect)]).with_grain(0.05);
        let large = draw(&fine, PixelSize::new(3456, 2234), &*library.shelf()).expect("a drawing");
        let real = ToneMeter::brightness(&large).expect("a brightness");
        let tone = measure(&meter(&library), &fine);
        assert!(real < PictureTone::LIMIT && tone.is_dark() && (tone.brightness - real).abs() < 0.06, "{tone:?}, really {real}");
    }
}

#[test]
fn a_measurement_is_shared_through_the_file() {
    let library = Library::new();
    let folder = &library.0;
    let drops = starter("night-drops").recipe;
    let (one, two) = (meter(&library), meter(&library));
    let tone = measure(&one, &drops);
    assert_eq!(two.known(&drops), None);
    one.save();
    assert_eq!(meter(&library).known(&drops), Some(tone));
    // Already open when it was written: a value nobody could measure shows that it was read, not drawn.
    let strange = PictureTone { brightness: 0.123, accent: MacAccent::Green, hues: Some(Hues::from_iter([MacAccent::Green])) };
    folder.write(&Tones::from([(ToneMeter::key(&drops), strange)]), &folder.tones()).expect("a file");
    assert_eq!(measure(&two, &drops), strange);
    // Both keep what the other one wrote.
    measure(&two, &starter("quiet-sun").recipe);
    two.save();
    assert_eq!(folder.read::<Tones>(&folder.tones()).map(|all| all.len()), Some(2));
    // Another seed is another picture.
    let seed = drops.seed + 1.0;
    assert_eq!(meter(&library).known(&drops.with_seed(seed)), None);
}

/// The file of the version before knew only the brightness.
#[test]
fn an_older_file_is_measured_again() {
    let library = Library::new();
    let folder = &library.0;
    let drops = starter("night-drops").recipe;
    folder.write(&BTreeMap::from([(ToneMeter::key(&drops), 0.3)]), &folder.tones()).expect("a file");
    let meter = meter(&library);
    assert_eq!(meter.known(&drops), None);
    let tone = measure(&meter, &drops);
    meter.save();
    assert_eq!(folder.read::<Tones>(&folder.tones()), Some(Tones::from([(ToneMeter::key(&drops), tone)])));
}

/// One without the hues still says how bright a picture is, until it is measured anew.
#[test]
fn hues_are_added_to_an_older_measurement() {
    let library = Library::new();
    let folder = &library.0;
    let drops = starter("night-drops").recipe;
    let key = ToneMeter::key(&drops);
    fs::create_dir_all(folder.tones().parent().expect("a folder")).expect("a folder");
    fs::write(folder.tones(), format!(r#"{{"{key}":{{"brightness":0.3,"accent":4}}}}"#)).expect("a file");
    let meter = meter(&library);
    let old = PictureTone { brightness: 0.3, accent: MacAccent::Blue, hues: None };
    assert_eq!(meter.known(&drops), Some(old));
    let tone = measure(&meter, &drops);
    assert!(tone.hues.is_some_and(|hues| hues.has(tone.accent)), "{tone:?}");
    assert_eq!(meter.known(&drops), Some(tone));
}

#[test]
fn a_picture_has_the_colours_one_would_name() {
    let library = Library::new();
    let meter = meter(&library);
    use MacAccent::*;
    let named: [(&str, &[MacAccent]); 6] = [
        ("Sunset Coat", &[Red, Orange]),
        ("Neon Sign", &[Blue, Purple, Pink]),
        ("Jade", &[Green]),
        ("Lemonade", &[Yellow]),
        ("Linen", &[Graphite]),
        ("Coal", &[Graphite]),
    ];
    for (name, hues) in named {
        let picture = Starters::pictures().iter().find(|picture| picture.name == name).expect("a starter");
        assert_eq!(measure(&meter, &picture.recipe).hues, Some(hues.iter().copied().collect()), "{name}");
    }
}

#[test]
fn a_photo_that_isnt_here_is_asked_for_again() {
    let library = Library::new();
    let meter = meter(&library);
    let photo = Recipe::plain(PhotoBase::file("later.png"));
    assert!(meter.measure(&photo, &Cancel::new()).is_none() && meter.known(&photo).is_none());
    let image = draw(&starter("night-drops").recipe, PixelSize::new(96, 60), &*library.shelf()).expect("a drawing");
    image.write(&library.0.photos().join("later.png"), 1.0).expect("a file");
    assert!(measure(&meter, &photo).is_dark());
}

#[test]
fn a_deleted_library_stays_deleted() {
    let library = Library::new();
    let meter = meter(&library);
    measure(&meter, &starter("night-drops").recipe);
    fs::remove_dir_all(&library.0.root).expect("gone");
    meter.save();
    assert!(!library.0.root.exists());
}

#[test]
fn dark_mode_has_something_to_show() {
    let library = Library::new();
    let meter = meter(&library);
    for batch in Starters::batches() {
        let mut dark = HashSet::new();
        for picture in batch.pictures {
            let tone = measure(&meter, &picture.recipe);
            let is_clear = picture.counts_as_dark.is_some() || (tone.brightness - PictureTone::LIMIT).abs() > 0.015;
            assert!(is_clear, "{} is too close to call: {tone:?}", picture.name);
            if picture.counts_as_dark.unwrap_or(tone.is_dark()) {
                dark.insert(picture.id.clone());
            }
        }
        match batch.collection.name.as_str() {
            "After Closing" | "After Dark" | "Velvet" => assert_eq!(dark.len(), batch.pictures.len()),
            "Daylight" => assert!(dark.is_empty() && !batch.collection.dark_only),
            "Long Day" => {
                let is_dark = |light: &SunLight| batch.collection.sun_slot(*light).is_some_and(|slot| dark.contains(&slot.picture));
                let lights: Vec<SunLight> = SunLight::ALL.into_iter().filter(is_dark).collect();
                assert_eq!(lights, [SunLight::Dawn, SunLight::Sunset, SunLight::Night]);
            }
            // Paper stays paper, and one picture goes through the day by itself.
            "Print Room" => assert!(!batch.collection.dark_only),
            "Paper Weather" => assert_eq!(batch.pictures.len(), 1),
            name => assert!((2..batch.pictures.len()).contains(&dark.len()), "{name} {}", dark.len()),
        }
    }
}

/// What you see decides, not the five colours: Quiet Sun is one red disc on paper, Sheet 12 thin blue lines.
#[test]
fn the_accent_is_what_most_of_the_colour_is_near_to() {
    let library = Library::new();
    for (name, accent) in [
        ("blue-sheets", MacAccent::Blue),
        ("jade", MacAccent::Green),
        ("night-bloom", MacAccent::Purple),
        ("rose-metal", MacAccent::Pink),
        ("quiet-sun", MacAccent::Red),
        ("copper-sheet", MacAccent::Orange),
        ("crocus", MacAccent::Yellow),
        ("sheet-12", MacAccent::Blue),
        ("iris-arch", MacAccent::Purple),
        ("typewriter", MacAccent::Graphite),
        ("mercury", MacAccent::Graphite),
        ("bone-cloth", MacAccent::Graphite),
    ] {
        let picture = Samples::pictures().iter().find(|picture| picture.id.ends_with(name)).expect("a starter");
        let image = draw(&picture.recipe, PixelSize::new(960, 600), &*library.shelf()).expect("a drawing");
        assert_eq!(MacAccent::fitting(&image), accent, "{name}");
    }
}

#[test]
fn a_photo_counts_by_its_own_colours() {
    let library = Library::new();
    let jade = Samples::pictures().iter().find(|picture| picture.name == "Jade").expect("Jade");
    let image = draw(&jade.recipe, PixelSize::new(960, 600), &*library.shelf()).expect("a drawing");
    image.write(&library.0.photos().join("jade.png"), 1.0).expect("a file");
    assert_eq!(measure(&meter(&library), &Recipe::plain(PhotoBase::file("jade.png"))).accent, MacAccent::Green);
}
