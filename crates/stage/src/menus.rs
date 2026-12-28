//! What a right click offers on a picture of the timeline, on a light and on a picture of the library.

use freshcoat_kit::{Mode, PictureID, PictureSlot, SunLight};
use freshcoat_model::{Leaving, Like, PhotoInHand, RingItem, Route, TryThis, WallpaperModel, is_swapped};
use freshcoat_ui::{Item, item, line_item};
use gpui::{App, Context, Entity, Point, Window, point, px};

use crate::{
    page::{Scene, StagePage},
    pointing::Look,
};

type Page = Entity<StagePage>;

fn on(page: &Page, f: impl Fn(&mut StagePage, &mut Window, &mut Context<StagePage>) + 'static) -> impl Fn(&mut Window, &mut App) + 'static {
    let page = page.clone();
    move |window, cx| page.update(cx, |own, cx| f(own, window, cx))
}

fn change(
    page: &Page,
    f: impl Fn(&mut WallpaperModel, &str, &mut Context<WallpaperModel>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let page = page.clone();
    move |_, cx| {
        let own = page.read(cx);
        let (model, id) = (own.model.clone(), own.id.clone());
        model.update(cx, |model, cx| f(model, &id, cx));
    }
}

/// Your word on whether a picture is dark.
fn counts_as_dark(page: &Page, id: &str, cx: &App) -> Item {
    let model = page.read(cx).model.read(cx);
    let title = item("Counts as dark");
    let Some(picture) = model.picture(id) else { return title.disabled(true) };
    let measured = model.measured_dark(picture).map_or("", |dark| if dark { ": dark" } else { ": bright" });
    let row = |name: String, counts: Option<bool>| {
        let id = id.to_owned();
        let set = change(page, move |model, _, cx| model.set_counts_as_dark(counts, &id, cx));
        item(name).checked(picture.counts_as_dark == counts).on_pick(set)
    };
    title.more([row(format!("Automatic{measured}"), None), row("Dark".into(), Some(true)), row("Bright".into(), Some(false))])
}

fn studio(page: &Page, id: &str, label: String) -> Item {
    let id = id.to_owned();
    item(label).on_pick(on(page, move |own, _, cx| own.open_studio(&id, cx)))
}

/// New pictures that take after this. None when there is nothing to take after.
pub(crate) fn more_like(page: &Page, words: &'static str, like: Option<Like>) -> Option<Item> {
    let like = like?;
    let open = on(page, move |own, _, cx| {
        let route = Route::Styles(like.clone());
        own.navigator.update(cx, |navigator, cx| navigator.open(route, cx));
    });
    Some(item(words).on_pick(open))
}

fn finishes(page: &Page, photo: freshcoat_kit::PhotoBase, name: String) -> Item {
    item("Finishes").on_pick(on(page, move |own, _, cx| {
        let collection = Some(own.id.clone());
        let in_hand = PhotoInHand { collection, ..PhotoInHand::new(photo.clone(), name.clone()) };
        own.model.update(cx, |model, _| model.photo_in_hand = Some(in_hand));
        own.navigator.update(cx, |navigator, cx| navigator.open(Route::Photo, cx));
    }))
}

impl StagePage {
    pub(crate) fn tile_items(page: &Page, window: &mut Window, cx: &mut App) -> Vec<Item> {
        let own = page.read(cx);
        let Some(scene) = own.scene() else { return Vec::new() };
        let add = || item("Add pictures").on_pick(on(page, |own, _, cx| own.open_library(true, cx)));
        let Some(id) = own.tile_at(window.mouse_position(), &scene) else { return vec![add()] };
        let model = own.model.read(cx);
        let Some(picture) = model.picture(&id) else { return vec![add()] };
        let place = own.tiles.place(&id, &scene).unwrap_or_default();
        let over = point(px(place[0] + place[2] / 2.0), px(place[1]));
        if own.chosen.has(&id) && own.chosen.ids().len() > 1 {
            let take = item(format!("Take {} out of {}", own.chosen.ids().len(), scene.all.name)).hint("⌫");
            let mut rows = vec![
                take.on_pick(on(page, |own, _, cx| own.take_chosen(cx))),
                item("Choose none").on_pick(on(page, |own, _, cx| {
                    own.chosen.clear();
                    cx.notify();
                })),
                line_item(),
            ];
            rows.extend(Leaving::Pictures(own.chosen.ids().to_vec()).rows(&own.model, cx));
            return rows;
        }
        let (try_on, rename, out) = (id.clone(), id.clone(), id.clone());
        let mut rows: Vec<Item> = WallpaperModel::use_item(&own.model, std::slice::from_ref(&id), cx).into_iter().collect();
        rows.extend(own.showing_items(page, &Look::Picture(id.clone()), scene.all.pictures.len() > 1, &scene, cx));
        rows.extend([
            item("Try it on").on_pick(on(page, move |own, window, cx| own.try_on(&try_on, window, cx))),
            studio(page, &id, format!("Change {} in the Studio", picture.name)),
        ]);
        rows.extend(more_like(page, "More like this", Like::picture(&id, model)));
        rows.extend([
            line_item(),
            item("Rename").on_pick(on(page, move |own, window, cx| own.name_picture(rename.clone(), over, window, cx))),
            counts_as_dark(page, &id, cx),
        ]);
        rows.extend(Leaving::Picture(PictureSlot::new(&id)).rows(&own.model, cx));
        rows.extend([
            line_item(),
            item(format!("Take out of {}", scene.all.name))
                .hint("⌫")
                .on_pick(change(page, move |model, from, cx| model.take_out(&out, from, cx))),
            delete(page, &id),
        ]);
        rows
    }

    /// "Show it now" and "Stay with this one", or "Go on" for the one that stays.
    fn showing_items(&self, page: &Page, look: &Look, can_stay: bool, scene: &Scene, cx: &App) -> Vec<Item> {
        let mut rows = Vec::new();
        if !self.is_up(look, scene, cx) {
            let look = look.clone();
            rows.push(item("Show it now").hint("⏎").on_pick(on(page, move |own, _, cx| own.show_it(&look, cx))));
        }
        if scene.stays.as_ref().is_some_and(|stays| stays.is(look)) {
            rows.push(item("Go on").on_pick(on(page, |own, _, cx| own.go_on(cx))));
        } else if can_stay && scene.all.mode != Mode::Single {
            let look = look.clone();
            rows.push(item("Stay with this one").on_pick(on(page, move |own, _, cx| own.stay_with(&look, cx))));
        }
        if !rows.is_empty() {
            rows.push(line_item());
        }
        rows
    }

    pub(crate) fn light_items(page: &Page, window: &mut Window, cx: &mut App) -> Vec<Item> {
        let own = page.read(cx);
        let Some(scene) = own.scene().filter(|scene| !scene.is_empty()) else { return Vec::new() };
        let place = item(format!("Sun times for {}…", own.model.read(cx).place().name))
            .on_pick(on(page, |own, window, cx| own.toggle_place(window, cx)));
        let Some(light) = own.light_at(window.mouse_position(), &scene.frame) else { return vec![place] };
        let (all, model) = (&scene.all, own.model.read(cx));
        let Some(slot) = all.sun_slot(light) else { return vec![place] };
        let (try_on, out) = (slot.clone(), slot.clone());
        // It has to run for that: a light of a collection that isn't on can't stay anywhere.
        let mut rows = own.showing_items(page, &Look::Light(light), scene.is_running, &scene, cx);
        rows.extend([
            item("Try it on").on_pick(on(page, move |own, window, cx| own.try_on_slot(&try_on, window, cx))),
            studio(page, &slot.picture, format!("Change {} in the Studio", crate::look::name_of(model, &slot.picture))),
        ]);
        if let Some(swap) = all.sun.swaps.get(&light) {
            rows.push(counts_as_dark(page, swap, cx));
        }
        rows.extend(Leaving::Picture(out).rows(&own.model, cx));
        let (is_own, is_moved) = (is_swapped(all, light), all.sun.starts.contains_key(&light));
        if is_own || is_moved {
            rows.push(line_item());
        }
        if is_own {
            rows.push(item("Put back").on_pick(change(page, move |model, id, cx| model.put_back(light, id, cx))));
        }
        if is_moved {
            rows.push(item("Standard time").on_pick(on(page, move |own, _, cx| own.set_start(light, None, cx))));
        }
        rows.extend([line_item(), place]);
        rows
    }

    /// `over` is where the panel for a new name stands.
    pub(crate) fn picture_items(page: &Page, id: &PictureID, over: Point<gpui::Pixels>, cx: &App) -> Vec<Item> {
        let own = page.read(cx);
        let (model, Some(scene)) = (own.model.read(cx), own.scene()) else { return Vec::new() };
        let Some(picture) = model.picture(id) else { return Vec::new() };
        let (try_on, rename, out) = (id.clone(), id.clone(), id.clone());
        let mut rows = vec![
            item("Try it on").on_pick(on(page, move |own, window, cx| own.try_on(&try_on, window, cx))),
            studio(page, id, "Change it in the Studio".to_owned()),
        ];
        rows.extend(more_like(page, "More like this", Like::picture(id, model)));
        if let Some(photo) = picture.recipe.photo() {
            rows.push(finishes(page, photo.clone(), picture.name.clone()));
        }
        rows.extend([
            item("Rename").on_pick(on(page, move |own, window, cx| own.name_picture(rename.clone(), over, window, cx))),
            line_item(),
            counts_as_dark(page, id, cx),
            line_item(),
        ]);
        if scene.all.pictures.contains(id) {
            let take = change(page, move |model, from, cx| model.take_out(&out, from, cx));
            rows.push(item(format!("Take out of {}", scene.all.name)).on_pick(take));
        }
        rows.push(delete(page, id));
        rows
    }

    /// For one of macOS's own. `kept` is its picture, once it was used.
    pub(crate) fn mac_items(page: &Page, mac: &str, name: &str, kept: Option<&PictureID>, is_here: bool, cx: &App) -> Vec<Item> {
        let mut rows = Vec::new();
        if is_here {
            let photo = freshcoat_kit::PhotoBase::mac(mac);
            rows.push(finishes(page, photo, name.to_owned()));
        }
        if let Some(kept) = kept {
            rows.push(counts_as_dark(page, kept, cx));
        }
        let scan = page.read(cx).library.scan();
        if is_here && scan.is_some_and(|scan| scan.downloads.contains_key(mac)) {
            let id = mac.to_owned();
            if !rows.is_empty() {
                rows.push(line_item());
            }
            rows.push(item("Remove download").danger().on_pick(on(page, move |own, _, cx| own.remove_download(&id, cx))));
        }
        rows
    }

    pub(crate) fn open_studio(&mut self, id: &str, cx: &mut Context<Self>) {
        let collection = self.id.clone();
        self.model.update(cx, |model, _| model.draft_of(id, Some(&collection)));
        self.navigator.update(cx, |navigator, cx| navigator.open(Route::Studio, cx));
    }

    /// With the collection to flip through. A picture that isn't in it comes alone.
    fn try_on(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(scene), model) = (self.scene(), self.model.read(cx)) else { return };
        let all = if scene.all.pictures.iter().any(|own| own == id) { &scene.all.pictures[..] } else { &[] };
        if let Some(this) = TryThis::picture(id, all.iter().map(String::as_str), model) {
            freshcoat_model::try_on(this, &self.model.clone(), window, cx);
        }
    }

    fn try_on_slot(&mut self, slot: &freshcoat_kit::PictureSlot, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(scene), model) = (self.scene(), self.model.read(cx)) else { return };
        if let Some(this) = TryThis::light(slot, &model.strip(&scene.all), model) {
            freshcoat_model::try_on(this, &self.model.clone(), window, cx);
        }
    }

    /// What a click or a drop in the library brings to a light or to the collection.
    pub(crate) fn use_item(&mut self, item: &RingItem, light: Option<SunLight>, cx: &mut Context<Self>) {
        let Some(scene) = self.scene() else { return };
        let collection = self.id.clone();
        let all = &scene.all;
        self.model.update(cx, |model, cx| {
            let id = model.kept(item, cx);
            match (all.mode, light) {
                (Mode::Sun, Some(light)) if all.sun.swaps.get(&light) == Some(&id) => model.put_back(light, &collection, cx),
                (Mode::Sun, Some(light)) => model.swap_in(light, &id, &collection, cx),
                (Mode::Sun, None) => model.use_in_six_lights(&id, &collection, cx),
                _ if all.pictures.contains(&id) => model.remove(&id, &collection, cx),
                (Mode::Single, _) => model.keep_up(&id, &collection, cx),
                _ => _ = model.add(&[id], &collection, None, cx),
            }
        });
    }
}

fn delete(page: &Page, id: &str) -> Item {
    let id = id.to_owned();
    item("Delete").danger().on_pick(change(page, move |model, _, cx| {
        if let Some(picture) = model.picture(&id).cloned() {
            model.delete_picture(&picture, cx);
        }
    }))
}
