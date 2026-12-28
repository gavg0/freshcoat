//! Try on, for pages that can't reach the crate that shows its panel.

use std::rc::Rc;

use freshcoat_kit::{Mode, PictureID, PictureSlot, Recipe, Shuffler};
use gpui::{App, Entity, Global, Window};

use crate::WallpaperModel;

type Session = Rc<dyn Fn(TryThis, &Entity<WallpaperModel>, &mut Window, &mut App)>;

struct TryOnSession(Session);

impl Global for TryOnSession {}

/// What to try on, and what you can flip through while looking.
#[derive(Clone, Debug, PartialEq)]
pub struct TryThis {
    pub recipe: Recipe,
    pub name: String,
    /// None while it isn't in the library.
    pub picture: Option<PictureID>,
    /// Names and recipes, in their order. `recipe` shows first: in its place when it is one of them, else before them.
    pub others: Vec<(String, Recipe)>,
}

impl TryThis {
    pub fn new(recipe: Recipe, name: impl Into<String>) -> Self {
        Self { recipe, name: name.into(), picture: None, others: Vec::new() }
    }

    /// Finds out itself what it is: a picture of the library with those of its collection around it, the Studio's draft, or
    /// something new.
    pub fn recipe(recipe: &Recipe, model: &WallpaperModel) -> Self {
        if let Some(picture) = model.picture_like(recipe) {
            let mut holding = model.collections().iter().filter(|collection| collection.pictures.contains(&picture.id));
            let others = holding.next().map(|collection| looks(collection.pictures.iter().map(String::as_str), model));
            return Self {
                picture: Some(picture.id.clone()),
                others: others.unwrap_or_default(),
                ..Self::new(recipe.clone(), &picture.name)
            };
        }
        let drafted = model.draft.as_ref().filter(|draft| draft.recipe == *recipe).map(|draft| draft.name.clone());
        Self::new(recipe.clone(), drafted.filter(|name| !name.is_empty()).unwrap_or_else(|| Shuffler::name(recipe, None)))
    }

    /// A picture of the library among others of it.
    pub fn picture<'a>(id: &str, others: impl IntoIterator<Item = &'a str>, model: &WallpaperModel) -> Option<Self> {
        let picture = model.picture(id)?;
        let others = looks(others, model);
        Some(Self { picture: Some(id.to_owned()), others, ..Self::new(picture.recipe.clone(), &picture.name) })
    }

    /// A collection, from the picture it would show now or from `first`.
    pub fn collection(id: &str, first: Option<&str>, model: &WallpaperModel) -> Option<Self> {
        let collection = model.usable(model.collection(id)?);
        let mut pictures: Vec<PictureID> = Vec::new();
        for slot in model.strip(&collection) {
            if !pictures.contains(&slot.picture) {
                pictures.push(slot.picture);
            }
        }
        if collection.mode == Mode::Single {
            pictures = collection.pictures.clone();
        }
        let up = model.slot_now(&collection).map(|slot| slot.picture);
        let first = first.map(str::to_owned).or(up).filter(|first| pictures.contains(first)).or(pictures.first().cloned())?;
        Self::picture(&first, pictures.iter().map(String::as_str), model)
    }

    /// One light of a day, with the others to flip through: "Ember Pour, golden hour". A swapped picture has its own name.
    pub fn light(slot: &PictureSlot, day: &[PictureSlot], model: &WallpaperModel) -> Option<Self> {
        let look = |slot: &PictureSlot| {
            let (picture, recipe) = (model.picture(&slot.picture)?, model.recipe(slot)?);
            let light = slot.light.filter(|_| recipe != picture.recipe);
            let name = light.map_or_else(|| picture.name.clone(), |light| format!("{}, {}", picture.name, light.title().to_lowercase()));
            Some((name, recipe))
        };
        let (name, recipe) = look(slot)?;
        let is_whole = model.picture(&slot.picture).is_some_and(|picture| picture.recipe == recipe);
        let mut others: Vec<(String, Recipe)> = Vec::new();
        for (name, recipe) in day.iter().filter_map(look) {
            if !others.iter().any(|(_, there)| *there == recipe) {
                others.push((name, recipe));
            }
        }
        Some(Self { picture: is_whole.then(|| slot.picture.clone()), others, ..Self::new(recipe, name) })
    }
}

fn looks<'a>(ids: impl IntoIterator<Item = &'a str>, model: &WallpaperModel) -> Vec<(String, Recipe)> {
    ids.into_iter().filter_map(|id| model.picture(id)).map(|picture| (picture.name.clone(), picture.recipe.clone())).collect()
}

/// The shell says once at start-up who shows a try-on.
pub fn set_try_on(cx: &mut App, session: impl Fn(TryThis, &Entity<WallpaperModel>, &mut Window, &mut App) + 'static) {
    cx.set_global(TryOnSession(Rc::new(session)));
}

/// Shows a picture on the real desktop with the panel to keep it or go back. What Try on buttons call.
pub fn try_on(this: TryThis, model: &Entity<WallpaperModel>, window: &mut Window, cx: &mut App) {
    match cx.try_global::<TryOnSession>().map(|session| session.0.clone()) {
        Some(session) => session(this, model, window, cx),
        None => model.update(cx, |model, cx| model.try_on(&this.recipe, None, cx)),
    }
}

/// The same for whoever only knows the recipe: see [`TryThis::recipe`].
pub fn try_on_recipe(recipe: &Recipe, model: &Entity<WallpaperModel>, window: &mut Window, cx: &mut App) {
    let this = TryThis::recipe(recipe, model.read(cx));
    try_on(this, model, window, cx);
}
