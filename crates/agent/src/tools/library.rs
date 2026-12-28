//! What is there: pictures, collections, the desktop.

use freshcoat_kit::{Picture, Showing, WallpaperCollection};
use freshcoat_model::WallpaperModel;
use gpui::AsyncApp;
use serde_json::{Value, json};

use super::{
    Desk, MOST_DRAWN,
    easel::{ONE, drawn},
    keep::{how_many, how_often, rhythm_of},
    look::shown,
};
use crate::{
    spec::{Fields, Problem, no_picture, written},
    wire::Answer,
};

const A_PAGE: usize = 60;
/// Written out they are long.
const CLOSELY: usize = 24;

pub async fn library(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let fields = Fields::of(given, "", &["find", "ids", "show", "page"])?;
    let (find, ids, shows) = (fields.text("find")?, fields.ids("ids")?, fields.flag("show")?.unwrap_or(false));
    let page = fields.number("page")?.map_or(1, |page| page.max(1.0) as usize);
    let (text, seen) = desk.model.read_with(cx, |model, _| -> Result<_, Problem> {
        if !model.is_loaded() {
            return Err("Freshcoat is still opening its library. Try again in a moment.".into());
        }
        match ids.filter(|ids| !ids.is_empty()) {
            Some(ids) => closely(&ids, model),
            None => Ok(overview(find, page, model)),
        }
    })?;
    if !shows || seen.is_empty() {
        return Ok(Answer::text(text));
    }
    let count = seen.len().min(MOST_DRAWN);
    let one = |(at, picture): (usize, Picture)| shown(&picture.recipe, &format!("{} {}", at + 1, picture.name)).1;
    let sketches = seen.into_iter().take(count).enumerate().map(one).collect();
    let (jpeg, problems) = drawn(desk, sketches, ONE, cx).await?;
    let note = format!("\nThe sheet shows the first {count} pictures named here, in this order. {}", problems.join(" "));
    Ok(Answer::text(text + note.trim_end()).with_picture(&jpeg))
}

/// Pictures written out, collections with their rhythm.
fn closely(ids: &[String], model: &WallpaperModel) -> Result<(String, Vec<Picture>), Problem> {
    if ids.len() > CLOSELY {
        return Err(format!("{CLOSELY} can be looked at closely in one go."));
    }
    let (mut out, mut seen) = (Vec::new(), Vec::new());
    for id in ids {
        if let Some(picture) = model.picture(id) {
            out.push(written(picture));
            seen.push(picture.clone());
        } else if let Some(own) = model.collection(id) {
            let own = model.usable(own);
            seen.extend(own.pictures.iter().filter_map(|id| model.picture(id)).cloned());
            out.push(json!({
                "collection": own.id,
                "name": own.name,
                "rhythm": rhythm_of(&own),
                "dark_only": own.dark_only,
                "pictures": own.pictures.iter().filter_map(|id| model.picture(id)).map(|own| json!({ "id": own.id, "name": own.name })).collect::<Vec<_>>(),
            }));
        } else {
            return Err(no_picture(id, model));
        }
    }
    Ok((out.iter().map(Value::to_string).collect::<Vec<_>>().join("\n"), seen))
}

fn made_of(picture: &Picture) -> String {
    let shape = picture.recipe.shape().map_or("photo".to_owned(), |kind| kind.raw_value().to_owned());
    let layers = picture.recipe.layers.iter().filter(|layer| layer.is_on).map(|layer| layer.kind.raw_value().to_owned());
    std::iter::once(shape).chain(layers).collect::<Vec<_>>().join(" + ")
}

fn overview(find: Option<&str>, page: usize, model: &WallpaperModel) -> (String, Vec<Picture>) {
    let mut out = String::new();
    let words: Vec<String> = find.unwrap_or("").split_whitespace().map(str::to_lowercase).collect();
    let fits = |text: &str| words.iter().all(|word| text.to_lowercase().contains(word));
    let is_it = |own: &&WallpaperCollection| find.is_some_and(|text| own.id == text || own.name.eq_ignore_ascii_case(text.trim()));
    let inside = model.collections().iter().find(is_it);
    if find.is_none() {
        out += &on_desktop(model);
    }
    let collections: Vec<&WallpaperCollection> = model.collections().iter().filter(|own| fits(&own.name) || is_it(own)).collect();
    if !collections.is_empty() && page == 1 {
        out += &format!("\nCollections ({}):\n", collections.len());
        for own in &collections {
            out += &format!("{}  {:?}: {}, {}\n", own.id, own.name, how_many(&own.id, model), how_often(own));
        }
    }
    let all: Vec<&Picture> = match inside {
        Some(own) => own.pictures.iter().filter_map(|id| model.picture(id)).collect(),
        None => {
            let is_in = |id: &str| find.is_some() && collections.iter().any(|own| own.pictures.iter().any(|other| other == id));
            model.newest().into_iter().filter(|own| fits(&format!("{} {}", own.name, made_of(own))) || is_in(&own.id)).collect()
        }
    };
    let pages = all.len().div_ceil(A_PAGE).max(1);
    let shown: Vec<&Picture> = all.iter().skip((page - 1).saturating_mul(A_PAGE)).take(A_PAGE).copied().collect();
    let order = if inside.is_some() { "in their order" } else { "newest first" };
    let which = if pages > 1 && page <= pages { format!(", page {page} of {pages}") } else { String::new() };
    out += &format!("\nPictures ({}, {order}{which}):\n", all.len());
    for own in &shown {
        let home: Vec<_> =
            model.collections().iter().filter(|other| other.pictures.contains(&own.id)).map(|other| other.name.as_str()).collect();
        let home = if home.is_empty() || inside.is_some() { String::new() } else { format!(", in {}", home.join(" and ")) };
        out += &format!("{}  {:?}: {}{home}\n", own.id, own.name, made_of(own));
    }
    if shown.is_empty() {
        let nothing = || if find.is_some() { "None fits.\n".to_owned() } else { "None yet.\n".into() };
        out += &if all.is_empty() { nothing() } else { format!("The last page is {pages}.\n") };
    }
    (out.trim().to_owned(), shown.into_iter().cloned().collect())
}

fn on_desktop(model: &WallpaperModel) -> String {
    let what = |running: Option<&freshcoat_kit::Running>| -> String {
        let Some(title) = running.and_then(|running| model.title_of(&running.showing)) else { return "nothing of Freshcoat's".into() };
        let now =
            running.and_then(|running| model.now_of(running)).and_then(|now| model.picture(&now.slot.picture).map(|own| own.name.clone()));
        match (running.map(|running| &running.showing), now) {
            (Some(Showing::Collection(_)), Some(now)) => format!("the collection {title:?}, right now with {now:?}"),
            _ => format!("the picture {title:?}"),
        }
    };
    let mut out = String::from("On the desktop:\n");
    for own in model.displays() {
        let size = format!("{} × {}", own.size.width, own.size.height);
        out += &format!(
            "{} {:?} ({size}{}): {}\n",
            own.id,
            own.name,
            if own.is_main { ", the main one" } else { "" },
            what(model.running(Some(&own.id)))
        );
    }
    out + if model.is_dark() { "macOS is in dark mode.\n" } else { "macOS is in light mode.\n" }
}
