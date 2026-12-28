//! Pictures that are made from a style: seen, chosen and kept.

use std::{collections::HashSet, sync::Arc};

use freshcoat_kit::{Dice, EffectKind, Hue, Recipe, Style, WallpaperCollection, Wish, styles::deal};
use freshcoat_model::fixtures::photo_file;
use gpui::AsyncApp;
use serde_json::{Value, json};

use crate::{
    client::{Client, Got, Room},
    desk::{BLUE, GLASS},
    pictures::seen,
    tests,
};

tests![
    nine_like_rain_but_blue_in_one_call,
    what_was_drawn_is_what_is_saved,
    a_sheet_goes_on_after_its_end,
    like_a_picture_and_like_a_collection,
    a_collection_called_like_a_style,
    two_go_together,
    a_photo_has_no_style,
    mistakes_with_a_style_say_what_to_do,
    the_styles_are_the_ones_of_the_page,
];

/// What stands behind the words of an answer that say how to get the same again.
fn again(got: &Got) -> Value {
    let line = got.text.lines().find(|line| line.starts_with("To save them")).expect("it says how to save them");
    serde_json::from_str(&line[line.find('{').unwrap()..]).unwrap_or_else(|_| panic!("{line}"))
}

fn dealt(style: &Arc<Style>, wish: Wish, dice: u64, count: usize) -> Vec<Recipe> {
    deal(style, count, &mut Dice::new(dice)).iter().map(|card| card.make(&wish).recipe).collect()
}

fn recipes(room: &Room, ids: &[String]) -> Vec<Recipe> {
    room.desk.read(|model| ids.iter().map(|id| model.picture(id).unwrap().recipe.clone()).collect())
}

fn names(room: &Room, ids: &[String]) -> Vec<String> {
    room.desk.read(|model| ids.iter().map(|id| model.picture(id).unwrap().name.clone()).collect())
}

async fn nine_like_rain_but_blue_in_one_call(cx: AsyncApp) {
    let room = Room::new(&cx);
    let before = room.desk.read(seen);
    let mut agent = Client::new(&room).await;
    let given = json!({ "style": { "like": "Rain", "colour": "blue" }, "collection": "Blue Rain" });
    let saved = agent.call("save_pictures", given).await.fine();
    let saved = saved.says(&["new collection \"Blue Rain\"", "9 pictures", "The dice were "]);
    let ids = saved.ids();
    let names = names(&room, &ids);
    assert_eq!((ids.len(), names.iter().collect::<HashSet<_>>().len()), (9, 9));
    assert!(names.iter().all(|name| name.ends_with(" Rain")), "{names:?}");
    let dice = saved.text.split("The dice were ").nth(1).unwrap().trim_end_matches('.').parse().unwrap();
    let blue = Wish { hue: Some(Hue::Blue), ..Wish::default() };
    assert_eq!(recipes(&room, &ids), dealt(&Style::named("rain").unwrap(), blue, dice, 9));
    room.desk.read(|model| assert_eq!(model.collections().iter().find(|own| own.name == "Blue Rain").unwrap().pictures, ids));
    assert_eq!(room.desk.notice().as_deref(), Some("Claude Code made 9 pictures and the collection Blue Rain"));
    room.desk.undo();
    assert_eq!(room.desk.read(seen), before);
}

async fn what_was_drawn_is_what_is_saved(cx: AsyncApp) {
    let room = Room::new(&cx);
    let before = room.desk.read(seen);
    let mut agent = Client::new(&room).await;
    let drawn = agent.call("draw", json!({ "style": { "like": "rain", "colour": "green", "wild": 0.7 } })).await.fine();
    let drawn = drawn.says(&["The numbers are the ones on the sheet", "Nothing is saved", "\n9 "]);
    assert_eq!((drawn.pictures.len(), room.desk.read(seen)), (1, before));
    let mut style = again(&drawn);
    assert_eq!(style["only"], json!([1, 2, 3, 4, 5, 6, 7, 8, 9]));
    let on_sheet = |number: usize| drawn.text.lines().find_map(|line| line.strip_prefix(&format!("{number} "))).unwrap().to_owned();
    let wish = Wish { hue: Some(Hue::Green), wild: 0.7 };
    let all = dealt(&Style::named("rain").unwrap(), wish, style["dice"].as_u64().unwrap(), 9);
    // The same words draw the same sheet.
    assert_eq!(agent.call("draw", json!({ "style": style })).await.fine(), drawn);
    // Alone it is large, and as it will be saved.
    style["only"] = json!([4]);
    let large = agent.call("draw", json!({ "style": style })).await.fine();
    assert!(large.text.contains(&format!("\n4 {}\n", on_sheet(4))) && large.pictures != drawn.pictures);
    for only in [vec![1, 4, 7], vec![5]] {
        style["only"] = json!(only);
        let ids = agent.call("save_pictures", json!({ "style": style })).await.fine().ids();
        assert_eq!(recipes(&room, &ids), only.iter().map(|number| all[number - 1].clone()).collect::<Vec<_>>());
        assert_eq!(names(&room, &ids), only.iter().map(|number| on_sheet(*number)).collect::<Vec<_>>());
        if only.contains(&4) {
            assert_eq!(agent.call("draw", json!({ "pictures": [ids[1]] })).await.fine().pictures, large.pictures);
        }
    }
    // One that is there already gets a name of its own.
    let ids = agent.call("save_pictures", json!({ "style": style })).await.fine().ids();
    assert_ne!(names(&room, &ids), [on_sheet(5)]);
    assert_eq!(recipes(&room, &ids), [all[4].clone()]);
}

async fn a_sheet_goes_on_after_its_end(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let next = json!({ "style": { "like": "velvet", "dice": 5, "only": [13, 14] } });
    agent.call("draw", next.clone()).await.fine().says(&["\n13 ", "\n14 "]);
    let ids = agent.call("save_pictures", next).await.fine().ids();
    assert_eq!(recipes(&room, &ids), dealt(&Style::named("velvet").unwrap(), Wish::default(), 5, 14)[12..]);
    let many = agent.call("save_pictures", json!({ "style": { "like": "velvet", "dice": 5, "count": 60 } })).await.fine().ids();
    assert_eq!((many.len(), names(&room, &many).iter().collect::<HashSet<_>>().len()), (60, 60));
}

async fn like_a_picture_and_like_a_collection(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let shape = room.desk.read(|model| model.picture(BLUE).unwrap().recipe.shape());
    let ids = agent.call("save_pictures", json!({ "style": { "like": BLUE, "count": 3 } })).await.fine().ids();
    assert!(recipes(&room, &ids).iter().all(|recipe| recipe.shape() == shape));
    let (name, own) = (room.desk.collection(GLASS).name, room.desk.collection(GLASS).pictures);
    let shapes: HashSet<_> = recipes(&room, &own).iter().map(Recipe::shape).collect();
    let one = json!({ "style": { "like": name.to_uppercase(), "count": 4, "dice": 3 }, "collection": GLASS });
    let by_id = agent.call("draw", json!({ "style": { "like": GLASS, "count": 4, "dice": 3 } })).await.fine();
    let by_name = agent.call("draw", json!({ "style": one["style"] })).await.fine();
    assert_eq!(by_id.pictures, by_name.pictures);
    let saved = agent.call("save_pictures", one).await.fine().says(&["They take after this collection, and it has changed"]);
    assert!(recipes(&room, &saved.ids()).iter().all(|recipe| shapes.contains(&recipe.shape())));
    assert_eq!(room.desk.collection(GLASS).pictures.len(), own.len() + 4);
    room.desk.delete(BLUE);
    agent.call("draw", json!({ "style": { "like": BLUE } })).await.says(&["was deleted or taken back", "The included styles are"]);
}

async fn a_collection_called_like_a_style(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let own = WallpaperCollection::new("rain", [BLUE.to_owned()]);
    room.desk.save(&own);
    let draw = |like: &str| json!({ "style": { "like": like, "dice": 1, "count": 2 } });
    let included = agent.call("draw", draw("Rain")).await.fine().says(&["is the included style here", &own.id]);
    let theirs = agent.call("draw", draw(&own.id)).await.fine();
    assert!(theirs.pictures != included.pictures && !theirs.text.contains("About the style"));
}

async fn two_go_together(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let given = json!({ "style": { "like": ["velvet", "rain"], "count": 5 } });
    let drawn = agent.call("draw", given).await.fine();
    let style = again(&drawn);
    assert_eq!(style["like"], json!(["velvet", "rain"]));
    let ids = agent.call("save_pictures", json!({ "style": style })).await.fine().ids();
    let all = recipes(&room, &ids);
    let both = Arc::new(Style::both(&Style::named("velvet").unwrap(), &Style::named("rain").unwrap()));
    assert_eq!(all, dealt(&both, Wish::default(), style["dice"].as_u64().unwrap(), 5));
    assert!(all.iter().all(|recipe| recipe.layers.iter().any(|layer| layer.kind == EffectKind::Streaks)));
    agent.call("draw", json!({ "style": { "like": [GLASS, BLUE], "count": 2 } })).await.fine();
}

async fn a_photo_has_no_style(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let photo = room.desk.folder.root.join("camera").join("me.heic");
    room.desk.read(|model| photo_file(model, BLUE, &photo)).unwrap();
    let known = room.desk.read(|model| model.pictures().len());
    room.desk.go(|model, cx| {
        model.bring_photos(vec![photo], GLASS, cx, |model, ids, cx| ids.iter().all(|id| model.place_picture(id, GLASS, 0, cx)));
    });
    room.desk.until(|model| model.pictures().len() > known).await;
    let id = room.desk.collection(GLASS).pictures[0].clone();
    let only = WallpaperCollection::new("Holidays", [id.clone()]);
    room.desk.save(&only);
    let before = room.desk.read(seen);
    for like in [json!(id), json!("holidays"), json!(["rain", id])] {
        for tool in ["draw", "save_pictures"] {
            let got = agent.call(tool, json!({ "style": { "like": like } })).await.says(&["nothing to take after", "only photos"]);
            assert!(got.failed && got.pictures.is_empty());
        }
    }
    assert_eq!(room.desk.read(seen), before);
    // Among others it is left out.
    let ids = agent.call("save_pictures", json!({ "style": { "like": GLASS } })).await.fine().ids();
    assert!(recipes(&room, &ids).iter().all(|recipe| recipe.photo().is_none()));
}

async fn mistakes_with_a_style_say_what_to_do(cx: AsyncApp) {
    let room = Room::new(&cx);
    let before = room.desk.read(seen);
    let mut agent = Client::new(&room).await;
    let included: Vec<&str> = Style::all().iter().map(|style| style.id.as_str()).collect();
    let cases = [
        (json!({ "style": { "like": "lava" } }), "nothing is called \"lava\""),
        (json!({ "style": { "like": "lava" } }), &included.join(", ")),
        (json!({ "style": { "like": "rain" }, "pictures": [BLUE] }), "not both"),
        (json!({}), "Give a \"style\""),
        (json!({ "pictures": [] }), "or \"pictures\""),
        (json!({ "style": { "like": "rain", "count": 61 } }), "and this is 61"),
        (json!({ "style": { "like": "rain", "only": [2] } }), "needs the \"dice\""),
        (json!({ "style": { "like": "rain", "colour": "beige" } }), "red, orange"),
    ];
    for tool in ["draw", "save_pictures"] {
        for (given, says) in &cases {
            let got = agent.call(tool, given.clone()).await.says(&[says]);
            assert!(got.failed && got.pictures.is_empty(), "{given}");
        }
    }
    let many = json!({ "style": { "like": "rain", "count": 13 } });
    assert!(agent.call("draw", many).await.says(&["from 1 to 12 here"]).failed);
    assert_eq!(room.desk.read(seen), before);
}

async fn the_styles_are_the_ones_of_the_page(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let styles = agent.call("look_around", json!({ "what": "styles" })).await.fine();
    assert!(styles.pictures.len() == 1 && !styles.text.contains("SHAPES"));
    for style in Style::all() {
        assert!(styles.text.contains(&format!(". {}, {:?}: {}.\n", style.id, style.name, style.line)), "{} isn't there", style.id);
    }
    let all = agent.call("look_around", json!({})).await.fine();
    assert!(all.text.starts_with("STYLES"));
}
