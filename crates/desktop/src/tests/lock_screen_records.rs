//! Records of macOS's wallpaper settings, as it writes them.

use std::path::Path;

use objc2_foundation::NSPropertyListFormat;

use crate::{
    engine::fake_mac::MBP,
    plist::{self, Dict, Value},
};

pub const IMAGE: &str = "com.apple.wallpaper.choice.image";
/// When everything in a new store was set.
pub const BEFORE: f64 = 1_700_000_000.0;

pub fn entry(pairs: impl IntoIterator<Item = (impl Into<String>, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(key, value)| (key.into(), value)).collect())
}

fn text(text: &str) -> Value {
    Value::Text(text.into())
}

/// The desktop's or the screen saver's part of a record.
pub fn part(provider: &str, at: f64) -> Value {
    part_with(provider, b"a picture".into(), at)
}

/// A picture that was set, as macOS writes its path down.
pub fn picture_of(file: &Path, at: f64) -> Value {
    let url = objc2_foundation::NSURL::from_file_path(file).and_then(|url| url.absoluteString()).expect("a path").to_string();
    let Value::Dict(about) = entry([("type", text("imageFile")), ("url", entry([("relative", text(&url))]))]) else { unreachable!() };
    let about = store_bytes(&about, NSPropertyListFormat::BinaryFormat_v1_0);
    entry([
        ("Type", text("individual")),
        ("Desktop", part_with(IMAGE, about, at)),
        ("Idle", part("com.apple.wallpaper.choice.screen-saver", BEFORE)),
    ])
}

/// One of macOS's moving landscapes.
pub fn moving(id: &str) -> Value {
    let Value::Dict(about) = entry([("assetID", text(id))]) else { unreachable!() };
    let about = store_bytes(&about, NSPropertyListFormat::BinaryFormat_v1_0);
    entry([("Type", text("individual")), ("Desktop", part_with("com.apple.wallpaper.choice.aerials", about, BEFORE))])
}

fn part_with(provider: &str, configuration: Vec<u8>, at: f64) -> Value {
    let choice = [("Provider", text(provider)), ("Files", Value::List(vec![])), ("Configuration", Value::Data(configuration))];
    let content = [
        ("Choices", Value::List(vec![entry(choice)])),
        ("EncodedOptionValues", Value::Data(b"options".into())),
        ("Shuffle", text("$null")),
    ];
    entry([("Content", entry(content)), ("LastSet", Value::Date(at)), ("LastUse", Value::Date(at))])
}

pub fn individual(provider: &str, at: f64) -> Value {
    entry([
        ("Type", text("individual")),
        ("Desktop", part(provider, at)),
        ("Idle", part("com.apple.wallpaper.choice.screen-saver", BEFORE)),
    ])
}

pub fn idle_only() -> Value {
    entry([("Type", text("idle")), ("Idle", part("com.apple.wallpaper.choice.screen-saver", BEFORE))])
}

pub fn linked(provider: &str) -> Value {
    entry([("Type", text("linked")), ("Linked", part(provider, BEFORE))])
}

pub fn space(default: Option<Value>, displays: &[(&str, Value)]) -> Value {
    let mut space = Dict::new();
    space.extend(default.map(|default| ("Default".to_owned(), default)));
    space.insert("Displays".into(), entry(displays.iter().map(|(id, record)| (*id, record.clone()))));
    Value::Dict(space)
}

pub fn store_bytes(root: &Dict, format: NSPropertyListFormat) -> Vec<u8> {
    plist::data(root, format).expect("a property list")
}

/// As macOS names the Spaces of these displays. The first one of the main display has an empty name.
pub fn space_id(display: &str, space: i32) -> String {
    if display == MBP && space == 0 { String::new() } else { format!("{display}-{space}") }
}
