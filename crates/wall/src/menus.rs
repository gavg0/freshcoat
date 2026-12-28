//! What the menus of a wall hold.

use freshcoat_kit::{PictureID, PictureSlot, Showing};
use freshcoat_model::{Leaving, Like, WallpaperModel};
use freshcoat_ui::{Item, item, line_item};
use gpui::{App, Context, Entity, WeakEntity, Window};

use crate::{
    missing::{CHOOSE_AGAIN, choose_again},
    wall::{Face, Wall},
};

/// The wall and the library, for what a row does when it is picked.
#[derive(Clone)]
pub struct Desk {
    pub wall: WeakEntity<Wall>,
    pub model: Entity<WallpaperModel>,
}

/// For everything that puts something on the desktop.
pub const PUT_ON: &str = "Put it on";

impl Desk {
    pub fn go(&self, f: impl Fn(&mut Wall, &mut Window, &mut Context<Wall>) + 'static) -> impl Fn(&mut Window, &mut App) + 'static {
        let wall = self.wall.clone();
        move |window, cx| _ = wall.update(cx, |wall, cx| f(wall, window, cx))
    }

    pub fn change(
        &self,
        f: impl Fn(&mut WallpaperModel, &mut Context<WallpaperModel>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let model = self.model.clone();
        move |_, cx| model.update(cx, |model, cx| f(model, cx))
    }

    /// Whether each display has a wallpaper of its own, so putting one on asks for which.
    pub fn is_separate(&self, cx: &App) -> bool {
        let model = self.model.read(cx);
        model.state().separate && model.displays().len() > 1
    }

    /// Puts a picture or a collection on. With a wallpaper of its own for each display there are the displays to choose from.
    pub fn put_on(&self, showing: &Showing, cx: &App) -> Item {
        if self.is_separate(cx) {
            return item(PUT_ON).more(self.displays(showing, cx));
        }
        let is_on = self.model.read(cx).is_showing(showing);
        let showing = showing.clone();
        item(PUT_ON).disabled(is_on).on_pick(self.go(move |wall, _, cx| wall.put_on(&showing, None, cx)))
    }

    /// One row for each display.
    pub fn displays(&self, showing: &Showing, cx: &App) -> Vec<Item> {
        let model = self.model.read(cx);
        let set = |display: Option<String>| {
            let showing = showing.clone();
            self.go(move |wall, _, cx| wall.put_on(&showing, display.as_deref(), cx))
        };
        let is_on = |display: &str| model.running(Some(display)).is_some_and(|running| running.showing == *showing);
        let row = |display: &freshcoat_kit::DisplayInfo| {
            item(display.name.clone()).checked(is_on(&display.id)).on_pick(set(Some(display.id.clone())))
        };
        let mut rows: Vec<Item> = model.displays().iter().map(row).collect();
        rows.extend([line_item(), item("Every display").on_pick(set(None))]);
        rows
    }

    /// Every collection to put pictures in, with a check on those that have them, and a new one.
    pub fn add(&self, ids: &[PictureID], cx: &App) -> Vec<Item> {
        let collections = self.model.read(cx).collections_in_order();
        let is_one = ids.len() == 1;
        let mut rows: Vec<Item> = collections
            .iter()
            .map(|collection| {
                let has = ids.iter().all(|id| collection.pictures.contains(id));
                let (ids, to) = (ids.to_vec(), collection.id.clone());
                let change = self.change(move |model, cx| match (&ids[..], has) {
                    ([one], true) => model.take_out(one, &to, cx),
                    _ => model.add_from_library(&ids, &to, cx),
                });
                item(collection.name.clone()).checked(has).disabled(has && !is_one).on_pick(change)
            })
            .collect();
        if !rows.is_empty() {
            rows.push(line_item());
        }
        let ids = ids.to_vec();
        rows.push(item("New collection…").on_pick(self.go(move |wall, _, cx| wall.make_collection(ids.clone(), cx))));
        rows
    }

    /// Your word on whether a picture is dark.
    fn dark(&self, id: &str, cx: &App) -> Vec<Item> {
        let model = self.model.read(cx);
        let Some(picture) = model.picture(id) else { return Vec::new() };
        let measured = model.measured_dark(picture).map_or("", |dark| if dark { ": dark" } else { ": bright" });
        let row = |title: String, counts: Option<bool>| {
            let id = id.to_owned();
            let set = self.change(move |model, cx| model.set_counts_as_dark(counts, &id, cx));
            item(title).checked(picture.counts_as_dark == counts).on_pick(set)
        };
        vec![row(format!("Automatic{measured}"), None), row("Dark".into(), Some(true)), row("Bright".into(), Some(false))]
    }

    /// Whether its photo isn't on this Mac any more: it can't be put on, changed or exported.
    pub fn is_missing(&self, id: &str, cx: &App) -> bool {
        let model = self.model.read(cx);
        model.picture(id).is_some_and(|picture| model.is_missing(&picture.recipe))
    }

    /// New pictures that take after this. None when there is nothing to take after.
    fn more_like(&self, words: &'static str, like: Option<Like>) -> Option<Item> {
        let like = like?;
        Some(item(words).on_pick(self.go(move |wall, _, cx| wall.open_styles(&like, cx))))
    }

    fn choose_again(&self, id: &str) -> Item {
        let (id, model) = (id.to_owned(), self.model.clone());
        item(CHOOSE_AGAIN).on_pick(move |_, cx| choose_again(&id, &model, cx))
    }

    /// Those of the chosen ones that can leave as images.
    pub fn there(&self, ids: &[PictureID], cx: &App) -> Vec<PictureID> {
        ids.iter().filter(|id| !self.is_missing(id, cx)).cloned().collect()
    }

    fn export(&self, ids: &[PictureID], cx: &App) -> Vec<Item> {
        let there = self.there(ids, cx);
        if there.is_empty() { Vec::new() } else { Leaving::Pictures(there).rows(&self.model, cx) }
    }

    /// For a button that says "Export" already.
    pub fn export_as(&self, ids: &[PictureID], cx: &App) -> Vec<Item> {
        Leaving::Pictures(self.there(ids, cx)).ways(&self.model, cx)
    }

    pub fn collection(&self, id: &str, cx: &App) -> Vec<Item> {
        let model = self.model.read(cx);
        let Some(collection) = model.collection(id) else { return Vec::new() };
        let is_empty = model.strip(collection).is_empty();
        let own = || id.to_owned();
        let (open, rename, double, dark, gone) = (own(), Showing::Collection(own()), own(), own(), own());
        let dark_only = collection.dark_only;
        let mut rows: Vec<Item> = WallpaperModel::use_item(&self.model, &collection.pictures, cx).into_iter().collect();
        rows.extend((!is_empty).then(|| self.put_on(&Showing::Collection(own()), cx)));
        rows.extend([item("Open").on_pick(self.go(move |wall, _, cx| wall.open_collection(&open, cx)))]);
        rows.extend(self.more_like("More in this style", Like::collection(id, model)));
        rows.extend([
            line_item(),
            item("Rename").on_pick(self.go(move |wall, _, cx| wall.rename(rename.clone(), cx))),
            item("Duplicate").on_pick(self.go(move |wall, _, cx| wall.duplicate(&double, cx))),
            item("Only dark ones in dark mode")
                .checked(dark_only)
                .on_pick(self.change(move |model, cx| model.set_dark_only(!dark_only, &dark, cx))),
        ]);
        if !is_empty {
            rows.extend(Leaving::Collection(own()).rows(&self.model, cx));
        }
        rows.extend([line_item(), item("Delete").danger().on_pick(self.change(move |model, cx| model.delete_collection(&gone, cx)))]);
        rows
    }

    /// The menu of a picture. On one of several chosen ones it is about all of them.
    pub fn picture(&self, id: &str, chosen: &[PictureID], face: Face, cx: &App) -> Vec<Item> {
        self.slot(&PictureSlot::new(id), chosen, face, cx)
    }

    /// The same for a picture in a light of the day, which it keeps as an image.
    pub fn slot(&self, slot: &PictureSlot, chosen: &[PictureID], face: Face, cx: &App) -> Vec<Item> {
        let id = slot.picture.as_str();
        if chosen.len() > 1 && chosen.iter().any(|other| other == id) {
            let count = chosen.len();
            let mut rows = vec![
                item(format!("Add {count} to a collection")).more(self.add(chosen, cx)),
                item("Leave them out").on_pick(self.go(|wall, _, cx| wall.choose(|selection| selection.clear(), cx))),
            ];
            rows.extend(self.export(chosen, cx));
            let delete = item(format!("Delete {count} pictures")).danger().on_pick(self.go(|wall, _, cx| wall.delete_chosen(cx)));
            rows.extend([line_item(), delete]);
            return rows;
        }
        let own = || id.to_owned();
        let (open, try_on, studio, rename, choose, gone) = (own(), own(), own(), own(), own(), own());
        let is_chosen = chosen.iter().any(|other| other == id);
        // In the Library a click only shows it on top.
        let large = if face == Face::Library { "See it large" } else { "Open" };
        let open = item(large).on_pick(self.go(move |wall, _, cx| wall.open_look(&open, false, cx)));
        let is_missing = self.is_missing(id, cx);
        let mut rows = if is_missing {
            vec![self.choose_again(id), open, line_item(), item("Add to a collection").more(self.add(&[own()], cx))]
        } else {
            vec![
                self.put_on(&Showing::Picture(own()), cx),
                open,
                item("Try it on").on_pick(self.go(move |wall, window, cx| wall.try_on(&try_on, window, cx))),
                item("Change it in the Studio").on_pick(self.go(move |wall, _, cx| wall.open_studio(&studio, cx))),
                line_item(),
                item("Add to a collection").more(self.add(&[own()], cx)),
                item("Counts as dark").more(self.dark(id, cx)),
            ]
        };
        if !is_missing {
            // Under the Studio.
            rows.splice(4..4, self.more_like("More like this", Like::picture(id, self.model.read(cx))));
        }
        rows.splice(0..0, WallpaperModel::use_item(&self.model, &[id.to_owned()], cx));
        rows.extend([
            item("Rename").on_pick(self.go(move |wall, _, cx| wall.open_look(&rename, true, cx))),
            item(if is_chosen { "Leave out" } else { "Choose" })
                .on_pick(self.go(move |wall, _, cx| wall.choose(|selection| selection.toggle(&choose), cx))),
        ]);
        if !is_missing {
            rows.extend(Leaving::Picture(slot.clone()).rows(&self.model, cx));
        }
        rows.extend([
            line_item(),
            item("Delete").danger().on_pick(self.change(move |model, cx| model.delete_from_library(std::slice::from_ref(&gone), cx))),
        ]);
        rows
    }

    /// The menu of the large picture.
    pub fn look(&self, id: &str, cx: &App) -> Vec<Item> {
        let rename = item("Rename").on_pick(self.go(|wall, _, cx| wall.rename_look(cx)));
        let mut rows = if self.is_missing(id, cx) {
            vec![self.choose_again(id), line_item(), rename]
        } else {
            let mut rows: Vec<Item> = WallpaperModel::use_item(&self.model, &[id.to_owned()], cx).into_iter().collect();
            rows.extend(self.more_like("More like this", Like::picture(id, self.model.read(cx))));
            rows.extend([item("Counts as dark").more(self.dark(id, cx)), line_item(), rename]);
            rows.extend(Leaving::Picture(PictureSlot::new(id)).rows(&self.model, cx));
            rows
        };
        rows.extend([line_item(), item("Delete").danger().hint("⌘⌫").on_pick(self.go(|wall, _, cx| wall.delete_look(cx)))]);
        rows
    }
}
