//! What a step is called in the menu, behind "Undo".

use freshcoat_kit::{Date, DesktopState, Own, Picture, PictureID, Showing, SunLight, WallpaperCollection};
use freshcoat_render::MacAccent;

use super::{Part, was_never_there};
use crate::{
    HomeText, WallpaperModel,
    model::{desktop::what_is_on, photos::count},
};

/// Longer ones would make the menu as wide as the screen.
const LONGEST: usize = 28;

pub(super) struct Title {
    /// "Delete IMG 4413"
    pub text: String,
    /// What is changed by trying: several of the same in a row are one step.
    pub setting: Option<&'static str>,
}

fn short(name: &str) -> String {
    HomeText::short(name, LONGEST)
}

/// What became of a document, picture or collection.
struct Doc<'a> {
    name: &'a str,
    before: Option<Date>,
    after: Option<Date>,
    created: Date,
}

impl Doc<'_> {
    fn went(&self) -> bool {
        self.before.is_none() && self.after.is_some()
    }

    fn came(&self) -> bool {
        self.before.is_some() && self.after.is_none()
    }

    fn is_new(&self) -> bool {
        self.came() && was_never_there(self.created, self.before)
    }
}

/// "IMG 4413", "3 Pictures", "2 Collections and 14 Pictures"
fn named(pictures: &[&Doc], collections: &[&Doc]) -> String {
    match (pictures, collections) {
        ([one], []) | (_, [one]) => short(one.name),
        (many, []) => count(many.len(), "Picture"),
        ([], many) => count(many.len(), "Collection"),
        (pictures, collections) => format!("{} and {}", count(collections.len(), "Collection"), count(pictures.len(), "Picture")),
    }
}

pub(super) fn title(parts: &[Part], model: &WallpaperModel) -> Title {
    let (mut pictures, mut collections) = (Vec::new(), Vec::new());
    for part in parts {
        match part {
            Part::Picture(before, after) => pictures.push((before.as_ref(), after.as_ref())),
            Part::Collection(before, after) => collections.push((before.as_ref(), after.as_ref())),
            _ => {}
        }
    }
    let doc = |(before, after): &(&Picture, &Picture)| (before.deleted_at, after.deleted_at, after.created_at);
    let shelf = |(before, after): &(&WallpaperCollection, &WallpaperCollection)| (before.deleted_at, after.deleted_at, after.created_at);
    let all = |name, (before, after, created)| Doc { name, before, after, created };
    let docs: Vec<Doc> = pictures.iter().map(|both| all(both.1.name.as_str(), doc(both))).collect();
    let shelves: Vec<Doc> = collections.iter().map(|both| all(both.1.name.as_str(), shelf(both))).collect();
    let of = |is: fn(&Doc) -> bool| {
        let (own, all) = (docs.iter().filter(|doc| is(doc)).collect::<Vec<_>>(), shelves.iter().filter(|doc| is(doc)).collect::<Vec<_>>());
        (!own.is_empty() || !all.is_empty()).then_some((own, all))
    };
    let once = |text: String| Title { text, setting: None };
    if let Some((own, all)) = of(|doc| doc.went()) {
        // As if it had never been there: it was only just added.
        if !own.is_empty() && own.iter().all(|doc| was_never_there(doc.created, doc.after)) {
            return once(format!("Take Out {}", named(&own, &[])));
        }
        return once(format!("Delete {}", named(&own, &all)));
    }
    if let Some((own, all)) = of(|doc| doc.came()) {
        let is_new = own.iter().chain(&all).any(|doc| doc.is_new());
        if let ([], [one]) = (&own[..], &all[..])
            && is_new
        {
            return once(format!("New Collection {}", short(one.name)));
        }
        let what = named(&own, &all);
        // Into a collection that was there.
        let into = if let ([], [(_, one)]) = (&all[..], &collections[..]) { format!(" to {}", short(&one.name)) } else { String::new() };
        return once(if is_new { format!("Add {what}{into}") } else { format!("Put Back {what}") });
    }
    match (&collections[..], &pictures[..]) {
        ([(before, after)], []) => return changed(before, after, model),
        ([one, other], []) => {
            if let Some(text) = moved(one, other, model).or_else(|| moved(other, one, model)) {
                return once(text);
            }
            return once("Change 2 Collections".into());
        }
        ([], [(before, after)]) => {
            let name = short(&after.name);
            return match () {
                () if before.name != after.name => once(format!("Rename {name}")),
                () if before.recipe != after.recipe => once(format!("Change {name}")),
                () => Title { text: format!("Dark or Light for {name}"), setting: Some("dark") },
            };
        }
        ([], []) => {}
        (many, _) => return once(format!("Change {}", count(many.len().max(1), "Collection"))),
    }
    for part in parts {
        return match part {
            Part::Desktop(before, after) => once(desktop(before.state(), after, model)),
            Part::Accent(_, after) => match after.accent.and_then(MacAccent::from_raw_value) {
                Some(accent) => once(format!("Use {}", accent.title())),
                None => once("Use Multicolour".into()),
            },
            Part::Follows(before) => once(if *before { "Accent Stays" } else { "Accent Follows" }.into()),
            Part::Moves(before) => once(if *before { "Stand Still on the Lock Screen" } else { "Move on the Lock Screen" }.into()),
            Part::Order(..) => once("Move Collection".into()),
            Part::Shape { id, before, .. } => {
                let name: &str = Own::checked(id).map_or("shape", |own| own.title());
                once(format!("{} {}", if before.is_some() { "Change" } else { "Add" }, short(name)))
            }
            Part::Picture(..) | Part::Collection(..) => continue,
        };
    }
    once("Change".into())
}

/// One that went out of a collection and into the other, in one go.
fn moved(
    (old, less): &(&WallpaperCollection, &WallpaperCollection),
    (small, more): &(&WallpaperCollection, &WallpaperCollection),
    model: &WallpaperModel,
) -> Option<String> {
    let gone: Vec<&PictureID> = old.pictures.iter().filter(|id| !less.pictures.contains(id)).collect();
    let came = more.pictures.iter().filter(|id| !small.pictures.contains(id)).count();
    (!gone.is_empty() && came > 0).then(|| format!("Move {} to {}", pictures(&gone, model), short(&more.name)))
}

fn pictures(ids: &[&PictureID], model: &WallpaperModel) -> String {
    match ids {
        [one] => model.picture(one).map_or("1 Picture".into(), |picture| short(&picture.name)),
        many => count(many.len(), "Picture"),
    }
}

fn changed(before: &WallpaperCollection, after: &WallpaperCollection, model: &WallpaperModel) -> Title {
    let name = short(&after.name);
    let once = |text: String| Title { text, setting: None };
    let setting = |of: &'static str, text: String| Title { text, setting: Some(of) };
    if before.name != after.name {
        return once(format!("Rename {name}"));
    }
    let came: Vec<&PictureID> = after.pictures.iter().filter(|id| !before.pictures.contains(id)).collect();
    let went: Vec<&PictureID> = before.pictures.iter().filter(|id| !after.pictures.contains(id)).collect();
    let mut lights = SunLight::ALL.into_iter().filter(|light| before.sun.swaps.get(light) != after.sun.swaps.get(light));
    let light = lights.next();
    if before.mode != after.mode && came.is_empty() && went.is_empty() {
        return setting("mode", format!("Rhythm of {name}"));
    }
    if lights.next().is_some() && came.is_empty() && went.is_empty() {
        return once(format!("Lights of {name}"));
    }
    let is_for = |light: &SunLight| came.iter().all(|id| after.sun.swaps.get(light) == Some(*id));
    if let Some(light) = light.filter(|light| went.is_empty() && is_for(light) && before.sun.picture == after.sun.picture) {
        return once(format!("Picture for {}", light.title()));
    }
    match (&came[..], &went[..]) {
        ([], []) => {}
        (came, []) => return once(format!("Add {} to {name}", pictures(came, model))),
        ([], went) => return once(format!("Take {} out of {name}", pictures(went, model))),
        _ => return once(format!("Change the Pictures of {name}")),
    }
    if before.pictures != after.pictures {
        return once(format!("Sort {name}"));
    }
    for (is_it, of) in [(before.interval.minutes != after.interval.minutes, "interval"), (before.interval != after.interval, "order")] {
        if is_it {
            return setting(of, format!("Rhythm of {name}"));
        }
    }
    if before.sun.picture != after.sun.picture {
        return once(format!("Picture for {name}"));
    }
    if let Some(light) = SunLight::ALL.into_iter().find(|light| before.sun.starts.get(light) != after.sun.starts.get(light)) {
        return setting("start", format!("Time of {}", light.title()));
    }
    if before.single != after.single {
        let own = after.single.as_ref().and_then(|id| model.picture(id));
        return once(own.map_or(format!("Picture of {name}"), |own| format!("Show {}", short(&own.name))));
    }
    if before.dark_only != after.dark_only {
        return setting("dark only", format!("Dark Pictures of {name}"));
    }
    once(format!("Change {name}"))
}

fn desktop(before: &DesktopState, after: &DesktopState, model: &WallpaperModel) -> String {
    let all = |state: &DesktopState| -> Vec<Showing> {
        let own = state.displays.values().filter(|_| state.separate).filter_map(|memory| memory.running.as_ref());
        own.chain(state.shared.iter().filter(|_| !state.separate)).map(|running| running.showing.clone()).collect()
    };
    let (old, new) = (all(before), all(after));
    if !after.has_something_set() {
        return "Leave the Desktop Alone".into();
    }
    if before.separate != after.separate {
        // Only the switch, when what each had goes on.
        let own = |id: &String| before.displays.get(id).and_then(|memory| memory.running.as_ref());
        let mut each = after.displays.iter().filter_map(|(id, memory)| Some((id, memory.running.as_ref()?)));
        let is_kept = each.all(|(id, running)| Some(running) == own(id).or(before.shared.as_ref()));
        let goes_on = |running: &&freshcoat_kit::Running| before.displays.values().any(|memory| memory.running.as_ref() == Some(running));
        if after.separate && is_kept {
            return "One for Each Display".into();
        }
        if !after.separate && after.shared.as_ref().is_some_and(|shared| goes_on(&shared)) {
            return "The Same on Every Display".into();
        }
    }
    let stays = |state: &DesktopState| {
        let each = state.displays.values().filter(|_| state.separate).filter_map(|memory| memory.running.as_ref());
        each.chain(state.shared.iter().filter(|_| !state.separate)).filter(|running| running.stays.is_some()).count()
    };
    if old == new && stays(before) != stays(after) {
        let name = new.first().and_then(|showing| model.title_of(showing)).map(short).unwrap_or_default();
        return if stays(after) > 0 { format!("Stay with One of {name}") } else { format!("Go On with {name}") };
    }
    if let Some(name) = new.iter().find(|showing| !old.contains(showing)).and_then(|showing| model.title_of(showing)) {
        return format!("Set {}", short(name));
    }
    if what_is_on(before) == what_is_on(after) { "Skip" } else { "Change the Desktop" }.into()
}
