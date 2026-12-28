//! What agents can ask for. The texts are all an agent ever learns about Freshcoat, so they say what is worth knowing.

mod easel;
mod keep;
mod library;
mod look;
mod shape_file;
mod style;

use freshcoat_model::WallpaperModel;
use gpui::{App, AsyncApp, Entity, Task};
use serde_json::{Value, json};

use crate::{
    spec::{FIELDS, Problem},
    wire::Answer,
};
pub use easel::Turns;

/// So many pictures on one sheet, and so many saved in one go.
pub const MOST_DRAWN: usize = 12;
pub const MOST_SAVED: usize = 60;

const NAMES: [&str; 10] = [
    "look_around",
    "library",
    "draw",
    "save_pictures",
    "save_collection",
    "put_on_desktop",
    "delete",
    "read_shape_file",
    "check_shape_file",
    "save_shape_file",
];

pub fn names() -> impl Iterator<Item = &'static str> {
    NAMES.into_iter()
}

pub fn is_known(tool: &str) -> bool {
    NAMES.contains(&tool)
}

/// What somebody did who only looked. None: it changed something, and the library knows what.
pub fn deed(tool: &str) -> Option<&'static str> {
    Some(match tool {
        "look_around" | "library" => "looked around",
        "draw" => "drew a preview",
        "read_shape_file" => "read how shapes are written",
        "check_shape_file" => "tried a shape",
        _ => return None,
    })
}

/// Who asks, and what the answer needs.
#[derive(Clone)]
pub struct Desk {
    pub who: String,
    pub model: Entity<WallpaperModel>,
    /// Who draws.
    pub turns: Turns,
    /// Whose shape is looked at.
    pub looks: Turns,
}

/// Does what was asked for. Dropped, it stops: what isn't saved by then stays unsaved.
pub fn call(desk: Desk, tool: String, arguments: Value, cx: &mut App) -> Task<Answer> {
    cx.spawn(async move |cx| answer(&desk, &tool, &arguments, cx).await.unwrap_or_else(Answer::problem))
}

async fn answer(desk: &Desk, tool: &str, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let unpacked = given.as_str().and_then(|text| serde_json::from_str::<Value>(text).ok());
    let given = unpacked.as_ref().unwrap_or(given);
    match tool {
        "look_around" => look::look_around(desk, given, cx).await,
        "library" => library::library(desk, given, cx).await,
        "draw" => look::draw(desk, given, cx).await,
        "save_pictures" => keep::save_pictures(desk, given, cx),
        "save_collection" => keep::save_collection(desk, given, cx),
        "put_on_desktop" => keep::put_on_desktop(desk, given, cx),
        "delete" => keep::delete(desk, given, cx),
        "read_shape_file" => shape_file::read(desk, given, cx),
        "check_shape_file" => shape_file::check(desk, given, cx).await,
        "save_shape_file" => shape_file::save(desk, given, cx).await,
        _ => Err(format!("There is no tool {tool:?}.")),
    }
}

/// How a picture is written, for every tool that takes some.
fn picture() -> Value {
    let words = [
        (
            "name",
            json!({ "type": "string", "description": "Two or three words for what it feels like: \"Slow Water\", \"Night Rain\". Not what it is made of. Without one it gets a name." }),
        ),
        ("shape", json!({ "type": "string", "description": "From look_around: \"pour\", or \"own:night-rain\" for one from a file." })),
        (
            "sliders",
            json!({ "type": "object", "description": "Of the shape, from look_around: {\"scale\": 0.7}. What you leave out stays at its start value.", "additionalProperties": { "type": ["number", "string"] } }),
        ),
        (
            "colours",
            json!({ "description": "The name of a palette, \"ember\", or five colours of your own from dark to light: [\"#0B0A10\", \"#2A1B3D\", \"#7A3E8E\", \"#E08A5B\", \"#FFE9C9\"]. How much each covers depends on the shape: pour, pools, arch, shell and sheets give a lot of room to the last two. So for a dark picture even the last one has to be dim, or it fills half of the screen with light.", "anyOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" }, "minItems": 5, "maxItems": 5 }] }),
        ),
        (
            "effects",
            json!({ "type": "array", "description": "On top of the shape, the first one at the bottom. Often none is best. For a picture with an \"id\" these take the place of all it has.", "items": { "type": "object", "properties": {
            "effect": { "type": "string", "description": "From look_around: \"reeded\", or \"own:wet-glass\" for one from a file." },
            "sliders": { "type": "object", "additionalProperties": { "type": ["number", "string"] } },
            "characters": { "type": "string", "description": "Only for ascii: plain, code, shade, bits, kana, shapes, beads, strokes, or your own characters from dark to light." },
        }, "required": ["effect"], "additionalProperties": false } }),
        ),
        (
            "words",
            json!({ "type": "object", "description": "Words on the picture, only when somebody asked for words.", "properties": {
            "text": { "type": "string" },
            "caption": { "type": "string" },
            "layout": { "type": "string", "enum": ["stacked", "cropped", "centre", "window", "upright", "disc", "band", "inverted", "captions", "footer"] },
        }, "additionalProperties": false }),
        ),
        (
            "seed",
            json!({ "type": "number", "description": "The dice. Another number is a sibling: the same look, another arrangement. Without one the picture gets one, and the answer says which." }),
        ),
        ("grain", json!({ "type": "number", "description": "0 to 1. 0.1 to 0.35 looks like film, 0 is perfectly smooth." })),
        ("vignette", json!({ "type": "number", "description": "0 to 1. How dark the corners are." })),
        (
            "light",
            json!({ "type": "string", "enum": ["none", "dawn", "morning", "noon", "golden", "sunset", "night"], "description": "Pulls the colours towards one time of the day." }),
        ),
        (
            "id",
            json!({ "type": "string", "description": "A picture of the library that this changes. Then write only what is different." }),
        ),
        (
            "like",
            json!({ "type": "string", "description": "A picture of the library that this one begins from. That one stays as it is." }),
        ),
    ];
    debug_assert!(words.iter().map(|(name, _)| *name).eq(FIELDS));
    json!({ "type": "object", "properties": words.into_iter().map(|(name, text)| (name.to_owned(), text)).collect::<serde_json::Map<_, _>>(), "additionalProperties": false })
}

fn tool(name: &str, title: &str, text: &str, properties: Value, required: &[&str], only_looks: bool) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": text,
        "inputSchema": { "type": "object", "properties": properties, "required": required, "additionalProperties": false },
        // Everything can be undone in Freshcoat, and nothing leaves this Mac.
        "annotations": { "readOnlyHint": only_looks, "destructiveHint": false, "openWorldHint": false },
    })
}

pub fn list() -> Vec<Value> {
    let pictures =
        |text: &str, most: usize| json!({ "type": "array", "items": picture(), "minItems": 1, "maxItems": most, "description": text });
    let id = |text: &str| json!({ "type": "string", "description": text });
    let ids = |text: &str| json!({ "type": "array", "items": { "type": "string" }, "description": text });
    let made = vec![
        tool(
            "look_around",
            "Look around",
            "The styles that make pictures by themselves, and everything a picture can be made of: the shapes, the effects and the palettes. How \
             each looks (as a sheet of pictures), and the sliders with their range and start value. Begin here, once.",
            json!({ "what": { "type": "string", "enum": look::PARTS, "description": "Only this part. Without it you get all of them." } }),
            &[],
            true,
        ),
        tool(
            "library",
            "Look at the library",
            "The pictures and collections that are there, what is on the desktop and which displays there are. With \"ids\" you get those pictures \
             written out the way draw and save_pictures take them. With \"show\" you see them, too.",
            json!({
                "find": { "type": "string", "description": "Words in the name of a picture, a shape or an effect, or the name or id of a collection for the pictures in it." },
                "ids": ids("Pictures or collections to look at closely."),
                "show": { "type": "boolean", "description": "Also draws the first 12 of them on a sheet." },
                "page": { "type": "integer", "minimum": 1, "description": "When there are more than one answer holds." },
            }),
            &[],
            true,
        ),
        tool(
            "draw",
            "Draw a preview",
            "Draws up to 12 pictures and shows them on one sheet, or one picture large. Nothing is saved. Give a \"style\" for many pictures of one \
             look, or for more like one that is there, also in another colour: they are made for you. Write \"pictures\" when you have one \
             certain picture in mind. Draw several ideas or several seeds at once and compare them; look at a favourite alone and large before \
             you save it.",
            json!({
                "pictures": pictures("One is drawn large, several as a sheet. The id of a picture is enough to see it.", MOST_DRAWN),
                "style": style::schema(MOST_DRAWN),
            }),
            &[],
            true,
        ),
        tool(
            "save_pictures",
            "Save pictures",
            "Saves pictures in the library, or changes those with an \"id\". The answer has their ids. When one of them can't be made, none is saved. \
             With a \"style\" one call makes, names and saves many pictures of one look. To save what you saw on a sheet of draw, give the same \
             style with its \"dice\", and in \"only\" the numbers you like. Write \"pictures\" for certain ones, or to change some, and look at \
             them with draw first.",
            json!({
                "pictures": pictures("As you gave them to draw.", MOST_SAVED),
                "style": style::schema(MOST_SAVED),
                "collection": id("Where they go, too: the id or the name of a collection. A name that isn't there yet makes a new one of them, which changes every 2 hours until save_collection says otherwise."),
            }),
            &[],
            false,
        ),
        tool(
            "save_collection",
            "Save a collection",
            "Makes a collection out of pictures of the library, or changes the one with this \"id\". A collection is a set of pictures with one mood \
             that take turns on the desktop. Good ones have 6 to 12 pictures that clearly belong together and still differ: one family of colours, \
             two or three shapes, the calm ones between the strong ones.",
            json!({
                "id": id("The collection to change. Then give only what is different. Without it a new one is made."),
                "name": id("Two or three words, like \"Night Rain\"."),
                "pictures": ids("The ids of all its pictures, in their order. For a change this is the whole new list."),
                "rhythm": { "type": "object", "description": "When the picture changes. Without it a new one changes every 2 hours.", "properties": {
                    "mode": { "type": "string", "enum": ["interval", "sun", "single"], "description": "interval: after some time. sun: its first picture in the light of the day, dawn to night. single: one stays." },
                    "minutes": { "type": "integer", "minimum": 5, "maximum": 10080, "description": "For interval: 30, 120, 1440 is every day." },
                    "random": { "type": "boolean", "description": "For interval: any order." },
                    "at": { "type": "string", "description": "For an interval of whole days: when it changes, \"09:00\"." },
                    "picture": id("For single: the one that stays. For sun: the one that is shown in every light."),
                    "lights": { "type": "object", "description": "For sun: a picture of its own for a light, {\"night\": \"<id>\"}. null takes it away again.", "additionalProperties": { "type": ["string", "null"] } },
                }, "additionalProperties": false },
                "dark_only": { "type": "boolean", "description": "While macOS is in dark mode, only its dark pictures are shown. True for a new one." },
            }),
            &[],
            false,
        ),
        tool(
            "put_on_desktop",
            "Put on the desktop",
            "Puts a picture or a collection on the desktop right now. Only when the person asked for it.",
            json!({
                "id": id("The picture or the collection."),
                "display": id("One display, by its id or name from the tool library. Without it every display shows it."),
            }),
            &["id"],
            false,
        ),
        tool(
            "delete",
            "Delete",
            "Moves pictures and collections to Recently deleted, where the person finds them for 30 days. The pictures of a deleted collection stay, \
             and a deleted picture is gone from its collections, too. \
             Delete what you made and don't need; anything else only when the person asked for it.",
            json!({ "ids": ids("Pictures and collections.") }),
            &["ids"],
            false,
        ),
        tool(
            "read_shape_file",
            "Read a shape file",
            "New shapes and effects are single text files in Freshcoat's folder: a few lines that say what it is called and which sliders it has, and \
             one function in Metal. This shows the text of one. Without an id you get everything you have to know to write one, and two that work \
             to begin with.",
            json!({ "id": id("Of a shape or an effect from a file: \"night-rain\". The included ones have none.") }),
            &[],
            true,
        ),
        tool(
            "check_shape_file",
            "Check a shape file",
            "Tries the text of a shape or an effect without saving it. You get what is wrong with the line it is in, or how it looks: at its start \
             values, with other seeds, and with every slider at both ends. When you like it on that sheet, look at it \"large\" before you save it: \
             steps and flicker in fine lines only show there.",
            json!({
                "text": { "type": "string", "description": "The whole file." },
                "colours": { "description": "A palette or five colours to look at it with. Without it, those that the file names.", "anyOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" } }] },
                "on": id("A picture of the library to try it with, by its id: an effect lies on top of it, a shape takes its colours and effects."),
                "large": { "type": "boolean", "description": "Only how it starts, but large, instead of the sheet." },
            }),
            &["text"],
            true,
        ),
        tool(
            "save_shape_file",
            "Save a shape file",
            "Saves a new shape or effect, or a new version of the one with this \"id\", and it can be used at once in draw, in the Studio and in \
             Shuffle. Pictures that use it are drawn again. Only what works is saved.",
            json!({
                "text": { "type": "string", "description": "The whole file." },
                "id": id("The one to change. Without it a new file is made, named after the shape."),
            }),
            &["text"],
            false,
        ),
    ];
    debug_assert!(made.iter().filter_map(|tool| tool["name"].as_str()).eq(NAMES));
    made
}
