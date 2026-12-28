use freshcoat_kit::{CollectionID, Mode, PictureID, Showing};
use freshcoat_model::{TryThis, WallpaperModel};
use gpui::{App, Entity};

use crate::{
    selection::{Key, LibrarySteps, PictureSelection},
    shelf::Filter,
};

/// Where you are on a wall. It lives as long as the page, so coming back from a collection or the Studio finds the same place.
#[derive(Default)]
pub struct Memory {
    pub filter: Filter,
    pub selection: PictureSelection,
    pub renaming: Option<Showing>,
    /// Something new that has to come into view.
    pub target: Option<Showing>,
    /// The picture that fills the window, and whether it does already: it grows out of its tile.
    look: Option<PictureID>,
    pub is_look_open: bool,
    /// Counts up with every picture that is opened, so one that is still on its way back into its tile can turn round.
    opened: usize,
    pub is_renaming_look: bool,
    /// The pictures as they are shown, for the arrow keys and shift.
    order: Vec<PictureID>,
    /// Where the open picture is among them, or was before it left the filter.
    place: usize,
}

impl Memory {
    pub fn look(&self) -> Option<&PictureID> {
        self.look.as_ref()
    }

    /// Nothing is chosen and no picture is large, so a key means the page.
    pub fn is_idle(&self) -> bool {
        self.selection.is_empty() && self.look.is_none()
    }

    pub fn opened(&self) -> usize {
        self.opened
    }

    pub fn order(&self) -> &[PictureID] {
        &self.order
    }

    pub fn set_order(&mut self, order: Vec<PictureID>) {
        self.selection.keep(&order);
        self.order = order;
        self.keep_place();
    }

    /// A picture, with its neighbours to flip through.
    pub fn to_try(&self, id: &str, model: &WallpaperModel) -> Option<TryThis> {
        const NEAR: usize = 30;
        let index = self.order.iter().position(|other| other == id).unwrap_or(0);
        let around = self.order.iter().skip(index.saturating_sub(NEAR)).take(index.min(NEAR) + NEAR + 1);
        TryThis::picture(id, around.map(String::as_str).filter(|other| *other != id), model)
    }

    /// The chosen ones in the order they are shown in.
    pub fn chosen(&self) -> Vec<PictureID> {
        self.order.iter().filter(|id| self.selection.has(id)).cloned().collect()
    }

    fn show(&mut self, collection: &str, rename: bool) {
        let made = Showing::Collection(collection.to_owned());
        self.target = Some(made.clone());
        if rename {
            self.renaming = Some(made);
        }
    }

    // The large picture -----------------------------------------------------------------------------------------------

    pub fn open(&mut self, id: &str, rename: bool) {
        // The second click of a double-click.
        if self.look.as_deref() == Some(id) && self.is_look_open {
            return;
        }
        self.opened += 1;
        self.is_look_open = false;
        self.set_look(Some(id.to_owned()));
        self.is_renaming_look = rename;
    }

    pub fn step(&mut self, by: isize) {
        let Some(look) = self.look.as_ref().filter(|_| self.is_look_open) else { return };
        if let Some(next) = LibrarySteps::step(look, by, &self.order, self.place).filter(|next| next != look) {
            self.go_to(next);
        }
    }

    pub fn go_to(&mut self, next: PictureID) {
        self.is_renaming_look = false;
        self.target = Some(Showing::Picture(next.clone()));
        self.set_look(Some(next));
    }

    /// Back into its tile. The wall forgets it with `closed` once it is there.
    pub fn close(&mut self) {
        if self.look.is_some() && self.is_look_open {
            self.is_renaming_look = false;
            self.is_look_open = false;
        }
    }

    pub fn closed(&mut self) {
        if !self.is_look_open {
            self.set_look(None);
        }
    }

    /// Without the way back into the tile: the page goes somewhere else.
    pub fn drop_look(&mut self) {
        self.is_look_open = false;
        self.is_renaming_look = false;
        self.set_look(None);
    }

    /// The open picture can go with the Undo of an import, and what is being named with the Undo of making it.
    pub fn drop_missing(&mut self, model: &WallpaperModel) {
        if self.look.as_ref().is_some_and(|look| model.picture(look).is_none()) {
            self.drop_look();
        }
        if self.renaming.as_ref().is_some_and(|renaming| model.title_of(renaming).is_none()) {
            self.renaming = None;
        }
    }

    fn set_look(&mut self, look: Option<PictureID>) {
        self.look = look;
        self.keep_place();
    }

    fn keep_place(&mut self) {
        if let Some(index) = self.look.as_ref().and_then(|look| self.order.iter().position(|id| id == look)) {
            self.place = index;
        }
    }

    // Keys and what they do -------------------------------------------------------------------------------------------

    /// Whether the wall took the key. `is_repeat`: it is only still held down.
    pub fn press(&mut self, key: Key, is_repeat: bool, model: &Entity<WallpaperModel>, cx: &mut App) -> bool {
        // Held a moment too long, it would go through the library.
        if key == Key::Delete && is_repeat {
            return true;
        }
        self.drop_missing(model.read(cx));
        if self.look.is_some() {
            match key {
                Key::Escape => self.close(),
                Key::Left | Key::Up => self.step(-1),
                Key::Right | Key::Down => self.step(1),
                Key::Delete => self.delete_look(model, cx),
                Key::All => {}
            }
            return true;
        }
        match key {
            Key::Escape if !self.selection.is_empty() => self.selection.clear(),
            Key::All if !self.order.is_empty() => self.selection.all(&self.order),
            Key::Delete if !self.selection.is_empty() => self.delete_selection(model, cx),
            _ => return false,
        }
        true
    }

    /// What couldn't be deleted stays chosen.
    pub fn delete_selection(&mut self, model: &Entity<WallpaperModel>, cx: &mut App) {
        let mut ids = self.chosen();
        model.update(cx, |model, cx| model.delete_from_library(&ids, cx));
        ids.retain(|id| model.read(cx).picture(id).is_some());
        self.selection.keep(&ids);
    }

    /// The next one takes its place, so you can go on looking.
    pub fn delete_look(&mut self, model: &Entity<WallpaperModel>, cx: &mut App) {
        let Some(look) = self.look.clone().filter(|_| self.is_look_open) else { return };
        let Some(picture) = model.read(cx).picture(&look).cloned() else { return };
        model.update(cx, |model, cx| model.delete_picture(&picture, cx));
        if model.read(cx).picture(&look).is_some() {
            return;
        }
        match LibrarySteps::after(&look, &self.order, self.place) {
            Some(next) => self.go_to(next),
            None => self.drop_look(),
        }
    }

    /// The copy comes into view, unless it couldn't be saved.
    pub fn duplicate(&mut self, id: &str, model: &Entity<WallpaperModel>, cx: &mut App) -> Option<CollectionID> {
        let made = model.update(cx, |model, cx| {
            let collection = model.collection(id).cloned()?;
            let made = model.duplicate(&collection, cx).id;
            model.collection(&made).is_some().then_some(made)
        })?;
        self.show(&made, false);
        Some(made)
    }

    /// A new collection with these, on the wall and waiting for its name. When it couldn't be saved, or none of its pictures
    /// could, that was said and you stay where you are.
    pub fn make_collection(&mut self, ids: Vec<PictureID>, model: &Entity<WallpaperModel>, cx: &mut App) -> Option<CollectionID> {
        if !ids.is_empty() && ids.iter().all(|id| model.read(cx).picture(id).is_none()) {
            return None;
        }
        let made = model.update(cx, |model, cx| model.new_collection("New collection", ids, Mode::Interval, cx));
        model.read(cx).collection(&made.id)?;
        self.selection.clear();
        self.drop_look();
        self.show(&made.id, true);
        Some(made.id)
    }
}
