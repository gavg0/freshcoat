//! Shapes an agent writes.

use gpui::AsyncApp;
use serde_json::json;

use crate::{
    client::{Client, Room},
    desk::BLUE,
    tests,
};

tests![
    everything_to_begin_with_is_said,
    from_a_mistake_to_a_picture,
    a_new_version_and_the_way_back,
    one_that_burns_time,
    one_that_is_taken_back_isnt_saved,
];

const SILK: &str = "\
// shape: Black Silk
// about: slow folds with one lit edge
// slider: Folds, 2 to 9, starts at 4
// colours: ember
static float4 silk(float2 u, constant P &q) {
    float wave = sin((u.x + 0.4 * fbm(u * 1.4 + q.seed, 4)) * q.a.x);
    return float4(pal(q, 0.2 + 0.6 * smoothstep(0.2, 1.0, wave)), 1);
}
";

async fn everything_to_begin_with_is_said(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let all = agent.call("read_shape_file", json!({})).await.fine();
    for helper in freshcoat_kit::own::helpers() {
        assert!(all.text.contains(&format!("{helper}(")), "{helper} isn't explained");
    }
    // What stands there to begin with works as it is.
    for (head, end) in [("A SHAPE THAT WORKS\n", "AN EFFECT THAT WORKS\n"), ("AN EFFECT THAT WORKS\n", "\0")] {
        let text = all.text.split(head).nth(1).unwrap().split(end).next().unwrap();
        let tried = agent.call("check_shape_file", json!({ "text": text })).await.fine().says(&["It works"]);
        assert_eq!(tried.pictures.len(), 1);
    }
}

async fn from_a_mistake_to_a_picture(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let wrong = SILK.replace("pal(q,", "palette(q,");
    let got = agent.call("check_shape_file", json!({ "text": wrong })).await.says(&["doesn't work yet", "7", "palette"]);
    assert!(got.failed && got.pictures.is_empty());
    assert!(agent.call("save_shape_file", json!({ "text": wrong })).await.says(&["Nothing was saved"]).failed);
    assert!(room.desk.read(|model| model.shape_text("black-silk")).is_none());
    let one = agent.call("check_shape_file", json!({ "text": SILK })).await.fine();
    let other = agent.call("check_shape_file", json!({ "text": SILK, "colours": "cobalt" })).await.fine();
    assert_ne!(one.pictures, other.pictures);
    let large = agent.call("check_shape_file", json!({ "text": SILK, "large": true })).await.fine().says(&["large"]);
    assert_ne!(one.pictures, large.pictures);
    let on = agent.call("check_shape_file", json!({ "text": SILK, "large": true, "on": BLUE })).await.fine();
    assert_ne!(on.pictures, large.pictures);
    assert!(agent.call("check_shape_file", json!({ "text": SILK, "on": "nope" })).await.says(&["no picture"]).failed);
    // Trying it left nothing behind.
    assert!(!agent.call("look_around", json!({ "what": "shapes" })).await.fine().text.contains("own:"));
    let saved = agent.call("save_shape_file", json!({ "text": SILK })).await.fine().says(&["\"own:black-silk\"", "Its sliders: folds"]);
    assert!(!saved.failed);
    agent.call("look_around", json!({ "what": "shapes" })).await.fine().says(&["own:black-silk: slow folds with one lit edge", "folds"]);
    let picture = json!({ "shape": "own:black-silk", "sliders": { "folds": 6 }, "name": "Slow Silk" });
    agent.call("save_pictures", json!({ "pictures": [picture] })).await.fine();
    assert_eq!(room.desk.notice().as_deref(), Some("Claude Code made the shape Black Silk and the picture Slow Silk"));
    room.desk.undo();
    assert!(room.desk.read(|model| model.shape_text("black-silk")).is_none());
}

async fn a_new_version_and_the_way_back(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    agent.call("save_shape_file", json!({ "text": SILK })).await.fine();
    assert!(agent.call("save_shape_file", json!({ "text": SILK, "id": "white-silk" })).await.says(&["no shape file"]).failed);
    for id in ["../state", "/etc/hosts"] {
        assert!(agent.call("read_shape_file", json!({ "id": id })).await.failed);
        assert!(agent.call("save_shape_file", json!({ "text": SILK, "id": id })).await.failed);
    }
    let next = SILK.replace("starts at 4", "starts at 7");
    agent.call("save_shape_file", json!({ "text": next, "id": "own:black-silk" })).await.fine();
    let read = agent.call("read_shape_file", json!({ "id": "black-silk" })).await.fine();
    assert_eq!(read.text, next);
    let before = room.desk.folder.shape_file_before("black-silk");
    assert!(!before.exists(), "it was the agent's own");
    // The person changes it, and then the agent does twice.
    let mine = SILK.replace("starts at 4", "starts at 3");
    std::fs::write(room.desk.folder.shape_file("black-silk"), &mine).unwrap();
    for start in ["starts at 5", "starts at 6"] {
        let text = SILK.replace("starts at 4", start);
        agent.call("save_shape_file", json!({ "text": text, "id": "black-silk" })).await.fine();
        assert_eq!(std::fs::read_to_string(&before).unwrap(), mine);
    }
    // The same title without an id is another one.
    agent.call("save_shape_file", json!({ "text": next })).await.fine().says(&["own:black-silk-2"]);
    agent.call("read_shape_file", json!({ "id": "pour" })).await.says(&["comes with Freshcoat"]);
}

/// Neither is what was asked for after it held up.
async fn one_that_is_taken_back_isnt_saved(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    for _ in 0..6 {
        let id = agent.begin("save_shape_file", json!({ "text": SILK }));
        room.desk.wait(20).await;
        agent.say(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": id } }));
    }
    agent.call("save_shape_file", json!({ "text": SILK.replace("Black", "White") })).await.fine();
    room.desk.wait(500).await;
    let files = room.desk.folder.shape_files();
    assert_eq!(files.iter().map(|file| file.id.as_str()).collect::<Vec<_>>(), ["white-silk"]);
}

/// Its loop never ends by itself.
async fn one_that_burns_time(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let text = SILK.replace("    return", "    while (wave < 9.0) { wave += 0.0000001; }\n    return");
    let got = agent.call("check_shape_file", json!({ "text": text })).await;
    assert!(got.failed, "{}", got.text);
    agent.call("draw", json!({ "pictures": [{ "shape": "pour" }] })).await.fine();
}
