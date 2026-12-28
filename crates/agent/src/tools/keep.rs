//! What changes the library or the desktop. All of it can be taken back in Freshcoat.

use std::collections::{BTreeMap, BTreeSet};

use freshcoat_kit::{IntervalSetup, Mode, Picture, PictureID, Showing, SunLight, WallpaperCollection};
use freshcoat_model::WallpaperModel;
use gpui::{AsyncApp, Context};
use serde_json::{Value, json};

use super::{
    Desk, MOST_SAVED,
    style::{Asked, Samples},
};
use crate::{
    spec::{Fields, Problem, Wanted, name, no_picture, wanted},
    wire::Answer,
};

/// More than this in a library makes it slow to look through, and nobody wants to.
const FULL: usize = 5000;
const FULL_OF_COLLECTIONS: usize = 500;

/// Runs `change` as what this agent did. What couldn't be saved is said to it, too.
fn acting<T>(
    desk: &Desk,
    cx: &mut AsyncApp,
    change: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> Result<T, Problem>,
) -> Result<T, Problem> {
    desk.model.update(cx, |model, cx| {
        if !model.is_loaded() {
            return Err("Freshcoat is still opening its library. Try again in a moment.".into());
        }
        model.as_agent(&desk.who, cx, change)
    })
}

fn unsaved(model: &WallpaperModel) -> Problem {
    let why = model.notice().filter(|notice| notice.is_problem).map(|notice| notice.text.to_string());
    why.unwrap_or_else(|| "It couldn't be saved.".into())
}

pub fn save_pictures(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let fields = Fields::of(given, "", &["pictures", "style", "collection"])?;
    let asked = Asked::of(&fields)?;
    if let Asked::Pictures(pictures) = &asked
        && pictures.len() > MOST_SAVED
    {
        return Err(format!("{MOST_SAVED} pictures can be saved in one go, and these are {}. Nothing was saved.", pictures.len()));
    }
    let to = fields.text("collection")?;
    acting(desk, cx, |model, cx| {
        let into = to.map(|text| old_or_new(text, model)).transpose()?;
        let (all, samples) = match &asked {
            Asked::Pictures(pictures) => (read(pictures, model)?, None),
            Asked::Style(style) => {
                let samples = Samples::of(style, MOST_SAVED, model).map_err(|problem| format!("Nothing was saved. {problem}"))?;
                (samples.wanted(), Some(samples))
            }
        };
        if model.pictures().len() + model.recently_deleted().len() + all.len() > FULL {
            return Err(
                "There are thousands of pictures in the library and in Recently deleted already. Ask the person to clear some out.".into(),
            );
        }
        let (mut lines, mut ids) = (Vec::new(), Vec::new());
        for Wanted { recipe, name, id, notes } in all {
            let saved = match id.as_ref().and_then(|id| model.picture(id)).cloned() {
                Some(before) => {
                    let next = Picture { recipe, name: name.unwrap_or_else(|| before.name.clone()), ..before.clone() };
                    let is_other = next != before;
                    (!is_other || model.save_picture(&next, cx)).then_some((next, if is_other { "changed" } else { "as it was" }))
                }
                None => Some((model.keep(&recipe, name.as_deref(), None, cx), "new")).filter(|(own, _)| model.picture(&own.id).is_some()),
            };
            let Some((saved, what)) = saved else {
                let before = if lines.is_empty() {
                    "Nothing was saved".to_owned()
                } else {
                    format!("Only these were saved:\n{}\n", lines.join("\n"))
                };
                return Err(format!("{before}. {}", unsaved(model)));
            };
            let notes: String = notes.iter().map(|note| format!("; {note}")).collect();
            lines.push(format!("{}  {:?} ({what}, seed {}{notes})", saved.id, saved.name, saved.recipe.seed));
            ids.push(saved.id);
        }
        if let Some(mut into) = into {
            let is_new = model.collection(&into.id).is_none();
            let worked = if is_new {
                let mut seen = BTreeSet::new();
                into.pictures = ids.into_iter().filter(|id| seen.insert(id.clone())).collect();
                model.save_collection(&into, cx)
            } else {
                model.add(&ids, &into.id, None, cx)
            };
            if !worked {
                return Err(format!("They were saved, but not added to {:?}. {}\n{}", into.name, unsaved(model), lines.join("\n")));
            }
            let what = if is_new { "new collection" } else { "collection" };
            lines.push(format!("They are in the {what} {:?} now, {}. Its id is {}.", into.name, how_many(&into.id, model), into.id));
            if samples.as_ref().is_some_and(|samples| samples.from.contains(&into.id)) {
                lines.push(
                    "They take after this collection, and it has changed now: the same dice give other pictures from here on.".into(),
                );
            }
        }
        if let Some(samples) = samples {
            lines.extend(samples.said());
            lines.push(format!("The dice were {}.", samples.dice));
        }
        Ok(Answer::text(lines.join("\n")))
    })
}

/// All of them, or what is wrong with some.
fn read(pictures: &[Value], model: &WallpaperModel) -> Result<Vec<Wanted>, Problem> {
    let (mut all, mut problems) = (Vec::new(), Vec::new());
    for (at, value) in pictures.iter().enumerate() {
        match wanted(value, &format!("pictures[{at}]"), model) {
            Ok(own) => all.push(own),
            Err(problem) => problems.push(problem),
        }
    }
    if problems.is_empty() { Ok(all) } else { Err(format!("Nothing was saved.\n{}", problems.join("\n"))) }
}

pub fn how_many(id: &str, model: &WallpaperModel) -> String {
    match model.collection(id).map_or(0, |own| model.usable(own).pictures.len()) {
        1 => "1 picture".into(),
        count => format!("{count} pictures"),
    }
}

pub fn collection(id: &str, model: &WallpaperModel) -> Result<WallpaperCollection, Problem> {
    let find = model.collection(id).or_else(|| model.collections().iter().find(|own| own.name.eq_ignore_ascii_case(id)));
    find.cloned().ok_or_else(|| {
        let gone = model.recently_deleted().iter().any(|gone| gone.id() == id);
        let why = if gone { "It was deleted or taken back by the person." } else { "Find it with the tool library." };
        format!("There is no collection {id:?}. {why}")
    })
}

/// A name that isn't there yet makes a new one. What can only be an id doesn't.
fn old_or_new(text: &str, model: &WallpaperModel) -> Result<WallpaperCollection, Problem> {
    collection(text, model).or_else(|problem| {
        let is_id = text.len() == 36 && text.chars().all(|c| c.is_ascii_hexdigit() || c == '-') || text.starts_with("starter-");
        if is_id {
            return Err(problem);
        }
        has_room(model)?;
        Ok(WallpaperCollection { dark_only: true, ..WallpaperCollection::new(name(text)?, []) })
    })
}

fn has_room(model: &WallpaperModel) -> Result<(), Problem> {
    let is_full = model.collections().len() >= FULL_OF_COLLECTIONS;
    if is_full { Err("There are hundreds of collections already. Add to one of them.".into()) } else { Ok(()) }
}

pub fn save_collection(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let fields = Fields::of(given, "", &["id", "name", "pictures", "rhythm", "dark_only"])?;
    let (id, new_name, pictures) = (fields.text("id")?, fields.text("name")?.map(name).transpose()?, fields.ids("pictures")?);
    let dark_only = fields.flag("dark_only")?;
    acting(desk, cx, |model, cx| {
        let mut own = match id {
            Some(id) => collection(id, model)?,
            None => {
                let Some(name) = &new_name else { return Err("A new collection needs a \"name\". To change one, give its \"id\".".into()) };
                if pictures.as_ref().is_none_or(Vec::is_empty) {
                    return Err("A new collection needs \"pictures\": the ids that save_pictures or library gave you.".into());
                }
                has_room(model)?;
                WallpaperCollection { dark_only: true, ..WallpaperCollection::new(free(name, model), []) }
            }
        };
        if let (Some(_), Some(name)) = (id, new_name)
            && name != own.name
        {
            own.name = free(&name, model);
        }
        if let Some(ids) = pictures {
            let mut unique: Vec<PictureID> = Vec::new();
            for id in ids {
                model.picture(&id).ok_or_else(|| no_picture(&id, model))?;
                if !unique.contains(&id) {
                    unique.push(id);
                }
            }
            own.pictures = unique;
            let is_in = |id: &PictureID| own.pictures.contains(id);
            own.single = own.single.filter(is_in);
            own.sun.picture = own.sun.picture.filter(is_in);
            own.sun.swaps.retain(|_, id| is_in(id));
        }
        own.dark_only = dark_only.unwrap_or(own.dark_only);
        if let Some(given) = fields.get("rhythm") {
            rhythm(given, &mut own, model)?;
        }
        if model.collection(&own.id) != Some(&own) && !model.save_collection(&own, cx) {
            return Err(format!("Nothing was saved. {}", unsaved(model)));
        }
        Ok(Answer::text(format!("{}  {:?}: {}, {}.", own.id, own.name, how_many(&own.id, model), how_often(&own))))
    })
}

/// "Night Rain 2" when there is one.
fn free(name: &str, model: &WallpaperModel) -> String {
    let is_taken = |name: &str| model.collections().iter().any(|own| own.name == name);
    (1..).map(|at| if at == 1 { name.to_owned() } else { format!("{name} {at}") }).find(|name| !is_taken(name)).unwrap_or_default()
}

pub fn how_often(own: &WallpaperCollection) -> String {
    match own.mode {
        Mode::Interval if own.interval.random => format!("another one {} in any order", own.interval.text()),
        Mode::Interval => format!("the next one {}", own.interval.text()),
        Mode::Sun => "with the light of the day".into(),
        Mode::Single => "one of them stays".into(),
    }
}

/// The way `rhythm` takes it.
pub fn rhythm_of(own: &WallpaperCollection) -> Value {
    let (interval, mut out) = (own.interval, json!({ "mode": own.mode.title().to_lowercase() }));
    let picture = match own.mode {
        Mode::Interval => {
            out["minutes"] = interval.minutes.into();
            out["random"] = interval.random.into();
            if interval.minutes % (24 * 60) == 0 {
                out["at"] = format!("{:02}:{:02}", interval.day_start / 60, interval.day_start % 60).into();
            }
            None
        }
        Mode::Sun => {
            out["lights"] = json!(own.sun.swaps);
            own.sun.picture.as_ref()
        }
        Mode::Single => own.single.as_ref(),
    };
    if let Some(id) = picture {
        out["picture"] = id.as_str().into();
    }
    out
}

fn rhythm(given: &Value, own: &mut WallpaperCollection, model: &WallpaperModel) -> Result<(), Problem> {
    let fields = Fields::of(given, "rhythm", &["mode", "minutes", "random", "at", "picture", "lights"])?;
    if let Some(mode) = fields.text("mode")? {
        let known = Mode::ALL.into_iter().find(|own| own.title().eq_ignore_ascii_case(mode));
        own.mode = known.ok_or_else(|| format!("rhythm.mode is interval, sun or single, not {mode:?}."))?;
    } else if ["minutes", "random", "at"].iter().any(|key| fields.get(key).is_some()) {
        own.mode = Mode::Interval;
    }
    if let Some(minutes) = fields.number("minutes")? {
        let (least, most) = (IntervalSetup::STEPS[0], IntervalSetup::STEPS[IntervalSetup::STEPS.len() - 1]);
        own.interval.minutes = minutes.round() as i64;
        if !(least..=most).contains(&own.interval.minutes) {
            return Err(format!("rhythm.minutes goes from {least} to {most}, which is a week."));
        }
    }
    own.interval.random = fields.flag("random")?.unwrap_or(own.interval.random);
    if let Some(at) = fields.text("at")? {
        let time = at.split_once(':').and_then(|(hour, minute)| Some((hour.parse::<i64>().ok()?, minute.parse::<i64>().ok()?)));
        let (hour, minute) = time
            .filter(|(hour, minute)| (0..24).contains(hour) && (0..60).contains(minute))
            .ok_or_else(|| format!("rhythm.at is a time like \"09:00\", not {at:?}."))?;
        own.interval.day_start = hour * 60 + minute;
    }
    let of = |id: &str, own: &WallpaperCollection| -> Result<PictureID, Problem> {
        let id = model.picture(id).ok_or_else(|| no_picture(id, model))?.id.clone();
        if own.pictures.contains(&id) { Ok(id) } else { Err(format!("The picture {id} isn't in this collection. Add it to \"pictures\".")) }
    };
    if let Some(id) = fields.text("picture")? {
        let id = of(id, own)?;
        match own.mode {
            Mode::Single => own.single = Some(id),
            Mode::Sun => own.sun.picture = Some(id),
            Mode::Interval => return Err("rhythm.picture only counts for the modes single and sun.".into()),
        }
    }
    if let Some(lights) = fields.get("lights") {
        let lights: BTreeMap<String, Option<String>> = serde_json::from_value(lights.clone())
            .map_err(|_| "rhythm.lights has to be an object like {\"night\": \"<id>\"}.".to_owned())?;
        for (light, id) in lights {
            let light: SunLight = serde_json::from_value(Value::String(light.to_lowercase()))
                .map_err(|_| format!("There is no light {light:?}. There are dawn, morning, noon, golden, sunset and night."))?;
            match id {
                Some(id) => own.sun.swaps.insert(light, of(&id, own)?),
                None => own.sun.swaps.remove(&light),
            };
        }
    }
    Ok(())
}

pub fn put_on_desktop(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let fields = Fields::of(given, "", &["id", "display"])?;
    let id = fields.text("id")?.ok_or("Give the \"id\" of a picture or a collection.")?;
    let display = fields.text("display")?;
    acting(desk, cx, |model, cx| {
        let showing = match (model.picture(id), collection(id, model)) {
            (Some(own), _) => Showing::Picture(own.id.clone()),
            (None, Ok(own)) => Showing::Collection(own.id),
            (None, Err(_)) => return Err(format!("There is no picture and no collection {id:?}. Find it with the tool library.")),
        };
        let on = display.map(|text| {
            let is_it = |own: &&freshcoat_kit::DisplayInfo| own.id == text || own.name.eq_ignore_ascii_case(text);
            let known = || model.displays().iter().map(|own| format!("{:?}", own.name)).collect::<Vec<_>>().join(", ");
            let found = model.displays().iter().find(is_it).map(|own| own.id.clone());
            found.ok_or_else(|| format!("There is no display {text:?}. There are {}.", known()))
        });
        let on = on.transpose()?;
        if !model.set_it(showing.clone(), on.as_deref(), cx) {
            return Err(unsaved(model));
        }
        let title = model.title_of(&showing).unwrap_or_default();
        let place = if on.is_some() { "that display" } else { "every display" };
        Ok(Answer::text(format!("{title:?} is on {place} now. The person can take that back in Freshcoat.")))
    })
}

pub fn delete(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let ids = Fields::of(given, "", &["ids"])?.ids("ids")?.filter(|ids| !ids.is_empty()).ok_or("Give the \"ids\" to delete.")?;
    if ids.len() > MOST_SAVED {
        return Err(format!("{MOST_SAVED} can be deleted in one go. Nothing was deleted."));
    }
    acting(desk, cx, |model, cx| {
        for id in &ids {
            if model.picture(id).is_none() && model.collection(id).is_none() {
                return Err(format!("Nothing was deleted. There is no picture and no collection with the id {id:?}."));
            }
        }
        if !model.put_away(&ids, cx) {
            return Err(unsaved(model));
        }
        let count = ids.len();
        Ok(Answer::text(format!("{count} moved to Recently deleted. The person finds them there for 30 days and can put them back.")))
    })
}
