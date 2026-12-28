//! A collection on a wall. A click picks it; pictures, collections and files can be dropped on it.

use std::{cell::Cell, rc::Rc, time::Duration};

use freshcoat_kit::{CollectionID, PictureSlot, Recipe, Rect, Showing, Size};
use freshcoat_model::WallpaperDrag;
use freshcoat_ui::{FADE, Field, Follow, HOVER, Icon, PRESS, SNAPPY, button, context_menu, fg, menu, poster};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, DragMoveEvent, ElementId, ExternalPaths, InteractiveElement, IntoElement, MouseButton,
    MouseMoveEvent, ParentElement, Pixels, StatefulInteractiveElement, Styled, Task, Window, canvas, div, prelude::FluentBuilder, px,
};

use crate::{
    hand::Held,
    hung::Rows,
    moving::{Crowd, Seen, Swap},
    naming::Whose,
    offers::{self, Offer},
    parts::pt,
    plan::Plan,
    shelf::{Cover, Piece},
    text::Words,
    wall::{Did, Face, Wall},
};

/// How long the suggested pictures stay when the pointer has left them.
const OFFERS_STAY: Duration = Duration::from_millis(900);

/// Pictures move when their order changes; the lights of a day never do.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum Tile {
    Light(usize),
    Picture(PictureSlot),
}

/// What a collection's tile remembers between frames.
pub struct CoverState {
    is_hovered: bool,
    /// One of its menus is open: it stays as if you still pointed at it.
    pub(crate) has_menu: bool,
    hover: Follow,
    press: Follow,
    /// Something it would take is held over it.
    is_over: bool,
    drop: Follow,
    /// What would come of it, also while the words leave.
    drop_words: String,
    /// It is in the hand, and here is its gap.
    held: Follow,
    /// The picture the pointer is on, as its place in `Cover::slots`.
    pointed: Option<usize>,
    /// In parts of the tile, so they stay whole while it changes its size.
    pub(crate) tiles: Crowd<Tile, PictureSlot>,
    was: Option<(Vec<PictureSlot>, Option<usize>)>,
    empty: Follow,
    offers: Vec<Offer>,
    /// One was taken, and the pointer hasn't left since: the others stay.
    is_offering: bool,
    leaves: Option<Task<()>>,
    on: Follow,
    can_put_on: Follow,
    picked: Follow,
    dark: Follow,
    pub(crate) facts: Swap<String>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    front: Rect,
}

impl CoverState {
    /// Where its large picture is in the tile.
    pub fn picture_in(&self) -> Rect {
        self.front
    }
}

/// Everything about one in this frame, for the two faces.
pub(crate) struct Look {
    pub id: CollectionID,
    pub cover: Rc<Cover>,
    pub size: Size,
    pub plan: Plan,
    pub tiles: Vec<Seen<Tile, PictureSlot>>,
    pub pointed: Option<usize>,
    pub offers: Vec<(Recipe, bool)>,
    pub drop_words: String,
    pub facts: Vec<(String, f32)>,
    pub hover: f32,
    pub drop: f32,
    pub empty: f32,
    pub on: f32,
    pub put: f32,
    pub picked: f32,
    pub dark: f32,
    pub is_live: bool,
}

pub fn radius(face: Face) -> f32 {
    if face == Face::Home { 14.0 } else { 12.0 }
}

pub(crate) fn name_field(field: Field, face: Face, width: f64) -> Field {
    match face {
        Face::Home => field.poster(name_size(width), poster::WIDE).fit((width * 0.84) as f32),
        Face::Library => field.size(16.0).frameless(),
    }
}

/// The name on Home, for a tile this wide.
pub(crate) fn name_size(width: f64) -> f32 {
    ((width * 0.0627) as f32).clamp(22.0, 44.0)
}

impl Wall {
    pub(crate) fn with_cover(&mut self, id: &str, cx: &mut Context<Self>, change: impl FnOnce(&mut CoverState)) {
        if let Some(cover) = self.covers.get_mut(id) {
            change(cover);
            cx.notify();
        }
    }

    pub(crate) fn render_cover(
        &mut self,
        seen: Seen<Showing, Piece>,
        cover: Rc<Cover>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Seen { key: showing, at, shown, index, .. } = seen;
        let id = cover.collection.id.clone();
        let is_live = index.is_some();
        let is_empty = cover.is_empty();
        let is_picked = self.picked.as_ref() == Some(&showing);
        let is_dragging = cx.has_active_drag();
        let is_sorted = self.is_sorted(&id);
        let is_over_sorted = self.takes_sorted(&id);
        let drop_words = self.drop_words(&cover);
        let is_named = self.memory.renaming.as_ref() == Some(&showing);
        let (face, seed) = (self.face, self.seed);
        let known = self.covers.get(&id);
        let is_offering = is_empty || known.is_some_and(|state| state.is_offering);
        // Not over the pictures you are choosing from.
        let can_put_on = !is_offering && (cover.on.is_none() || self.desk(cx).is_separate(cx));
        let taken = known.map_or(0, |state| state.offers.iter().filter(|offer| offer.is_in(&cover.collection)).count());
        let facts = match (&cover.on, face) {
            _ if is_empty => "Empty. Click one to put it in".to_owned(),
            _ if is_offering => format!("{taken} in it. Click for more"),
            (Some(on), Face::Home) => on.clone(),
            _ => Words::rhythm(&cover.collection),
        };
        let state = self.covers.entry(id.clone()).or_insert_with(|| CoverState {
            is_hovered: false,
            has_menu: false,
            hover: Follow::new(0.0, HOVER),
            press: Follow::new(0.0, PRESS),
            is_over: false,
            drop: Follow::new(0.0, FADE),
            drop_words: String::new(),
            held: Follow::new(0.0, FADE),
            pointed: None,
            tiles: Crowd::default(),
            was: None,
            empty: Follow::new(f32::from(is_empty), FADE),
            offers: Vec::new(),
            is_offering: false,
            leaves: None,
            on: Follow::new(f32::from(cover.on.is_some()), FADE),
            can_put_on: Follow::new(f32::from(can_put_on), FADE),
            picked: Follow::new(f32::from(is_picked), SNAPPY),
            dark: Follow::new(f32::from(cover.has_dark), FADE),
            facts: Swap::new(facts.clone()),
            bounds: Rc::default(),
            front: Rect::default(),
        });
        if !is_dragging {
            state.is_over = false;
        }
        let is_over = state.is_over || is_over_sorted;
        if is_over {
            state.drop_words = drop_words;
        }
        let is_hovered = is_live && !is_dragging && (state.is_hovered || state.has_menu);
        if !is_hovered {
            state.pointed = None;
        }
        for (follow, to) in [
            (&mut state.hover, is_hovered && !is_named),
            (&mut state.drop, is_over && is_live),
            (&mut state.held, is_sorted),
            (&mut state.empty, is_offering),
            (&mut state.on, cover.on.is_some()),
            (&mut state.can_put_on, can_put_on),
            (&mut state.picked, is_picked),
            (&mut state.dark, cover.has_dark),
        ] {
            follow.to(f32::from(to));
        }
        if is_empty && state.offers.is_empty() {
            let fresh = offers::fresh(if face == Face::Home { 5 } else { 4 }, seed);
            state.offers = fresh.into_iter().map(Offer::new).collect();
        }

        // It gives a little when you press it.
        let k = 1.0 - 0.01 * f64::from(state.press.now(window));
        let size = Size::new(at.width * k, at.height * k);
        let pointed = state.pointed.filter(|at| *at < cover.slots.len());
        let plan = Plan::new(&cover, face, size, pointed);
        state.front = plan.front(size);
        let now = (cover.slots.clone(), pointed);
        let slides = state.was.as_ref().is_some_and(|was| *was != now);
        state.was = Some(now);
        let first = usize::from(plan.large.is_some());
        let places = plan.tiles.iter().zip(&cover.slots[first.min(cover.slots.len())..]).enumerate().map(|(index, (place, slot))| {
            let key = if plan.is_one { Tile::Light(index) } else { Tile::Picture(slot.clone()) };
            let share = Rect::new(place.x / size.width, place.y / size.height, place.width / size.width, place.height / size.height);
            (key, share, slot.clone())
        });
        let tiles = state.tiles.follow(places.collect(), slides, window);
        let look = Look {
            tiles,
            pointed,
            offers: state.offers.iter().map(|offer| (offer.recipe.clone(), offer.is_in(&cover.collection))).collect(),
            drop_words: state.drop_words.clone(),
            facts: state.facts.follow(&facts, window),
            hover: state.hover.now(window),
            drop: state.drop.now(window),
            empty: state.empty.now(window),
            on: state.on.now(window),
            put: state.can_put_on.now(window),
            picked: state.picked.now(window),
            dark: state.dark.now(window),
            id: id.clone(),
            cover: cover.clone(),
            size,
            plan: plan.clone(),
            is_live,
        };
        let bounds = state.bounds.clone();
        let held_much = state.held.now(window);
        let field = self.field_of(&Whose::Tile(showing.clone()));
        let body = match face {
            Face::Home => self.home_face(look, field, window, cx),
            Face::Library => self.library_face(look, field, window, cx),
        };
        let probe = canvas(move |place, _, _| bounds.set(place), |_, _, _, _| {}).absolute().inset_0();
        let body = div().relative().w(pt(size.width)).h(pt(size.height)).child(probe).child(body);

        let desk = self.desk(cx);
        let own = || id.clone();
        let (menu_id, lit, hovered, moved, picked) = (own(), showing.clone(), own(), own(), showing.clone());
        let (dragged, filed, dropped, taken) = (own(), own(), own(), own());
        let recipe = cover.slots.first().and_then(|slot| self.model.read(cx).recipe(slot));
        let (model, sorts, sorted) = (self.model.clone(), cx.weak_entity(), own());
        let wall = cx.weak_entity();
        let menu = context_menu("menu", body)
            .items(move |_, cx: &mut App| if is_live { desk.collection(&menu_id, cx) } else { Vec::new() })
            .on_open(move |is_open, _, cx| _ = wall.update(cx, |wall, cx| wall.keep_lit(&lit, is_open, cx)));
        let press = |to: f32| {
            let id = id.clone();
            move |own: &mut Self, cx: &mut Context<Self>| own.with_cover(&id, cx, |cover| cover.press.to(to))
        };
        let (down, up, out) = (press(1.0), press(0.0), press(0.0));
        let high = if face == Face::Home { size.height } else { size.height - Rows::WORDS };
        let gap = (held_much > 0.0).then(|| {
            let gap = div().absolute().left_0().top_0().w(pt(size.width)).h(pt(high)).rounded(px(radius(face)));
            gap.bg(fg().opacity(0.05)).border_1().border_color(fg().opacity(0.16)).opacity(held_much)
        });
        div()
            .id(ElementId::from(own()))
            .absolute()
            .left(pt(at.x + (at.width - size.width) / 2.0))
            .top(pt(at.y + (at.height - size.height) / 2.0))
            .w(pt(size.width))
            .h(pt(size.height))
            .opacity(shown)
            .when(is_live, |el| {
                el.on_hover(cx.listener(move |own, on: &bool, _, cx| own.hovered(&hovered, *on, cx)))
                    .on_mouse_move(cx.listener(move |own, event: &MouseMoveEvent, _, cx| own.point_at(&moved, &plan, event, cx)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |own, _, _, cx| down(own, cx)))
                    .on_mouse_up(MouseButton::Left, cx.listener(move |own, _, _, cx| up(own, cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(move |own, _, _, cx| out(own, cx)))
                    .on_click(cx.listener(move |own, _, _, cx| {
                        // While a name is typed a click beside it only ends that.
                        if own.naming.is_none() {
                            cx.emit(Did::Pick(picked.clone()));
                        }
                    }))
                    .when_some(recipe, |el, recipe| {
                        el.on_drag(WallpaperDrag::Collection(own()), move |_, grip, _, cx| {
                            sorts.update(cx, |wall, cx| wall.begin_sorting(&sorted, cx)).ok();
                            cx.new(|cx| Held::new(recipe.clone(), Vec::new(), 1, grip, &model, cx))
                        })
                    })
                    .on_drag_move(cx.listener(move |own, event: &DragMoveEvent<WallpaperDrag>, _, cx| {
                        // A collection that is sorted knows itself where it goes.
                        let takes = own.sorting.is_none() && *event.drag(cx) != WallpaperDrag::Collection(dragged.clone());
                        own.hold_over(&dragged, takes && event.bounds.contains(&event.event.position), cx);
                    }))
                    .on_drag_move(cx.listener(move |own, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                        own.hold_over(&filed, event.bounds.contains(&event.event.position), cx);
                    }))
                    .on_drop(cx.listener(move |own, drag: &WallpaperDrag, window, cx| own.drop_on(&dropped, drag, window, cx)))
                    .on_drop(cx.listener(move |own, files: &ExternalPaths, _, cx| {
                        let files = files.paths().to_vec();
                        own.model.update(cx, |model, cx| model.take_in(files, Some(&taken), cx)).detach();
                        cx.stop_propagation();
                        cx.notify();
                    }))
            })
            .children(gap)
            .child(div().size_full().opacity(1.0 - held_much).child(menu))
            .into_any_element()
    }

    /// Under everything that hangs while a collection is sorted: it can be let go between the others too.
    pub(crate) fn ground(cx: &mut Context<Self>) -> AnyElement {
        let ground = div().id("sorted over").absolute().inset_0();
        ground.on_drop(cx.listener(|own, _: &WallpaperDrag, window, cx| own.drop_sorted(window, cx))).into_any_element()
    }

    /// It comes from the hand, so there is nothing to fade in.
    pub(crate) fn with_landed(&mut self, showing: &Showing) {
        if let Showing::Collection(id) = showing
            && let Some(cover) = self.covers.get_mut(id)
        {
            cover.held.snap(0.0);
        }
    }

    /// "Drop to add 3", without those that are in it.
    fn drop_words(&self, cover: &Cover) -> String {
        let new = self.hand.ids.iter().filter(|id| !cover.collection.pictures.contains(id)).count();
        match (self.hand.ids.len(), new) {
            (0, _) => "Drop to add".into(),
            (1, 0) => "It is in here already".into(),
            (_, 0) => "All of them are in here".into(),
            (1, _) => "Drop to add it".into(),
            (_, new) => format!("Drop to add {new}"),
        }
    }

    #[cfg(test)]
    pub(crate) fn offers_of(&self, id: &str) -> &[Offer] {
        self.covers.get(id).map_or(&[], |cover| &cover.offers)
    }

    /// A picture of the strip goes in or comes out. The others stay for as long as the pointer is here.
    pub(crate) fn take_offer(&mut self, id: &str, index: usize, cx: &mut Context<Self>) {
        let model = self.model.clone();
        self.with_cover(id, cx, |_| {});
        let Some(cover) = self.covers.get_mut(id) else { return };
        cover.is_offering = true;
        if let Some(offer) = cover.offers.get_mut(index) {
            model.update(cx, |model, cx| offer.turn(id, model, cx));
        }
    }

    fn hovered(&mut self, id: &str, is_hovered: bool, cx: &mut Context<Self>) {
        let own = id.to_owned();
        self.with_cover(id, cx, |cover| {
            cover.is_hovered = is_hovered;
            cover.leaves = None;
        });
        let Some(cover) = self.covers.get_mut(id).filter(|cover| cover.is_offering && !is_hovered) else { return };
        cover.leaves = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(OFFERS_STAY).await;
            this.update(cx, |wall, cx| wall.with_cover(&own, cx, |cover| cover.is_offering = false)).ok();
        }));
    }

    /// "Put it on" and everything else, while you point at it.
    pub(crate) fn cover_actions(&self, look: &Look, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let desk = self.desk(cx);
        let showing = Showing::Collection(look.id.clone());
        let put_on = (look.put > 0.0).then(|| div().opacity(look.put).child(self.put_on_button(&showing, desk.is_separate(cx), cx)));
        let (id, wall) = (look.id.clone(), cx.weak_entity());
        let more = menu("more menu", |_| button("more", "").icon(Icon::Ellipsis).icon_only().small())
            .items(move |_, cx| desk.collection(&id, cx))
            .on_open(move |is_open, _, cx| _ = wall.update(cx, |wall, cx| wall.keep_lit(&showing, is_open, cx)));
        div()
            .id("actions")
            .flex()
            .gap(px(6.0))
            // What is pressed here isn't pressed on the collection.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(put_on)
            .child(more)
    }

    fn point_at(&mut self, id: &str, plan: &Plan, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(cover) = self.covers.get_mut(id) else { return };
        let at = event.position - cover.bounds.get().origin;
        let next = plan.index(f32::from(at.x).into(), f32::from(at.y).into());
        if next != cover.pointed {
            cover.pointed = next;
            cx.notify();
        }
    }

    fn hold_over(&mut self, id: &str, is_over: bool, cx: &mut Context<Self>) {
        if self.covers.get(id).is_some_and(|cover| cover.is_over != is_over) {
            self.with_cover(id, cx, |cover| cover.is_over = is_over);
        }
    }

    /// One picture, all the chosen ones when it is one of them, or everything another collection has.
    fn drop_on(&mut self, id: &str, drag: &WallpaperDrag, window: &Window, cx: &mut Context<Self>) {
        if self.sorting.is_some() {
            return self.drop_sorted(window, cx);
        }
        let ids = match drag {
            WallpaperDrag::Picture(picture) if self.memory.selection.has(picture) => self.memory.chosen(),
            WallpaperDrag::Picture(picture) => vec![picture.clone()],
            WallpaperDrag::Collection(other) if other == id => Vec::new(),
            WallpaperDrag::Collection(other) => return self.add_from(other, id, cx),
        };
        if !ids.is_empty() {
            self.model.update(cx, |model, cx| model.add_from_library(&ids, id, cx));
        }
        cx.notify();
    }

    pub(crate) fn add_from(&mut self, other: &str, into: &str, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            let pictures = model.collection(other).map(|other| model.usable(other).pictures).unwrap_or_default();
            if !pictures.is_empty() {
                model.add_from_library(&pictures, into, cx);
            }
        });
        cx.notify();
    }
}
