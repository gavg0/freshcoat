//! The top of the page: the collection's name and its line on a soft scrim, Put it on, and what else can be done.

use freshcoat_kit::{Showing, WallpaperCollection};
use freshcoat_model::{Leaving, Like, Route, WallpaperModel, tip_on};
use freshcoat_ui::{Icon, Item, fg, item, leading, line_item, menu, poster, poster_width, sans, tipped, touch, wire};
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use crate::{
    bar::{Kind, pill},
    frame::UNDER_TITLE,
    menus::more_like,
    page::{Scene, StagePage},
    parts::swap,
    scrim::scrim,
};

/// Under this width the buttons at the top say it shorter.
pub(crate) const NARROW: f32 = 1240.0;
const LINE: f32 = 15.0;

/// Where the line under the name ends.
fn line_ends(top: f32, size: f32) -> f32 {
    top + size * (0.775 + UNDER_TITLE) + leading(LINE)
}

impl StagePage {
    pub(crate) fn head(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (left, [top, size]) = (scene.frame.left(), scene.frame.title());
        let room = scene.frame.wide - 2.0 * left;
        let line = self.line(scene, cx);
        let name = scene.all.name.clone();
        let ends = poster_width(&name, size, 118.0).min(room);
        let title = match self.naming.as_ref().filter(|_| self.is_naming_title()) {
            Some(naming) => div().w(px(room)).child(naming.field.clone()).into_any_element(),
            None => {
                let (own, now) = touch("title", false, false, window, cx);
                let el = div().id("title").flex().opacity(1.0 - 0.18 * now.hover).child(poster(name, size, 118.0).fit(room));
                tipped(wire(el, &own, false), "Rename")
                    .cursor_text()
                    .on_click(cx.listener(move |own, _, window, cx| own.name_title(size, room, window, cx)))
                    .into_any_element()
            }
        };
        self.title_ends.to(left + ends);
        // Bright pictures need more of it under the words, dark ones hardly any.
        let is_dark = self.on_stage(scene, cx).and_then(|slot| self.model.read(cx).slot_is_dark(&slot));
        if let Some(is_dark) = is_dark {
            self.bright.to(self.needs_scrim(is_dark, cx));
        }
        let scrim = scrim(scene.frame.wide, self.title_ends.now(window), self.bright.now(window));
        let words = div().absolute().left(px(left)).top(px(top)).child(title).child(
            sans(LINE)
                .mt(px(size * UNDER_TITLE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg().opacity(0.92))
                .max_w(px(room))
                .child(swap("line", line.text).key(line.key)),
        );
        let move_it = self.move_button(scene, line_ends(top, size), window, cx);
        div().absolute().inset_0().children(scrim).child(words).children(move_it).into_any_element()
    }

    pub(crate) fn set_control(&mut self, stored: &WallpaperCollection, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let showing = Showing::Collection(stored.id.clone());
        let is_short = window.viewport_size().width < px(NARROW);
        let displays = model.displays().to_vec();
        let (page, is_calm) = (cx.entity(), self.scene().is_some_and(|scene| self.is_calm(&scene)));
        if model.state().separate && displays.len() > 1 {
            let shows = |id: &str| model.running(Some(id)).is_some_and(|running| running.showing == showing);
            let on: Vec<&str> = displays.iter().filter(|display| shows(&display.id)).map(|display| display.name.as_str()).collect();
            let label = match on.as_slice() {
                [] => {
                    let set = menu("set", |open| pill("set-button", "Put it on", Kind::Main).menu(open))
                        .items(move |_, cx| page.read(cx).display_items(cx, &page));
                    return tip_on("stage/set", (&self.model, &self.navigator), set).shown(is_calm).into_any_element();
                }
                [_] if is_short => "On one display".to_owned(),
                [one] => format!("On {one}"),
                _ => "On your desktop".to_owned(),
            };
            return is_on(label, move |_, cx| page.read(cx).display_items(cx, &page));
        }
        if model.is_showing(&showing) {
            let label = if is_short { "In use" } else { "On your desktop" };
            return is_on(label.to_owned(), move |_, _| vec![leave(&page)]);
        }
        let set = pill("set-button", "Put it on", Kind::Main).disabled(model.usable(stored).pictures.is_empty()).on_click(cx.listener(
            move |own, _, _, cx| {
                let showing = Showing::Collection(own.id.clone());
                own.model.update(cx, |model, cx| {
                    model.put_on(showing, None, cx);
                    model.know_tip("stage/set", cx);
                });
            },
        ));
        tip_on("stage/set", (&self.model, &self.navigator), set).shown(is_calm).into_any_element()
    }

    /// Each display, all of them, and none.
    fn display_items(&self, cx: &App, page: &Entity<Self>) -> Vec<Item> {
        let model = self.model.read(cx);
        let showing = Showing::Collection(self.id.clone());
        let set = |on: Option<String>| {
            let (page, showing) = (page.clone(), showing.clone());
            move |_: &mut Window, cx: &mut App| {
                let model = page.read(cx).model.clone();
                model.update(cx, |model, cx| {
                    model.put_on(showing.clone(), on.as_deref(), cx);
                    model.know_tip("stage/set", cx);
                });
            }
        };
        let mut items: Vec<Item> = model
            .displays()
            .iter()
            .map(|display| {
                let shows = model.running(Some(&display.id)).is_some_and(|running| running.showing == showing);
                item(display.name.clone()).checked(shows).on_pick(set(Some(display.id.clone())))
            })
            .collect();
        items.extend([line_item(), item("Every display").on_pick(set(None))]);
        if model.is_showing(&showing) {
            items.push(leave(page));
        }
        items
    }

    pub(crate) fn more(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.entity();
        menu("more", |open| pill("more-button", "More", Kind::More).menu(open))
            .items(move |_, cx| {
                let on = |f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                    let page = page.clone();
                    move |window: &mut Window, cx: &mut App| page.update(cx, |own, cx| f(own, window, cx))
                };
                let (id, model) = (page.read(cx).id.clone(), page.read(cx).model.clone());
                let like = Like::collection(&id, model.read(cx));
                let export = Leaving::Collection(id).rows(&model, cx).into_iter().map(|row| row.icon(Icon::Export));
                let waits = page.read(cx).stored(cx).and_then(|own| WallpaperModel::use_item(&model, &own.pictures, cx));
                let mut rows: Vec<Item> = waits.into_iter().map(|row| row.icon(Icon::Checkmark)).collect();
                rows.extend(more_like(&page, "More in this style", like).map(|row| row.icon(Icon::Grid)));
                rows.extend([
                    item("Rename").icon(Icon::Pencil).on_pick(on(|own, window, cx| {
                        let Some(frame) = own.scene().map(|scene| scene.frame) else { return };
                        own.name_title(frame.title()[1], frame.room(), window, cx);
                    })),
                    item("Duplicate").icon(Icon::Copy).on_pick(on(|own, _, cx| own.duplicate(cx))),
                ]);
                rows.extend(export);
                rows.extend([line_item(), item("Delete").icon(Icon::Trash).danger().on_pick(on(|own, _, cx| own.delete(cx)))]);
                rows
            })
            .into_any_element()
    }

    /// The copy opens in place of this one, so back leads where it led before.
    pub(crate) fn duplicate(&mut self, cx: &mut Context<Self>) {
        let Some(stored) = self.stored(cx) else { return };
        let made = self.model.update(cx, |model, cx| {
            let made = model.duplicate(&stored, cx);
            model.collection(&made.id)?;
            model.show(format!("This is {} now", made.name), cx);
            Some(made.id)
        });
        let Some(made) = made else { return };
        self.navigator.update(cx, |navigator, cx| navigator.replace_top(Route::Collection(made), cx));
    }

    pub(crate) fn delete(&mut self, cx: &mut Context<Self>) {
        let id = self.id.clone();
        self.model.update(cx, |model, cx| model.delete_collection(&id, cx));
        if self.stored(cx).is_none() {
            self.navigator.update(cx, |navigator, cx| navigator.back(cx));
        }
    }
}

fn leave(page: &Entity<StagePage>) -> Item {
    let page = page.clone();
    item("Leave my desktop alone").on_pick(move |_, cx| {
        let model = page.read(cx).model.clone();
        model.update(cx, |model, cx| model.stop(cx));
    })
}

/// The dot of what is on and where it is, with a menu.
fn is_on(label: String, items: impl Fn(&mut Window, &mut App) -> Vec<Item> + 'static) -> AnyElement {
    menu("set", move |open| pill("on", label, Kind::Running).menu(open)).items(items).into_any_element()
}
