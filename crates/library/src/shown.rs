//! What the top of the page is about, and what it says about it.

use freshcoat_kit::{DisplayInfo, Mode, PictureID, PictureSlot, Recipe, Showing};
use freshcoat_model::{FilmTile, HomeText, LeftOver, OnNow, Recent, WallpaperModel};
use freshcoat_wall::{MISSING, Words};

use crate::top::{Hold, Sight};

/// One thing at a time, by one rule: what was picked, or else what is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum What {
    /// Nothing of Freshcoat's is on here, and nothing is picked.
    #[default]
    Nothing,
    On,
    Picked,
    /// The last picture is still up, but nothing goes on: what was on is deleted, or Freshcoat leaves the desktop alone.
    Left,
}

impl What {
    /// Picking what is on is the same as picking nothing.
    pub fn of(picked: Option<&Showing>, on: Option<&Showing>, is_there: impl Fn(&Showing) -> bool) -> Self {
        match (picked.filter(|picked| is_there(picked) && Some(*picked) != on), on) {
            (Some(_), _) => Self::Picked,
            (None, Some(on)) if is_there(on) => Self::On,
            (None, Some(_)) => Self::Left,
            (None, None) => Self::Nothing,
        }
    }
}

/// The lines under the name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub line: String,
    pub second: Option<String>,
    /// "golden hour": it ends the second line as long as there is room for it.
    pub light: Option<String>,
    /// The collection the second line names.
    pub from: Option<String>,
    pub is_on: bool,
    pub is_problem: bool,
    pub hold: Hold,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub what: What,
    /// What the buttons and the settings are about.
    pub showing: Option<Showing>,
    /// The display it is about while each has its own. None: all of them.
    pub display: Option<String>,
    pub on: OnNow,
    pub slot: Option<PictureSlot>,
    pub recipe: Option<Recipe>,
    /// "Flow". With `is_sentence` it is a whole sentence, for a page with nothing on.
    pub title: String,
    pub is_sentence: bool,
    pub state: State,
    /// Up to five that come after it.
    pub next: Vec<FilmTile>,
    /// Its photo isn't on this Mac.
    pub is_missing: bool,
    /// "Use Night Rain…", while its shape came along and waits for a yes.
    pub waits: Option<String>,
    /// The first collection, while nothing is on.
    pub first: Option<(String, String)>,
    /// "Slow Halo": what would go on again after Freshcoat was told to leave the desktop alone.
    pub again: Option<String>,
    /// What was up before, and what going back to it is called.
    pub back: Option<(Recent, String)>,
}

pub const NEXT: usize = 5;

impl Shown {
    pub fn picture(&self) -> Option<&PictureID> {
        self.slot.as_ref().map(|slot| &slot.picture)
    }

    /// Only a collection has settings of its own.
    pub fn collection(&self) -> Option<&String> {
        match &self.showing {
            Some(Showing::Collection(id)) => Some(id),
            _ => None,
        }
    }

    /// For what lies over its picture. `plays`: a video moves there.
    pub(crate) fn sight(&self, plays: bool) -> Sight<'_> {
        Sight { recipe: self.recipe.as_ref(), is_missing: self.is_missing, is_left: self.what == What::Left, plays }
    }

    pub fn is_picked(&self) -> bool {
        self.what == What::Picked
    }

    pub fn of(model: &WallpaperModel, picked: Option<&Showing>, chosen: Option<&str>) -> Self {
        let display = is_each(model).then(|| chosen_display(model, chosen).id);
        let running = model.running(display.as_deref());
        let what = What::of(picked, running.map(|running| &running.showing), |showing| model.title_of(showing).is_some());
        let left = model.left_over(display.as_deref()).filter(|_| matches!(what, What::Nothing | What::Left));
        let what = if left.is_some() { What::Left } else { what };
        let on = match (what, picked) {
            (What::Picked, Some(picked)) => model.as_if_on(picked),
            (What::On, _) => model.on_display(display.as_deref()).unwrap_or_default(),
            _ => OnNow::default(),
        };
        let slot = on.now.as_ref().map(|now| now.slot.clone());
        let recipe = slot.as_ref().and_then(|slot| model.recipe(slot));
        let recipe = recipe.or_else(|| left.as_ref()?.look.as_ref().map(|(_, recipe)| recipe.clone()));
        let mut next = model.coming(&on);
        next.truncate(NEXT);
        // Nothing of it comes by itself.
        if what == What::Picked || on.stays() {
            next.iter_mut().for_each(|tile| tile.time = None);
        }
        let mut own = Self { what, showing: on.showing.clone(), display, slot, next, on, ..Self::default() };
        own.is_missing = recipe.as_ref().is_some_and(|recipe| model.is_missing(recipe));
        own.waits = recipe.as_ref().and_then(|recipe| WallpaperModel::use_words(&model.waits_for(recipe)));
        own.recipe = recipe;
        // Going back is for the display Home shows.
        let is_home = own.display.as_ref().is_none_or(|display| *display == model.main_display().id);
        own.back = model.back().filter(|_| is_home).map(|to| (model.back_name(&to), to)).map(|(name, to)| (to, name));
        own.again = model.left_name().map(str::to_owned).filter(|_| matches!(what, What::Nothing | What::Left));
        own.say(left, model);
        own
    }

    fn say(&mut self, left: Option<LeftOver>, model: &WallpaperModel) {
        let place = self.display.as_deref().and_then(|id| model.displays().iter().find(|display| display.id == id));
        let place = place.map(|display| display.name.as_str());
        let picture = self.slot.as_ref().and_then(|slot| model.picture(&slot.picture)).map(|picture| picture.name.clone());
        let picture_name = picture.clone();
        let from = self.collection().and_then(|id| Some((id.clone(), model.collection(id)?.name.clone())));
        if matches!(self.what, What::Nothing | What::Left) {
            let full = || model.collections().iter().filter(|one| !model.usable(one).pictures.is_empty());
            let first = full().find(|one| freshcoat_wall::is_own(&one.id)).or_else(|| full().next());
            self.first = first.map(|one| (one.id.clone(), one.name.clone()));
        }
        match self.what {
            What::Nothing => {
                self.is_sentence = true;
                self.title = match place.filter(|_| model.state().has_something_set()) {
                    Some(place) => format!("Nothing is on {place} yet"),
                    None if model.left_alone_at().is_some() => "Nothing from Freshcoat is on your desktop".into(),
                    None => "Nothing from Freshcoat is on your desktop yet".into(),
                };
                self.state.line = match model.left_alone_at() {
                    Some(since) => HomeText::new(model.zone().clone()).alone(since, model.now()),
                    None => "Freshcoat leaves it alone until you put something on.".into(),
                };
            }
            What::Left if let Some(left) = left => {
                let still = format!("{} is still up", left.whose());
                self.state = match left.alone {
                    Some(since) => {
                        let line = HomeText::new(model.zone().clone()).alone(since, model.now());
                        State { line, second: Some(still), ..State::default() }
                    }
                    None => State { line: format!("Deleted. {still}"), ..State::default() },
                };
                self.title = left.name;
            }
            What::Left => {
                self.is_sentence = true;
                self.title = "No longer in the library".into();
                let place = place.map_or("your desktop".to_owned(), |place| place.to_owned());
                self.state.line = format!("It stays on {place} until you put something else on.");
                self.state.is_on = true;
            }
            What::On => {
                // The name is that of the picture that is up. A collection with nothing in it has only its own.
                let hold = Hold::of(model, self.display.as_deref());
                self.state = State { line: on_line(&self.on, place, model), is_on: true, hold, ..State::default() };
                match (picture, from) {
                    (Some(picture), from) => {
                        self.title = picture;
                        self.state.second = from.as_ref().map(|(_, name)| format!("from {name}"));
                        self.state.light = from.as_ref().and_then(|_| light(&self.on, model)).map(|light| light.to_lowercase());
                        self.state.from = from.map(|(id, _)| id);
                    }
                    (None, _) => {
                        self.title.clone_from(&self.on.title);
                        self.state.line = "There is no picture in it yet, so your desktop stays as it is".into();
                    }
                }
            }
            What::Picked => {
                self.title.clone_from(&self.on.title);
                self.state = self.picked_state(place, model);
            }
        }
        if self.what == What::On && model.displays().is_empty() {
            self.state = State { line: "No display is connected".into(), is_on: false, ..self.state.clone() };
        } else if self.what != What::Picked
            && let Some(problem) = problem(self.display.as_deref(), model)
        {
            self.state = State { line: problem, is_problem: true, ..self.state.clone() };
        } else if self.is_missing && self.what != What::Left {
            let line = match picture_name.filter(|name| *name != self.title) {
                Some(name) => format!("The photo of {name} isn't on this Mac any more"),
                None => MISSING.into(),
            };
            // Nobody wants to stay with that.
            let hold = if self.state.hold == Hold::Stay { Hold::Nothing } else { self.state.hold };
            self.state = State { line, hold, is_problem: true, ..self.state.clone() };
        } else if let Some(lack) = self.recipe.as_ref().and_then(|recipe| model.lack(recipe)).filter(|_| self.what != What::Left) {
            self.state = State { line: lack.line(), is_problem: true, ..self.state.clone() };
        }
    }

    fn picked_state(&self, place: Option<&str>, model: &WallpaperModel) -> State {
        let facts = self.collection().and_then(|id| model.collection(id)).map(|one| Words::facts(&model.usable(one)));
        let Some(showing) = &self.showing else { return State::default() };
        if self.slot.is_none() {
            let second = Some("Click one on its cover to put it in".into());
            return State { line: "There is no picture in it yet".into(), second, ..State::default() };
        }
        // One picture of the collection that is on, while it is up.
        let on = model.on_display(self.display.as_deref());
        let up = on.as_ref().and_then(|on| on.now.as_ref()).map(|now| &now.slot.picture);
        if let (Showing::Picture(id), Some(on), true) = (showing, &on, up.is_some())
            && up == Some(id)
        {
            let from = on.collection.as_ref();
            return State {
                line: on_line(on, place, model),
                second: from.map(|from| format!("from {}", from.name)),
                from: from.map(|from| from.id.clone()),
                is_on: true,
                ..State::default()
            };
        }
        let line = place.map_or("Not on your desktop yet".to_owned(), |place| format!("Not on {place} yet"));
        let elsewhere = Words::on_now(showing, model.state(), model.displays()).filter(|_| place.is_some());
        let homes = match showing {
            Showing::Picture(id) => {
                let has = |one: &&freshcoat_kit::WallpaperCollection| freshcoat_model::members(one).any(|member| member == id);
                let names: Vec<_> = model.collections().iter().filter(has).map(|one| one.name.as_str()).collect();
                (!names.is_empty()).then(|| Words::homes(&names))
            }
            Showing::Collection(_) => None,
        };
        State { line, second: elsewhere.or(facts).or(homes), ..State::default() }
    }
}

/// Whether each display has a wallpaper of its own.
pub fn is_each(model: &WallpaperModel) -> bool {
    model.state().separate && model.displays().len() > 1
}

/// The one you chose, as long as it is connected, or else the main one.
pub fn chosen_display(model: &WallpaperModel, chosen: Option<&str>) -> DisplayInfo {
    let chosen = model.displays().iter().find(|display| Some(display.id.as_str()) == chosen);
    chosen.cloned().unwrap_or_else(|| model.main_display())
}

fn on_line(on: &OnNow, place: Option<&str>, model: &WallpaperModel) -> String {
    let place = place.map_or("On your desktop".to_owned(), |place| format!("On {place}"));
    let stored = on.collection.as_ref().and_then(|one| model.collection(&one.id));
    if stored.is_some_and(|stored| model.is_standing_in(stored)) {
        return format!("{place} while macOS is dark");
    }
    if on.stays() {
        return format!("{place} until you go on");
    }
    let until = on.now.as_ref().and_then(|now| now.until);
    match until.filter(|_| on.mode() != Mode::Single) {
        Some(until) => format!("{place} until {}", HomeText::new(model.zone().clone()).moment(until, model.now())),
        None => format!("{place} until you change it"),
    }
}

/// "Sunset", with the sun.
fn light(on: &OnNow, model: &WallpaperModel) -> Option<String> {
    let is_sun = on.mode() == Mode::Sun;
    is_sun.then(|| model.film(on).into_iter().find(|tile| tile.is_current)).flatten().map(|tile| tile.title)
}

/// What macOS or the engine says about the display, or about another one that should show the same.
fn problem(display: Option<&str>, model: &WallpaperModel) -> Option<String> {
    let of = |id: &str| model.status()?.displays.get(id)?.problem.clone();
    let main = model.main_display();
    if let Some(display) = display {
        return of(display);
    }
    let others = model.displays().iter().filter(|other| other.id != main.id);
    of(&main.id).or_else(|| others.into_iter().find_map(|other| Some(format!("{}: {}", other.name, of(&other.id)?))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(id: &str) -> Showing {
        Showing::Picture(id.into())
    }

    #[test]
    fn the_top_shows_one_thing_by_one_rule() {
        let (a, b, gone) = (picture("a"), picture("b"), picture("gone"));
        let what = |picked, on| What::of(picked, on, |one| *one != picture("gone"));
        assert_eq!(what(None, Some(&a)), What::On);
        assert_eq!(what(Some(&b), Some(&a)), What::Picked);
        assert_eq!(what(Some(&b), None), What::Picked);
        assert_eq!(what(Some(&a), Some(&a)), What::On, "what is on isn't picked");
        assert_eq!(what(Some(&gone), Some(&a)), What::On, "a deleted one isn't picked any more");
        assert_eq!(what(Some(&gone), None), What::Nothing);
        assert_eq!(what(None, Some(&gone)), What::Left);
        assert_eq!(what(Some(&b), Some(&gone)), What::Picked);
        assert_eq!(what(None, None), What::Nothing);
    }
}
