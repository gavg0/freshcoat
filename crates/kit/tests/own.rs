//! Shapes and effects from files. In a process of their own: what is registered is there for every other test beside it.

use freshcoat_kit::{
    Base, Dice, EffectKind, Layer, Own, OwnFile, Palette, Recipe, ShapeKind, ShuffleOptions, Shuffler, Tray, WallpaperFolder, json,
    own::KeptShape, values,
};

const RAIN: &str = "// shape: Night Rain\n// slider: Length, 0.2 to 1.6, starts at 0.9, percent\n// colours: ring\n// ground: light\nstatic float4 rain(float2 u, constant P &q) { return float4(pal(q, u.x * q.a.x), 1); }\n";
const GLASS: &str = "// effect: Wet Glass\n// slider: Amount, 0 to 1\n// tray: bend\nstatic float3 wet(float3 c, float2 uv, float2 p, uint2 px, texture2d<float> s, constant P &q) { return c * q.a.x; }\n";

fn put(id: &str, text: &str) -> Own {
    Own::put(OwnFile::read(id, text).expect("a shape file"))
}

fn picture(rain: Own, glass: Own) -> Recipe {
    let base = Base::Shape(ShapeKind::Own(rain), values([("length", 1.25)]));
    let layers = [Layer::with(EffectKind::Reeded, [("count", 9.0)]), Layer::with(EffectKind::Own(glass), [("amount", 0.25)])];
    Recipe::new(base, Palette::PLUM.colors).with_seed(7.5).with_layers(layers)
}

#[test]
fn one_from_a_file_is_like_an_included_one() {
    let (rain, glass) = (put("like-rain", RAIN), put("like-glass", GLASS));
    let (shape, effect) = (ShapeKind::Own(rain), EffectKind::Own(glass));
    assert!(ShapeKind::all().contains(&shape) && !ShapeKind::all().contains(&ShapeKind::Own(glass)));
    assert!(EffectKind::all().contains(&effect) && Tray::Bend.effects().contains(&effect));
    assert_eq!((shape.title(), shape.raw_value(), shape.params()[0].id), ("Night Rain", "own:like-rain", "length"));
    assert_eq!((shape.palettes(), shape.is_on_light_ground()), (vec![Palette::RING], true));
    assert_eq!(
        (ShapeKind::named("own:like-rain"), ShapeKind::named("pour"), ShapeKind::named("nothing")),
        (Some(shape), Some(ShapeKind::Pour), None)
    );
    let options = ShuffleOptions { shape: Some(shape), ..Default::default() };
    let made = Shuffler::recipe(&options, &mut Dice::new(3));
    assert_eq!(made.shape(), Some(shape));
    assert!(matches!(&made.base, Base::Shape(_, values) if values.contains_key("length")));
    let any = Shuffler::recipes(400, &ShuffleOptions::default(), &mut Dice::new(3));
    assert!(any.iter().any(|recipe| recipe.shape() == Some(shape)), "Shuffle never picks it");
}

/// Whoever had the file before keeps it. In a list there is one of them.
#[test]
fn a_file_that_became_an_included_shape_is_there_once() {
    let text = include_str!("../../render/tests/data/pleats.metal");
    let own = put("my-pleats", text);
    let file = own.file().expect("it");
    assert_eq!((own.title(), own.came_in(), own.is_here()), ("Pleats", Some(ShapeKind::Pleats), true));
    assert_eq!((file.params, file.palettes.clone()), (ShapeKind::Pleats.params(), ShapeKind::Pleats.palettes()));
    let named = || ShapeKind::all().into_iter().filter(|kind| kind.title().starts_with("Pleats")).collect::<Vec<_>>();
    assert_eq!(named(), [ShapeKind::Pleats]);
    assert_eq!((ShapeKind::Own(own).as_listed(), ShapeKind::Pour.as_listed()), (ShapeKind::Pleats, ShapeKind::Pour));
    assert_eq!(ShapeKind::named("own:my-pleats"), Some(ShapeKind::Own(own)), "its pictures say that");

    put("my-pleats", &text.replace("bend * 2.6", "bend * 1.6"));
    assert_eq!((own.title(), own.came_in()), ("Pleats 2", None), "it is one of its own now");
    assert_eq!(named(), [ShapeKind::Pleats, ShapeKind::Own(own)]);
    own.take_away();
    // A later version can have one with a name that somebody's file has by then.
    assert_eq!(OwnFile::read("rain", &RAIN.replace("Night Rain", "pour")).expect("a shape file").title, "pour 2");
}

#[test]
fn a_picture_keeps_what_it_is_made_of() {
    let recipe = picture(put("keep-rain", RAIN), put("keep-glass", GLASS));
    let text = json::to_vec(&recipe).expect("json");
    assert_eq!(json::from_slice::<Recipe>(&text).expect("a recipe"), recipe);
    let value: serde_json::Value = serde_json::from_slice(&text).expect("json");
    // What an older Freshcoat shows in the meantime.
    assert_eq!(value["shape"], "pour");
    assert_eq!(value["layers"][0]["kind"], "ownShape");
    assert_eq!(value["layers"][0]["title"], "Night Rain");
    assert_eq!((&value["layers"][2]["kind"], &value["layers"][2]["title"]), (&"own:keep-glass".into(), &"Wet Glass".into()));
}

#[test]
fn a_picture_without_its_file_loses_nothing() {
    let (rain, glass) = (put("gone-rain", RAIN), put("gone-glass", GLASS));
    let recipe = picture(rain, glass);
    let text = json::to_vec(&recipe).expect("json");
    assert_eq!(recipe.missing(), None);
    assert!(rain.take_away() && glass.take_away());
    let again: Recipe = json::from_slice(&text).expect("a recipe");
    assert_eq!((&again, again.missing()), (&recipe, Some(rain)));
    assert_eq!((rain.title(), glass.title()), ("Night Rain", "Wet Glass"));
    assert_eq!(json::to_vec(&again).expect("json"), text);
    put("gone-rain", RAIN);
    assert_eq!(again.missing(), Some(glass));
    let mut hidden = again.clone();
    hidden.layers[1].is_on = false;
    assert_eq!(hidden.missing(), None, "a hidden layer isn't drawn");
}

/// The name comes from the picture when the file was never here.
#[test]
fn a_picture_from_elsewhere_names_what_is_missing() {
    let text = r#"{"shape":"pour","seed":1,"colors":["000000"],"layers":[{"kind":"ownShape","shape":"never","title":"Never Seen","over":"pour","values":{"a":1}},{"kind":"fromTheFuture","x":1}],"grain":0,"vignette":0}"#;
    let recipe: Recipe = json::from_slice(text.as_bytes()).expect("a recipe");
    assert_eq!(recipe.missing().map(Own::title), Some("Never Seen"));
    let back: serde_json::Value = serde_json::from_slice(&json::to_vec(&recipe).expect("json")).expect("json");
    assert_eq!(back["layers"][0]["values"]["a"], 1.0);
    assert_eq!(back["layers"][1]["kind"], "fromTheFuture");
}

#[test]
fn another_shape_chosen_in_an_older_version_counts() {
    let text = |shape: &str| {
        format!(
            r#"{{"shape":"{shape}","values":{{"scale":0.7}},"seed":1,"colors":["000000"],"layers":[{{"kind":"fromTheFuture"}},{{"kind":"ownShape","shape":"other","over":"pour"}}],"grain":0,"vignette":0}}"#
        )
    };
    let read = |shape: &str| json::from_slice::<Recipe>(text(shape).as_bytes()).expect("a recipe");
    assert_eq!(read("pour").shape().map(ShapeKind::raw_value), Some("own:other"));
    let cloth = read("cloth");
    assert_eq!((cloth.shape(), cloth.unread.len()), (Some(ShapeKind::Cloth), 1));
}

/// A name from a document names a file in `Shapes` and nothing else.
#[test]
fn a_bad_name_is_no_shape() {
    for name in ["../../x", "a/b", ".x", ""] {
        assert_eq!(ShapeKind::named(&format!("own:{name}")), None);
        let text = format!(
            r#"{{"shape":"pour","seed":1,"colors":["000000"],"layers":[{{"kind":"ownShape","shape":"{name}","over":"pour"}}],"grain":0,"vignette":0}}"#
        );
        let recipe: Recipe = json::from_slice(text.as_bytes()).expect("a recipe");
        assert_eq!((recipe.shape(), recipe.unread.len()), (Some(ShapeKind::Pour), 1), "{name}");
    }
}

/// `own-by-older.json` was written by the version before files (1724d5a): it read `own-for-older.json`, gave every picture other
/// colours and saved it again. That version comes back when an update fails.
#[test]
fn an_older_freshcoat_loses_nothing() {
    let read = |name: &str| std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).expect(name);
    let before: Vec<Recipe> = json::from_slice(&read("own-for-older.json")).expect("what went in");
    let after: Vec<Recipe> = json::from_slice(&read("own-by-older.json")).expect("what came out");
    assert_eq!(before.len(), 3);
    assert_eq!(before[0].shape().map(ShapeKind::raw_value), Some("own:night-rain"));
    for (before, after) in before.iter().zip(&after) {
        assert_eq!(&Recipe { colors: before.colors, ..after.clone() }, before);
        assert_ne!(after.colors, before.colors);
    }
}

fn library(name: &str) -> WallpaperFolder {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/lab/kit").join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join("Shapes")).expect("a folder");
    WallpaperFolder::new(root)
}

#[test]
fn only_plain_files_of_a_sensible_size_are_read() {
    let folder = library("shapes");
    let file = |name: &str| folder.shapes().join(name);
    folder.save_shape("rain", RAIN).expect("a file");
    std::fs::write(file("notes.txt"), RAIN).expect("a file");
    std::fs::write(file(".hidden.metal"), RAIN).expect("a file");
    std::fs::write(file("large.metal"), vec![b' '; OwnFile::MOST_BYTES + 1]).expect("a file");
    std::fs::write(file("bytes.metal"), [0xff, 0xfe, 0]).expect("a file");
    std::fs::create_dir(file("folder.metal")).expect("a folder");
    std::os::unix::fs::symlink("/dev/zero", file("zero.metal")).expect("a link");
    let made = std::process::Command::new("/usr/bin/mkfifo").arg(file("pipe.metal")).status().expect("mkfifo");
    assert!(made.success());
    let files = folder.shape_files();
    let good: Vec<_> = files.iter().filter(|file| file.text.is_ok()).map(|file| file.id.as_str()).collect();
    assert_eq!((good, files.len()), (vec!["rain"], 6));
    for name in ["../up", "a/b", "", ".kept", "a:b"] {
        assert!(folder.save_shape(name, RAIN).is_err() && folder.kept_shape(name).is_none(), "{name}");
    }
    let _ = std::fs::remove_dir_all(&folder.root);
}

#[test]
fn what_worked_last_is_there_from_the_start() {
    let folder = library("kept");
    for id in ["here", "gone", "old"] {
        folder.save_shape(id, RAIN).expect("a file");
        let file = OwnFile { limit: 40_000, weight: 2.5, ..OwnFile::read(id, RAIN).expect("a shape file") };
        folder.keep_shape(id, &KeptShape::of(&file)).expect("a file");
    }
    // Broken since: the version before counts until somebody has looked at it.
    folder.save_shape("here", "nonsense").expect("a file");
    folder.remove_shape("gone").expect("gone");
    let kept = folder.kept_shapes().join("old.json");
    let text =
        std::fs::read_to_string(&kept).expect("text").replace("\"trial\":1", "\"trial\":0").replace("\"trial\" : 1", "\"trial\" : 0");
    std::fs::write(&kept, text).expect("a file");
    let (here, gone) = folder.kept_shapes_here();
    assert_eq!(here.iter().map(|file| (file.own.id(), file.limit, file.weight)).collect::<Vec<_>>(), [("here", 40_000, 2.5)]);
    assert_eq!(gone.iter().map(|(own, _)| own.id()).collect::<Vec<_>>(), ["gone"]);
    assert_eq!(
        (folder.free_shape_id("Here"), folder.free_shape_id("Gone"), folder.free_shape_id("New One")),
        ("here-2".into(), "gone-2".into(), "new-one".into())
    );
    let _ = std::fs::remove_dir_all(&folder.root);
}
