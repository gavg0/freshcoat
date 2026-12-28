//! What happens in the library's `Shapes` folder, and what the pictures make of it.

use std::{fs, time::SystemTime};

use freshcoat_kit::{Base, Own, Palette, Picture, PixelSize, Recipe, ShapeKind, WallpaperFolder, values};
use freshcoat_model::{Draft, Unfinished, WallpaperModel};
use freshcoat_render::{Cancel, PhotoSource, Quality, last_name};
use gpui::AsyncApp;

use crate::{desk::*, tests};

tests![
    a_file_is_there_a_moment_after_it_is_saved,
    a_mistake_leaves_the_version_before,
    one_that_is_put_aside_stays_there_until_it_changes,
    a_file_that_goes_leaves_the_picture_as_it_looked,
    a_file_that_goes_right_away_was_seen,
    a_mistake_that_is_gone_isnt_talked_about,
    it_is_there_again_at_the_next_start,
    one_that_is_included_by_now_stays_as_it_is,
    a_new_version_writes_nothing_before_it_is_up,
    what_is_saved_works_and_can_be_taken_back,
    what_doesnt_work_is_never_saved,
    only_plain_files_are_looked_at,
    what_the_folder_does_in_quick_succession,
];

/// One colour of the palette and a little light, so that every version looks its own way.
pub fn plain(name: &str, ink: f32) -> String {
    format!(
        "// shape: {name}\n// slider: Light, 0 to 1, starts at 0.5\nstatic float4 plain(float2 u, constant P &q) {{\n    return float4(pal(q, {ink}) * (0.6 + 0.4 * q.a.x), 1);\n}}\n"
    )
}

pub const BROKEN: &str =
    "// shape: Plain\nstatic float4 plain(float2 u, constant P &q) {\n    float3 colour = pal(q, 0.5);\n    return float4(color, 1);\n}\n";

pub fn desk(cx: AsyncApp) -> Desk {
    let desk = Desk::new(vec![laptop()], false, cx);
    fs::create_dir_all(desk.folder.shapes()).unwrap();
    desk
}

pub fn put(folder: &WallpaperFolder, id: &str, text: &str) {
    fs::write(folder.shape_file(id), text).unwrap();
}

/// As if the watcher had said something.
pub async fn look(desk: &Desk) {
    desk.go(|model, cx| model.look_at_shapes(cx));
    desk.until(WallpaperModel::knows_shapes).await;
}

pub fn with(id: &str) -> Recipe {
    let own = Own::checked(id).unwrap();
    Recipe::new(Base::Shape(ShapeKind::Own(own), values([("light", 0.75)])), Palette::PLUM.colors).with_grain(0.0).with_vignette(0.0)
}

pub fn keep(desk: &Desk, id: &str) -> Picture {
    desk.go(|model, cx| model.keep(&with(id), Some("Mine"), None, cx))
}

/// The colour in the middle.
pub fn middle(desk: &Desk, recipe: &Recipe) -> [u8; 3] {
    let cache = desk.read(|model| model.cache().clone());
    let picture = cache.renderer.image(recipe, PixelSize::new(64, 40), Quality::Full, &*cache.shelf, &Cancel::new()).unwrap();
    let [r, g, b, _] = picture.drawn().unwrap().pixel(32, 20);
    [r, g, b]
}

pub fn is_near(one: [u8; 3], other: [u8; 3]) -> bool {
    one.iter().zip(other).all(|(one, other)| one.abs_diff(other) <= 4)
}

async fn until_kept_last(desk: &Desk, recipe: &Recipe) {
    let (file, index) = (desk.folder.last_drawn(&last_name(recipe)), desk.folder.kept_shapes().join("last.json"));
    let stamp = recipe.stamp().to_string();
    desk.until(|_| file.is_file() && fs::read_to_string(&index).is_ok_and(|text| text.contains(&stamp))).await;
}

async fn a_file_is_there_a_moment_after_it_is_saved(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    put(&desk.folder, "plain-a", &plain("Plain", 0.0));
    look(&desk).await;
    let own = Own::checked("plain-a").unwrap();
    assert!(own.is_here() && ShapeKind::all().contains(&ShapeKind::Own(own)));
    assert_eq!(desk.notice().as_deref(), Some("Plain is there now, in the Studio and in Shuffle"));

    let mine = keep(&desk, "plain-a");
    desk.until_measured().await;
    let changes = (desk.driver.changes.get(), desk.read(WallpaperModel::shape_changes));
    let (stamp, before) = (mine.recipe.stamp(), middle(&desk, &mine.recipe));
    put(&desk.folder, "plain-a", &plain("Plain", 1.0));
    look(&desk).await;
    assert!(mine.recipe.stamp() != stamp && !is_near(middle(&desk, &mine.recipe), before), "the picture looks as before");
    assert!(desk.driver.changes.get() > changes.0 && desk.read(WallpaperModel::shape_changes) > changes.1, "nobody draws it again");
    desk.until_measured().await;
}

async fn a_mistake_leaves_the_version_before(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    put(&desk.folder, "plain-b", &plain("Plain", 0.0));
    look(&desk).await;
    let mine = keep(&desk, "plain-b");
    let (stamp, before) = (mine.recipe.stamp(), middle(&desk, &mine.recipe));
    put(&desk.folder, "plain-b", BROKEN);
    look(&desk).await;
    let notice = desk.notice().unwrap();
    assert!(notice.starts_with("plain-b.metal: Line 4: ") && notice.ends_with(" The version before stays."), "{notice}");
    assert_eq!(desk.read(|model| model.shape_mistakes()["plain-b"][0].line), Some(4));
    assert_eq!((mine.recipe.stamp(), middle(&desk, &mine.recipe)), (stamp, before));
    // The next start has the version that worked, too, and still knows what is wrong.
    let next = Desk::fresh(vec![laptop()], desk.folder.clone(), desk.cx.clone());
    next.go(|model, cx| model.start(cx));
    next.until(WallpaperModel::knows_shapes).await;
    assert_eq!(middle(&next, &mine.recipe), before);
    assert!(next.read(|model| model.shape_mistakes().contains_key("plain-b")));
    assert_eq!(next.notice(), None, "nobody did anything just now");

    put(&desk.folder, "plain-b", &plain("Plain", 1.0));
    look(&desk).await;
    assert_eq!(desk.notice().as_deref(), Some("Plain works again"));
    assert!(desk.read(|model| model.shape_mistakes().is_empty()));
}

/// The drawing puts one aside that takes the graphics chip too long. The next start knows it, too.
async fn one_that_is_put_aside_stays_there_until_it_changes(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    put(&desk.folder, "plain-r", &plain("Restless", 0.0));
    look(&desk).await;
    let mine = keep(&desk, "plain-r");
    until_kept_last(&desk, &mine.recipe).await;
    let (own, before) = (Own::checked("plain-r").unwrap(), middle(&desk, &mine.recipe));
    own.rest(own.stamp() + 1);
    assert!(own.is_here(), "it is another version by now");
    own.rest(own.stamp());
    desk.until(|model| model.shape_mistakes().contains_key("plain-r")).await;
    let notice = desk.notice().unwrap();
    assert!(notice.starts_with("plain-r.metal: ") && notice.contains("too long") && !notice.contains("stays"), "{notice}");
    assert!(!own.is_here() && is_near(middle(&desk, &mine.recipe), before), "the picture stays as it looked");
    let words = desk.read(|model| model.lack(&mine.recipe)).unwrap().words();
    assert_eq!(words, "The file of Restless has to be changed before it can be used");

    let next = Desk::fresh(vec![laptop()], desk.folder.clone(), desk.cx.clone());
    next.go(|model, cx| model.start(cx));
    next.until(WallpaperModel::knows_shapes).await;
    assert!(!own.is_here() && next.read(|model| model.shape_mistakes().contains_key("plain-r")));
    assert_eq!(next.notice(), None);
    assert!(is_near(middle(&next, &mine.recipe), before));

    put(&desk.folder, "plain-r", &plain("Restless", 1.0));
    look(&next).await;
    assert!(own.is_here() && next.read(|model| model.shape_mistakes().is_empty()));
    assert!(!is_near(middle(&next, &mine.recipe), before));
}

async fn a_file_that_goes_leaves_the_picture_as_it_looked(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    let text = plain("Plain", 0.0);
    put(&desk.folder, "plain-c", &text);
    look(&desk).await;
    let mine = keep(&desk, "plain-c");
    let before = middle(&desk, &mine.recipe);
    until_kept_last(&desk, &mine.recipe).await;
    let written = fs::read(desk.folder.picture_file(&mine.id)).unwrap();

    fs::remove_file(desk.folder.shape_file("plain-c")).unwrap();
    look(&desk).await;
    assert_eq!(mine.recipe.missing().map(Own::title), Some("Plain"));
    assert_eq!(desk.notice().as_deref(), Some("Plain is gone from the Shapes folder. 1 picture stays as it looked last"));
    assert!(is_near(middle(&desk, &mine.recipe), before));
    assert_eq!(fs::read(desk.folder.picture_file(&mine.id)).unwrap(), written, "the recipe was touched");
    put(&desk.folder, "plain-c", &text);
    look(&desk).await;
    assert_eq!((desk.notice().as_deref(), mine.recipe.missing()), (Some("Plain is back"), None));
    fs::remove_file(desk.folder.shape_file("plain-c")).unwrap();
    look(&desk).await;
    // Not known at all in the next process, but the picture is there.
    let cache = desk.read(|model| model.cache().clone());
    assert!(cache.shelf.last(&mine.recipe).is_some());

    desk.undo();
    assert_eq!(fs::read_to_string(desk.folder.shape_file("plain-c")).unwrap(), text);
    assert!(mine.recipe.missing().is_none() && is_near(middle(&desk, &mine.recipe), before));
}

/// Faster than anybody had time to draw it in peace, and with a picture that is only in the Studio.
async fn a_file_that_goes_right_away_was_seen(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    put(&desk.folder, "plain-h", &plain("Plain", 0.0));
    look(&desk).await;
    let mine = keep(&desk, "plain-h");
    let studio = with("plain-h").with_seed(7.0);
    let draft = Draft::new(studio.clone(), "Mine");
    desk.go(|model, cx| model.set_unfinished(Some(Unfinished { draft, photo_name: None }), cx));
    let before = middle(&desk, &mine.recipe);
    fs::remove_file(desk.folder.shape_file("plain-h")).unwrap();
    look(&desk).await;
    for recipe in [&mine.recipe, &studio] {
        assert!(desk.read(|model| model.lack(recipe)).is_some_and(|lack| lack.is_drawn));
        assert!(is_near(middle(&desk, recipe), before));
    }
}

async fn a_mistake_that_is_gone_isnt_talked_about(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    put(&desk.folder, "plain-i", BROKEN);
    look(&desk).await;
    assert!(desk.notice().is_some_and(|text| text.starts_with("plain-i.metal: Line 4")));
    fs::remove_file(desk.folder.shape_file("plain-i")).unwrap();
    look(&desk).await;
    assert_eq!((desk.notice(), desk.read(|model| model.shape_mistakes().len())), (None, 0));
}

async fn it_is_there_again_at_the_next_start(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    put(&desk.folder, "plain-d", &plain("Plain", 0.0));
    look(&desk).await;
    let own = Own::checked("plain-d").unwrap();
    own.take_away();
    let next = Desk::fresh(vec![laptop()], desk.folder.clone(), desk.cx.clone());
    next.go(|model, cx| model.start(cx));
    assert!(own.is_here(), "the first picture waits for the compiler");
    next.until(WallpaperModel::knows_shapes).await;
    assert_eq!(next.notice(), None);
}

/// Pleats was a file before it came with Freshcoat. A library from that time opens with everything in its place.
async fn one_that_is_included_by_now_stays_as_it_is(cx: AsyncApp) {
    let before = desk(cx);
    let text = include_str!("../../../render/tests/data/pleats.metal");
    put(&before.folder, "pleats", text);
    let own = Own::checked("pleats").unwrap();
    let file = values([("ribs", 9.0), ("turn", -40.0)]);
    let recipe = |shape| Recipe::new(Base::Shape(shape, file.clone()), Palette::EMBER.colors).with_seed(4.0).with_grain(0.0);
    let picture = Picture::new("Folds", recipe(ShapeKind::Own(own)));
    before.folder.save_picture(&picture).unwrap();
    let written = fs::read(before.folder.picture_file(&picture.id)).unwrap();

    let next = Desk::fresh(vec![laptop()], before.folder.clone(), before.cx.clone());
    next.go(|model, cx| model.start(cx));
    next.until(WallpaperModel::knows_shapes).await;
    let mine = next.read(|model| model.picture(&picture.id).cloned()).unwrap();
    assert_eq!((mine.recipe.shape(), mine.recipe.missing()), (Some(ShapeKind::Own(own)), None));
    assert!(is_near(middle(&next, &mine.recipe), middle(&next, &recipe(ShapeKind::Pleats))));
    assert!(next.read(|model| model.shape_mistakes().is_empty() && model.lack(&mine.recipe).is_none()));
    assert_eq!(ShapeKind::all().iter().filter(|kind| kind.title() == "Pleats").count(), 1);
    assert_eq!(fs::read(next.folder.picture_file(&picture.id)).unwrap(), written, "the recipe was touched");
    assert_eq!(fs::read_to_string(next.folder.shape_file("pleats")).unwrap(), text);

    // Without the file it looks as it did last, like any other.
    until_kept_last(&next, &mine.recipe).await;
    let seen = middle(&next, &mine.recipe);
    fs::remove_file(next.folder.shape_file("pleats")).unwrap();
    look(&next).await;
    assert!(mine.recipe.missing() == Some(own) && is_near(middle(&next, &mine.recipe), seen));
}

async fn a_new_version_writes_nothing_before_it_is_up(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    put(&desk.folder, "plain-e", &plain("Plain", 0.0));
    let new = Desk::fresh(vec![laptop()], desk.folder.clone(), desk.cx.clone());
    fs::remove_dir_all(desk.folder.kept_shapes()).ok();
    new.go(|model, cx| {
        model.begin_trial();
        model.start(cx);
        model.look_at_shapes(cx);
    });
    new.wait(400).await;
    assert!(!desk.folder.kept_shapes().exists());
    new.go(|model, cx| model.end_trial(cx));
    new.until(WallpaperModel::knows_shapes).await;
    assert!(Own::checked("plain-e").unwrap().is_here() && desk.folder.kept_shape("plain-e").is_some());
}

async fn what_is_saved_works_and_can_be_taken_back(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    let (one, two) = (plain("Slow Tar", 0.0), plain("Slow Tar", 1.0));
    let (own, tried) = desk.go(|model, cx| model.save_shape(None, one.clone(), cx)).await;
    assert!(tried.works(), "{:?}", tried.mistakes);
    let own = own.unwrap();
    assert_eq!((own.id(), own.title()), ("slow-tar", "Slow Tar"));
    assert_eq!(desk.read(|model| model.undo_title()).as_deref(), Some("Add Slow Tar"));
    let mine = keep(&desk, own.id());
    let before = middle(&desk, &mine.recipe);

    desk.go(|model, cx| model.save_shape(Some("slow-tar".into()), two.clone(), cx)).await.0.unwrap();
    assert!(!is_near(middle(&desk, &mine.recipe), before));
    assert_eq!(desk.read(|model| model.undo_title()).as_deref(), Some("Change Slow Tar"));
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert_eq!(desk.read(|model| model.shape_text("slow-tar")), Some(one.clone()));
    assert_eq!(middle(&desk, &mine.recipe), before);
    assert!(desk.go(|model, cx| model.redo(cx)));
    assert_eq!(desk.read(|model| model.shape_text("slow-tar")), Some(two));

    // All the way back: the picture, then the file. And forward again.
    desk.go(|model, cx| (0..3).for_each(|_| assert!(model.undo(cx))));
    assert!(!own.is_here() && !desk.folder.shape_file("slow-tar").exists());
    desk.go(|model, cx| (0..3).for_each(|_| assert!(model.redo(cx))));
    assert!(own.is_here() && desk.read(|model| model.picture(&mine.id).is_some()));

    // Another one with the same title doesn't take its place.
    let other = desk.go(|model, cx| model.save_shape(None, one, cx)).await.0.unwrap();
    assert_eq!(other.id(), "slow-tar-2");
}

async fn what_doesnt_work_is_never_saved(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    let endless = "// shape: Plain\nstatic float4 plain(float2 u, constant P &q) {\n    float x = 0;\n    while (true) { x += sin(x + u.x); if (x > 1e9) break; }\n    return float4(pal(q, x), 1);\n}\n";
    for text in [BROKEN, endless, "", "#include <metal_stdlib>\n", "\0\0"] {
        let (own, tried) = desk.go(|model, cx| model.save_shape(Some("plain-f".into()), text.into(), cx)).await;
        assert!(own.is_none() && !tried.works() && !tried.mistakes.is_empty(), "{text:?}");
    }
    for id in ["../plain", "a/b", "", ".hidden", "Pour!"] {
        let (own, tried) = desk.go(|model, cx| model.save_shape(Some(id.into()), plain("Plain", 0.0), cx)).await;
        assert!(own.is_none() && !tried.works(), "{id:?} is no name");
    }
    assert_eq!(fs::read_dir(desk.folder.shapes()).unwrap().flatten().filter(|entry| entry.path().is_file()).count(), 0);
    assert_eq!(desk.read(|model| model.undo_title()), None);
}

async fn only_plain_files_are_looked_at(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    let folder = desk.folder.shapes();
    let secret = desk.folder.root.join("secret.txt");
    fs::write(&secret, plain("Secret", 0.0)).unwrap();
    std::os::unix::fs::symlink(&secret, folder.join("linked.metal")).unwrap();
    std::os::unix::fs::symlink("/dev/zero", folder.join("endless.metal")).unwrap();
    fs::create_dir(folder.join("folder.metal")).unwrap();
    fs::write(folder.join("large.metal"), vec![b' '; 70_000]).unwrap();
    fs::write(folder.join("what: this.metal"), plain("Plain", 0.0)).unwrap();
    look(&desk).await;
    let mistakes = desk.read(|model| model.shape_mistakes().clone());
    for id in ["linked", "endless", "folder", "large"] {
        assert!(mistakes.contains_key(id) && !Own::checked(id).unwrap().is_here(), "{id}: {mistakes:?}");
    }
    assert!(mistakes.contains_key("what: this"), "{mistakes:?}");
}

/// Editors write twice, sync services write the old one once more.
async fn what_the_folder_does_in_quick_succession(cx: AsyncApp) {
    let desk = desk(cx);
    desk.until(WallpaperModel::knows_shapes).await;
    for turn in 0..12 {
        let text = if turn % 3 == 1 { BROKEN.to_owned() } else { plain("Plain", turn as f32 / 11.0) };
        put(&desk.folder, "plain-g", &text);
        desk.go(|model, cx| model.look_at_shapes(cx));
        desk.wait(turn * 7).await;
    }
    desk.until(WallpaperModel::knows_shapes).await;
    let own = Own::checked("plain-g").unwrap();
    assert_eq!(own.file().unwrap().text, plain("Plain", 1.0));
    assert!(desk.read(|model| model.shape_mistakes().is_empty()));
    let old = SystemTime::now() - std::time::Duration::from_secs(1);
    assert!(desk.folder.shape_file("plain-g").metadata().unwrap().modified().unwrap() > old);
}
