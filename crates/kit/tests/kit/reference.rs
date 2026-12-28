//! Compared with values that were recorded once: what a seed gives, the order of a shuffled collection, inks, and the
//! times of the sun and of intervals. They stay as they are. When a test fails here, libraries people have would look or
//! run differently. Only a new shape, palette or effect changes what a seed gives: see `FRESHCOAT_RECORD_SEEDS` below.

use freshcoat_kit::*;
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde_json::Value;
use std::sync::Once;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reference {
    recipes: Vec<Named>,
    wild: Vec<Named>,
    words: Vec<Named>,
    finishes: Vec<Named>,
    parts: Vec<Recipe>,
    orders: Vec<Vec<String>>,
    inks: Vec<Inked>,
    suns: Vec<Sun>,
    ticks: Vec<Tick>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
    recipe: Recipe,
}

#[derive(Deserialize)]
struct Inked {
    picture: String,
    light: Option<SunLight>,
    linear: Vec<[f32; 4]>,
    lit: Vec<RGB>,
    accent: RGB,
}

#[derive(Deserialize)]
struct Sun {
    place: Place,
    zone: String,
    day: f64,
    sunrise: f64,
    noon: f64,
    sunset: f64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tick {
    zone: String,
    minutes: i64,
    day_start: i64,
    since: f64,
    now: f64,
    count: i64,
    next: f64,
}

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/reference.json");

fn reference() -> Reference {
    static RECORDED: Once = Once::new();
    RECORDED.call_once(|| {
        if std::env::var_os("FRESHCOAT_RECORD_SEEDS").is_some() {
            record();
        }
    });
    json::from_slice(&std::fs::read(FILE).unwrap()).unwrap()
}

/// With one more shape, palette or effect every seed gives other pictures. What somebody kept is stored as a recipe and stays.
/// `FRESHCOAT_RECORD_SEEDS=1` writes down what the seeds give now, and nothing else in the file changes.
fn record() {
    let mut all: Value = serde_json::from_slice(&std::fs::read(FILE).unwrap()).unwrap();
    let value = |recipe: &Recipe| -> Value { serde_json::from_str(&json::to_string(&plain(recipe)).unwrap()).unwrap() };
    let named = |recipe: &Recipe| serde_json::json!({ "name": Shuffler::name(recipe, None), "recipe": value(recipe) });
    let [recipes, wild, words] = shuffled();
    let finish = json::from_slice(all["finishes"][4]["recipe"].to_string().as_bytes()).unwrap();
    let parts = parts([plain(&recipes[0]), plain(&recipes[1]), plain(&recipes[2]), finish]);
    for (key, recipes) in [("recipes", recipes), ("wild", wild), ("words", words)] {
        all[key] = recipes.iter().map(named).collect();
    }
    all["parts"] = parts.iter().map(value).collect();
    std::fs::write(FILE, in_lines(&all)).unwrap();
}

/// One entry to a line, so a diff shows what changed.
fn in_lines(all: &Value) -> String {
    let part = |(key, entries): (&String, &Value)| {
        let entries: Vec<String> = entries.as_array().unwrap().iter().map(Value::to_string).collect();
        format!("\"{key}\":[\n{}\n]", entries.join(",\n"))
    };
    let parts: Vec<String> = all.as_object().unwrap().iter().map(part).collect();
    format!("{{\n{}\n}}\n", parts.join(",\n"))
}

fn shuffled() -> [Vec<Recipe>; 3] {
    let words = ShuffleOptions {
        shape: Some(ShapeKind::Pour),
        colors: Some(Palette::ICE.colors),
        effects: Some(vec![EffectKind::Reeded, EffectKind::Ascii, EffectKind::Streaks]),
        text: ShuffleText::Words("low tide".into()),
        wild: 0.1,
    };
    let wild = ShuffleOptions { wild: 1.0, ..ShuffleOptions::default() };
    [(60, ShuffleOptions::default(), 3), (60, wild, 4), (30, words, 5)]
        .map(|(count, options, seed)| Shuffler::recipes(count, &options, &mut Dice::new(seed)))
}

/// One part of a picture after the other thrown again.
fn parts(starts: [Recipe; 4]) -> Vec<Recipe> {
    let mut dice = Dice::new(7);
    let mut all = Vec::new();
    for mut recipe in starts {
        for _ in 0..6 {
            // All four start from the same recipe, the last one goes on.
            all.push(Shuffler::new_shape(&recipe, &mut dice));
            all.push(Shuffler::new_form(&recipe, &mut dice));
            all.push(Shuffler::new_colors(&recipe, &mut dice));
            recipe = Shuffler::new_effects(&recipe, &mut dice);
            all.push(recipe.clone());
        }
    }
    all
}

/// Without what differs: random layer ids, and the size words were fitted to, which takes the real fonts.
fn plain(recipe: &Recipe) -> Recipe {
    let mut copy = recipe.clone();
    for layer in &mut copy.layers {
        layer.id = Uuid::nil();
        if let Some(text) = &mut layer.text {
            text.size = 0.0;
        }
    }
    copy
}

fn compare(ours: &[Recipe], theirs: &[Named]) {
    assert_eq!(ours.len(), theirs.len());
    for (index, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        assert_eq!(json::to_string(&plain(ours)).unwrap(), json::to_string(&plain(&theirs.recipe)).unwrap(), "{index}");
        assert_eq!(Shuffler::name(ours, None), theirs.name, "{index}");
    }
}

#[test]
fn a_seed_gives_the_same_pictures() {
    let reference = reference();
    let [recipes, wild, words] = shuffled();
    compare(&recipes, &reference.recipes);
    compare(&wild, &reference.wild);
    compare(&words, &reference.words);
}

#[test]
fn a_seed_gives_the_same_finishes_and_parts() {
    let reference = reference();
    let photo = PhotoBase { focus_x: 0.2, zoom: 1.5, ..PhotoBase::file("abc.heic") };
    let finishes = Shuffler::finishes(&photo, Some("Tree"), &mut Dice::new(6));
    assert_eq!(finishes.len(), reference.finishes.len());
    for ((name, recipe), theirs) in finishes.iter().zip(&reference.finishes) {
        assert_eq!((*name, plain(recipe)), (theirs.name.as_str(), plain(&theirs.recipe)));
    }
    let starts = [&reference.recipes[0], &reference.recipes[1], &reference.recipes[2], &reference.finishes[4]];
    let parts = parts(starts.map(|start| start.recipe.clone()));
    assert_eq!(parts.len(), reference.parts.len());
    for (ours, theirs) in parts.iter().zip(&reference.parts) {
        assert_eq!(plain(ours), plain(theirs));
    }
}

#[test]
fn a_random_order_is_the_same() {
    let mut theirs = reference().orders.into_iter();
    for count in [2, 3, 5, 12] {
        let ids: Vec<_> = (0..count).map(|index| format!("p{index}")).collect();
        for round in 0..6 {
            assert_eq!(Some(Schedule::order(&ids, true, round, "starter-glass-works")), theirs.next(), "{count} {round}");
        }
    }
}

/// To the last bit: the renderer's pictures depend on it.
#[test]
fn the_inks_are_the_same() {
    for theirs in reference().inks {
        let picture = Samples::pictures().iter().find(|picture| picture.id == theirs.picture).unwrap();
        let recipe = picture.recipe.lit(theirs.light);
        assert_eq!(Inks::new(&recipe).linear.to_vec(), theirs.linear, "{} {:?}", theirs.picture, theirs.light);
        assert_eq!(recipe.lit_colors().map(|color| color.hex()).to_vec(), theirs.lit.iter().map(RGB::hex).collect::<Vec<_>>());
        assert_eq!(recipe.accent_ink().hex(), theirs.accent.hex());
    }
}

fn date(seconds: f64) -> Date {
    adding(Date::UNIX_EPOCH, seconds)
}

#[test]
fn the_sun_rises_at_the_same_time() {
    for theirs in reference().suns {
        let zone = TimeZone::get(&theirs.zone).unwrap();
        let sun = Schedule::new(theirs.place.clone(), zone).sun(date(theirs.day));
        for (ours, theirs) in [(sun.sunrise, theirs.sunrise), (sun.noon, theirs.noon), (sun.sunset, theirs.sunset)] {
            assert!(seconds_between(date(theirs), ours).abs() < 0.001, "{ours} {theirs}");
        }
    }
}

#[test]
fn intervals_change_at_the_same_time() {
    // In the recorded values the days after 02:30 fell out move as well. `a_day_without_its_hour_moves_no_other_day` says what is right.
    for theirs in reference().ticks {
        let zone = TimeZone::get(&theirs.zone).unwrap();
        let by_the_clock = date(theirs.next).to_zoned_datetime(zone.clone());
        if theirs.minutes >= 1440 && theirs.day_start == 150 && (by_the_clock.hour(), by_the_clock.minute()) != (2, 30) {
            continue;
        }
        let schedule = Schedule::new(Place::new("", 0.0, 0.0), zone);
        let setup = IntervalSetup { minutes: theirs.minutes, random: false, day_start: theirs.day_start };
        let ours = schedule.ticks(&setup, date(theirs.since), date(theirs.now));
        assert_eq!((ours.count, ours.next), (theirs.count, date(theirs.next)), "{theirs:?}");
    }
}
