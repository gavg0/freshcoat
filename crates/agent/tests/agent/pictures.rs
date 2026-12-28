//! Pictures and collections an agent makes, and how all of it is taken back.

use std::time::Duration;

use freshcoat_kit::{Mode, Picture, ShapeKind, Showing, Tray};
use freshcoat_model::{WallpaperModel, fixtures::photo_file};
use gpui::AsyncApp;
use serde_json::{Value, json};

use crate::{
    client::{Client, Room},
    desk::{BLUE, GLASS, GOLDEN},
    tests,
};

tests![
    from_nothing_to_the_desktop_and_back,
    a_new_name_makes_the_collection_too,
    what_a_hand_does_in_between_is_a_step_of_its_own,
    everything_there_is_is_named,
    a_preview_changes_nothing,
    what_is_written_can_be_read_back,
    mistakes_say_what_to_do,
    one_wrong_picture_and_none_is_saved,
    too_many_and_too_long,
    a_collection_and_its_rhythm,
    only_put_away,
    own_photos_stay_here,
    two_agents_make_one_step,
];

fn nine() -> Value {
    let shapes = ["pour", "sheets", "cloth"];
    let one = |at: usize| json!({ "name": format!("Night {at}"), "shape": shapes[at % 3], "colours": "ember", "seed": at });
    (0..9).map(one).collect()
}

/// What could be lost or left over.
pub fn seen(model: &WallpaperModel) -> (Vec<String>, Vec<String>, Vec<Picture>, String) {
    let there = model.pictures().values().filter(|own| own.deleted_at.is_none());
    let mut pictures: Vec<_> = there.map(|own| Picture { updated_at: own.created_at, ..own.clone() }).collect();
    pictures.sort_by(|a, b| a.id.cmp(&b.id));
    let names = |own: &freshcoat_kit::WallpaperCollection| format!("{} {:?} {:?}", own.name, own.pictures, own.mode);
    let collections = model.collections().iter().map(names).collect();
    let state = format!("{:?} {:?}", model.state().shared, model.state().displays);
    (pictures.iter().map(|own| own.id.clone()).collect(), collections, pictures, state)
}

async fn from_nothing_to_the_desktop_and_back(cx: AsyncApp) {
    let room = Room::new(&cx);
    let before = room.desk.read(seen);
    let mut agent = Client::new(&room).await;
    let drawn = agent.call("draw", json!({ "pictures": nine() })).await.fine().says(&["1 Night 0", "9 Night 8", "Nothing is saved"]);
    assert!(drawn.pictures.len() == 1 && drawn.pictures[0].len() < 1_000_000);
    let ids = agent.call("save_pictures", json!({ "pictures": nine() })).await.fine().ids();
    assert_eq!(ids.len(), 9);
    assert_eq!(room.desk.notice().as_deref(), Some("Claude Code made 9 pictures"));
    let made = agent.call("save_collection", json!({ "name": "Night Rain", "pictures": ids, "rhythm": { "minutes": 30 } })).await.fine();
    let collection = made.ids()[0].clone();
    assert_eq!(room.desk.notice().as_deref(), Some("Claude Code made 9 pictures and the collection Night Rain"));
    assert_eq!(room.last().as_deref(), Some("Claude Code: Made 9 pictures and the collection Night Rain"));
    agent.call("put_on_desktop", json!({ "id": collection })).await.fine();
    room.desk.read(|model| {
        assert_eq!(model.state().shared.as_ref().unwrap().showing, Showing::Collection(collection.clone()));
        assert_eq!(model.collection(&collection).unwrap().pictures, ids);
        assert_eq!(model.undo_title().unwrap(), "What Claude Code Did");
    });
    let notice = room.desk.notice().unwrap();
    assert_eq!(notice, "Claude Code made 9 pictures and the collection Night Rain and put it on the desktop");
    assert!(room.desk.has_way_back());
    room.desk.undo();
    assert_eq!(room.desk.read(seen), before);
    assert_eq!(room.desk.read(|model| model.recently_deleted().len()), 0, "what was never there isn't deleted either");
    // It hears about it, too.
    agent.call("draw", json!({ "pictures": [ids[0]] })).await.says(&["the person took it back"]);
    assert!(room.desk.go(|model, cx| model.redo(cx)));
    assert_eq!(room.desk.read(|model| model.collection(&collection).unwrap().pictures.clone()), ids);
}

async fn a_new_name_makes_the_collection_too(cx: AsyncApp) {
    let room = Room::new(&cx);
    let count = room.desk.read(|model| model.collections().len());
    let mut agent = Client::new(&room).await;
    let mut save = async |pictures: Value, to: &str| agent.call("save_pictures", json!({ "pictures": pictures, "collection": to })).await;
    save(nine(), "Night Rain").await.fine().says(&["new collection \"Night Rain\"", "9 pictures"]);
    assert_eq!(room.desk.notice().as_deref(), Some("Claude Code made 9 pictures and the collection Night Rain"));
    save(json!([{ "shape": "pour", "colours": "ember", "seed": 77 }]), "night rain").await.fine().says(&["10 pictures"]);
    assert_eq!(room.desk.read(|model| model.collections().len()), count + 1);
    // What can only be an id is a mistake.
    save(nine(), "00000000-0000-4000-8000-000000000000").await.says(&["There is no collection"]);
    save(nine(), "starter-nothing").await.says(&["There is no collection"]);
    room.desk.undo();
    assert_eq!(room.desk.read(|model| model.collections().len()), count, "all of it is one step");
}

async fn what_a_hand_does_in_between_is_a_step_of_its_own(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    agent.call("save_pictures", json!({ "pictures": [{ "shape": "pour", "name": "One" }] })).await.fine();
    room.desk.delete(BLUE);
    let of_a_hand = room.desk.notice();
    agent.call("save_pictures", json!({ "pictures": [{ "shape": "pour", "name": "Two" }] })).await.fine();
    // Its line doesn't push away the one with the way back of what was just done by hand.
    assert_eq!(room.desk.notice(), of_a_hand);
    let mut titles = Vec::new();
    while let Some(title) = room.desk.read(WallpaperModel::undo_title) {
        titles.push(title.to_string());
        assert!(room.desk.go(|model, cx| model.undo(cx)));
    }
    assert_eq!(titles.len(), 3);
    assert_eq!((titles[0].as_str(), titles[2].as_str()), ("What Claude Code Did", "What Claude Code Did"));
    assert!(room.desk.read(|model| model.picture(BLUE).is_some()));
}

async fn everything_there_is_is_named(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let all = agent.call("look_around", json!({})).await.fine();
    assert_eq!(all.pictures.len(), 4);
    assert!(all.pictures.iter().map(String::len).sum::<usize>() < 1_000_000, "some agents take no more");
    for kind in ShapeKind::ALL {
        assert!(all.text.contains(&format!(". {}: ", kind.raw_value())), "{} isn't there", kind.raw_value());
        for param in kind.params() {
            assert!(
                all.text.contains(&format!("{} {} to {}", param.title, param.range.start(), param.range.end()))
                    || all.text.contains(param.id)
            );
        }
    }
    let shapes = agent.call("look_around", json!({ "what": "shapes" })).await.fine();
    assert!(shapes.pictures.len() == 1 && !shapes.text.contains("PALETTES"));
    agent.call("look_around", json!({ "what": "fonts" })).await.says(&["styles, shapes, effects or palettes"]);
}

async fn a_preview_changes_nothing(cx: AsyncApp) {
    let room = Room::new(&cx);
    let before = room.desk.read(seen);
    let mut agent = Client::new(&room).await;
    let one = agent.call("draw", json!({ "pictures": [{ "id": BLUE, "grain": 0.9 }] })).await.fine();
    let same = agent.call("draw", json!({ "pictures": [BLUE] })).await.fine();
    assert_ne!(one.pictures, same.pictures);
    // One that can't be drawn doesn't take the others with it.
    let some = agent.call("draw", json!({ "pictures": [{ "shape": "pour" }, { "shape": "cube" }] })).await.fine();
    some.says(&["2 isn't drawn", "There is no shape \"cube\"", "1 Pour"]);
    assert_eq!(room.desk.read(seen), before);
    assert_eq!((room.desk.notice(), room.desk.read(WallpaperModel::undo_title)), (None, None));
}

async fn what_is_written_can_be_read_back(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let ids: Vec<String> = room.desk.read(|model| {
        let own = model.pictures().values().filter(|own| own.recipe.shape().is_some());
        own.map(|own| own.id.clone()).collect()
    });
    for some in ids.chunks(20) {
        let written = agent.call("library", json!({ "ids": some })).await.fine();
        let all: Vec<Value> = written.text.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert_eq!(all.len(), some.len());
        let saved = agent.call("save_pictures", json!({ "pictures": all })).await.fine();
        let other: Vec<_> = saved.text.lines().zip(&all).filter(|(line, _)| !line.contains("as it was")).collect();
        assert!(other.is_empty(), "{other:#?}");
    }
    // Nothing of it was another picture afterwards.
    assert_eq!(room.desk.read(WallpaperModel::undo_title), None);
}

async fn mistakes_say_what_to_do(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let cases = [
        (json!({ "shape": "blob" }), &["There is no shape \"blob\"", "pour", "read_shape_file"][..]),
        (json!({}), &["needs a \"shape\""]),
        (json!({ "shape": "pour", "sliders": { "depth": 1 } }), &["has no slider \"depth\"", " to "]),
        (json!({ "shape": "pour", "sliders": { "scale": "large" } }), &["that isn't a value for scale"]),
        (json!({ "shape": "pour", "colours": "lava" }), &["no palette \"lava\"", "ember"]),
        (json!({ "shape": "pour", "colours": ["#000000", "#ffffff"] }), &["five colours from dark to light"]),
        (json!({ "shape": "pour", "effects": ["blur"] }), &["There is no effect \"blur\"", "reeded"]),
        (json!({ "shape": "pour", "effects": [{ "effect": "text" }] }), &["Use \"words\""]),
        (json!({ "shape": "pour", "size": 4000 }), &["has no \"size\"", "shape, sliders"]),
        (json!({ "id": "nothing" }), &["There is no picture with the id"]),
        (json!({ "id": BLUE, "like": BLUE }), &["Give one of them"]),
        (json!({ "shape": "pour", "light": "midnight" }), &["There is no light", "night"]),
        (json!({ "shape": "pour", "seed": "many" }), &["seed"]),
    ];
    for (picture, says) in cases {
        let got = agent.call("draw", json!({ "pictures": [picture] })).await.says(says);
        assert!(got.failed && got.pictures.is_empty(), "{picture}");
    }
    // What is only a little off is understood, and it says how.
    let near = json!({ "shape": "Pour", "colors": "Ember", "sliders": { "scale": 900 }, "grain": 20, "effects": "reeded" });
    agent.call("draw", json!({ "pictures": near })).await.fine().says(&["scale goes from", "grain goes from 0 to 1, so it is 0.2"]);
}

async fn one_wrong_picture_and_none_is_saved(cx: AsyncApp) {
    let room = Room::new(&cx);
    let before = room.desk.read(seen);
    let mut agent = Client::new(&room).await;
    let some = json!([{ "shape": "pour" }, { "shape": "nope" }, { "shape": "cloth", "colours": 7 }]);
    let got = agent.call("save_pictures", json!({ "pictures": some })).await;
    assert!(got.failed);
    got.says(&["Nothing was saved", "pictures[1]", "pictures[2]"]);
    let got = agent.call("save_pictures", json!({ "pictures": [{ "shape": "pour" }], "collection": "starter-nope" })).await;
    assert!(got.says(&["no collection"]).failed);
    assert_eq!(room.desk.read(seen), before);
}

async fn too_many_and_too_long(cx: AsyncApp) {
    let room = Room::new(&cx);
    let before = room.desk.read(seen);
    let mut agent = Client::named(&"long ".repeat(1000), &room).await;
    let thousand: Vec<Value> = (0..1000).map(|seed| json!({ "shape": "pour", "seed": seed })).collect();
    for (tool, says) in [("draw", "room for 12"), ("save_pictures", "60 pictures")] {
        assert!(agent.call(tool, json!({ "pictures": thousand })).await.says(&[says, "1000"]).failed);
    }
    let long = agent.call("save_pictures", json!({ "pictures": [{ "shape": "pour", "name": "word ".repeat(400) }] })).await;
    assert!(long.says(&["up to 60 letters"]).failed);
    assert!(agent.call("save_collection", json!({ "name": "x".repeat(5000), "pictures": [BLUE] })).await.failed);
    assert_eq!(room.desk.read(seen), before);
    assert!(room.guests()[0].chars().count() <= 32);
    let kept = agent.call("save_pictures", json!({ "pictures": [{ "shape": "pour", "name": " A\u{0}  long\nname " }] })).await.fine();
    let id = kept.ids()[0].clone();
    assert_eq!(room.desk.read(|model| model.picture(&id).unwrap().name.clone()), "A long name");
}

async fn a_collection_and_its_rhythm(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let own = room.desk.collection(GLASS);
    let two = own.pictures[..2].to_vec();
    let id = agent.call("save_collection", json!({ "name": "Glass", "pictures": two })).await.fine().ids()[0].clone();
    let own = |id: &str| room.desk.collection(id);
    assert_eq!((own(&id).mode, own(&id).interval.minutes, own(&id).dark_only), (Mode::Interval, 120, true));
    let changes = [
        json!({ "id": id, "rhythm": { "minutes": 1440, "at": "09:30" } }),
        json!({ "id": id, "rhythm": { "mode": "single", "picture": two[1] } }),
        json!({ "id": id, "rhythm": { "mode": "sun", "lights": { "night": two[1] } }, "name": "Slow Glass", "dark_only": false }),
    ];
    for change in changes {
        agent.call("save_collection", change).await.fine();
        // What the library says about a rhythm can be given back as it is.
        let before = own(&id);
        let said = agent.call("library", json!({ "ids": [id] })).await.fine();
        let rhythm = serde_json::from_str::<Value>(&said.text).unwrap()["rhythm"].clone();
        agent.call("save_collection", json!({ "id": id, "rhythm": rhythm })).await.fine();
        assert_eq!(own(&id), before);
    }
    let now = own(&id);
    assert_eq!((now.interval.minutes, now.interval.day_start, now.single.as_ref()), (1440, 570, Some(&two[1])));
    assert_eq!((now.mode, now.name.as_str(), now.dark_only, now.sun.swaps.len()), (Mode::Sun, "Slow Glass", false, 1));
    let wrong = [
        (json!({ "id": id, "rhythm": { "minutes": 1 } }), "from 5 to"),
        (json!({ "id": id, "rhythm": { "mode": "often" } }), "interval, sun or single"),
        (json!({ "id": id, "rhythm": { "at": "25:00" } }), "09:00"),
        (json!({ "id": id, "rhythm": { "mode": "single", "picture": BLUE } }), "isn't in this collection"),
        (json!({ "id": id, "pictures": ["nope"] }), "no picture"),
        (json!({ "name": "Empty" }), "needs \"pictures\""),
        (json!({ "pictures": two }), "needs a \"name\""),
    ];
    for (given, says) in wrong {
        assert!(agent.call("save_collection", given).await.says(&[says]).failed);
        assert_eq!(own(&id), now);
    }
    agent.call("save_collection", json!({ "id": id, "rhythm": { "lights": { "night": null } } })).await.fine();
    assert!(own(&id).sun.swaps.is_empty());
    agent.call("save_collection", json!({ "id": id, "rhythm": { "lights": { "night": two[1] } } })).await.fine();
    // A picture that isn't in it any more isn't the one that stays either.
    agent.call("save_collection", json!({ "id": id, "pictures": [two[0], two[0]] })).await.fine();
    assert_eq!((own(&id).pictures, own(&id).single, own(&id).sun.swaps.len()), (two[..1].to_vec(), None, 0));
    let again = agent.call("save_collection", json!({ "name": "Slow Glass", "pictures": two })).await.fine();
    again.says(&["Slow Glass 2"]);
    agent.call("library", json!({ "page": 1e38 })).await.fine().says(&["The last page is 2."]);
    let found = agent.call("library", json!({ "find": "slow glass" })).await.fine();
    let found = found.says(&["Slow Glass 2", "Collections (2)", "Pictures (1, in their order)"]);
    assert_eq!(found.ids().last(), Some(&two[0]));
    // Half a name finds what is in all of them.
    let found = agent.call("library", json!({ "find": "slow gla" })).await.fine().says(&["Pictures (2, newest first)"]);
    assert!(two.iter().all(|id| found.ids().contains(id)));
}

async fn only_put_away(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let before = room.desk.read(seen);
    assert!(agent.call("delete", json!({ "ids": [BLUE, "nope"] })).await.says(&["Nothing was deleted"]).failed);
    assert_eq!(room.desk.read(seen), before);
    agent.call("delete", json!({ "ids": [BLUE, GLASS] })).await.fine().says(&["30 days"]);
    let gone = room.desk.read(|model| model.recently_deleted().iter().map(|gone| gone.id().to_owned()).collect::<Vec<_>>());
    assert!(gone.len() == 2 && gone.contains(&BLUE.to_owned()));
    // Once more doesn't take it from there.
    assert!(agent.call("delete", json!({ "ids": [BLUE] })).await.failed);
    room.desk.wait(50).await;
    assert_eq!(room.desk.read(|model| model.recently_deleted().len()), 2);
    room.desk.undo();
    assert_eq!(room.desk.read(seen), before);
}

/// The sheet is the same whatever the photo shows.
async fn own_photos_stay_here(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let mut sheets = Vec::new();
    for (file, looks) in [("me.heic", BLUE), ("us.heic", GOLDEN)] {
        let photo = room.desk.folder.root.join("camera").join(file);
        room.desk.read(|model| photo_file(model, looks, &photo)).unwrap();
        let known = room.desk.read(|model| model.pictures().len());
        room.desk.go(|model, cx| {
            model.bring_photos(vec![photo], GLASS, cx, |model, ids, cx| ids.iter().all(|id| model.place_picture(id, GLASS, 0, cx)));
        });
        room.desk.until(|model| model.pictures().len() > known).await;
        let id = room.desk.collection(GLASS).pictures[0].clone();
        room.desk.go(|model, cx| {
            let own = model.picture(&id).unwrap().clone();
            model.save_picture(&Picture { name: "Mine".into(), ..own }, cx);
        });
        for (tool, given) in [
            ("draw", json!({ "pictures": [id] })),
            ("draw", json!({ "pictures": [{ "like": id, "effects": ["reeded"] }] })),
            ("library", json!({ "ids": [id], "show": true })),
        ] {
            sheets.push(agent.call(tool, given).await.fine().says(&["photo"]).pictures);
        }
        agent.call("library", json!({ "find": "Mine" })).await.fine().says(&["Mine"]);
    }
    let id = room.desk.collection(GLASS).pictures[0].clone();
    let text = freshcoat_kit::own::skeleton(Tray::Glass, "Look");
    let got = agent.call("check_shape_file", json!({ "text": text, "on": id })).await.says(&["never leave Freshcoat"]);
    assert!(got.failed && got.pictures.is_empty());
    assert!(sheets.iter().all(|sheet| sheet.len() == 1));
    assert_eq!(sheets[..3], sheets[3..]);
}

async fn two_agents_make_one_step(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut one = Client::new(&room).await;
    let mut other = Client::named("codex", &room).await;
    one.call("save_pictures", json!({ "pictures": [{ "shape": "pour" }] })).await.fine();
    other.call("save_pictures", json!({ "pictures": [{ "shape": "cloth" }] })).await.fine();
    room.desk.wait(20).await;
    assert_eq!(room.desk.notice().as_deref(), Some("Claude Code and Codex made 2 pictures"));
    assert!(one.hears(Duration::from_millis(50)).await.is_none());
    room.desk.undo();
    assert_eq!(room.desk.read(WallpaperModel::undo_title), None);
}
