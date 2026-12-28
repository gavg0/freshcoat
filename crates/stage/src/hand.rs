//! What the mouse holds: a picture on its way into the timeline, along it or out of it, the start of a light, or the
//! pointer of the day. Files from Finder are held by macOS and land the same way.

use freshcoat_kit::{PictureID, SunLight, WallpaperCollection};
use freshcoat_model::RingItem;
use gpui::{
    AnyElement, Context, CursorStyle, DispatchPhase, IntoElement, Modifiers, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Styled, Window, canvas,
};

pub(crate) use crate::lift::{Face, Goal, Lift};
use crate::{
    day::{self, StartDrag},
    frame::{Frame, LABELS, OVER_LABELS},
    page::{Scene, StagePage, item_of},
    pile::Pile,
};

/// Left, top, width and height.
pub(crate) type Place = [f32; 4];

pub(crate) enum Held {
    Tile(PictureID),
    /// A tile of the library. One that has to be downloaded first can only be clicked.
    Library {
        item: RingItem,
        face: Face,
        is_here: bool,
    },
    Handle(StartDrag),
    /// And the light it was pressed on, for a click.
    Pointer(Option<SunLight>),
}

pub(crate) struct Hold {
    pub what: Held,
    from: Point<Pixels>,
    pub at: Point<Pixels>,
    /// It went far enough to be more than a click.
    pub moves: bool,
    /// Where the thing lay when it was taken.
    place: Place,
    /// The first or the second click in a row, and the keys that were down.
    clicks: usize,
    keys: Modifiers,
}

impl Hold {
    pub fn new(what: Held, at: Point<Pixels>, place: Place) -> Self {
        Self { what, from: at, at, moves: false, place, clicks: 1, keys: Modifiers::default() }
    }

    pub fn clicked(mut self, clicks: usize, keys: Modifiers) -> Self {
        (self.clicks, self.keys) = (clicks, keys);
        self
    }
}

const FAR: f32 = 5.0;
/// This far over the timeline a picture has left it.
const OUT: f32 = 36.0;

pub(crate) fn minute_at(frame: &Frame, x: Pixels) -> f32 {
    ((f32::from(x) - frame.left()) / frame.room() * day::DAY).clamp(0.0, day::DAY - 1.0)
}

impl StagePage {
    pub(crate) fn hold(&mut self, hold: Hold, cx: &mut Context<Self>) {
        self.hold = Some(hold);
        self.pointing.stop();
        cx.notify();
    }

    /// The pictures that are out of their places while they are held.
    pub(crate) fn lifted_ids(&self) -> Vec<PictureID> {
        match self.hold.as_ref().filter(|hold| hold.moves).map(|hold| &hold.what) {
            Some(Held::Tile(id)) => self.with_it(id),
            Some(Held::Library { item: RingItem::Picture(id), .. }) if self.gap.is_some() => vec![id.clone()],
            _ => Vec::new(),
        }
    }

    /// All that are chosen, when this is one of them.
    fn with_it(&self, id: &PictureID) -> Vec<PictureID> {
        if self.chosen.has(id) { self.chosen.ids().to_vec() } else { vec![id.clone()] }
    }

    pub(crate) fn is_dragging(&self) -> bool {
        self.files.is_some() || self.hold.as_ref().is_some_and(|hold| hold.moves)
    }

    fn moved(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(scene) = self.scene() else { return };
        let Some(hold) = &mut self.hold else { return };
        hold.at = at;
        if !hold.moves {
            let far = (f32::from(at.x - hold.from.x)).hypot(f32::from(at.y - hold.from.y));
            let is_picture = matches!(hold.what, Held::Tile(_) | Held::Library { .. });
            if far < if is_picture { FAR } else { 3.0 } || matches!(hold.what, Held::Library { is_here: false, .. }) {
                return;
            }
            hold.moves = true;
            self.stand_still(cx);
            self.lift_up(cx);
        }
        let minute = minute_at(&scene.frame, at.x);
        match self.hold.as_mut().map(|hold| &mut hold.what) {
            Some(Held::Handle(drag)) => {
                let start = drag.moved(minute);
                self.track.hold_start(drag.index, start);
            }
            Some(Held::Pointer(_)) => {
                (self.light, self.pointed_light) = (None, None);
                self.track.point_at(minute, &scene, self.model.read(cx).now());
            }
            _ => {}
        }
        cx.notify();
    }

    /// Nobody else heard the mouse while something was held.
    fn mouse_is_at(&mut self, at: Point<Pixels>) {
        for mouse in [&mut self.tiles.mouse, &mut self.track.mouse, &mut self.spare.mouse, &mut self.library.mouse] {
            *mouse = mouse.map(|_| at);
        }
    }

    fn lift_up(&mut self, cx: &mut Context<Self>) {
        let Some(hold) = &self.hold else { return };
        let face = match &hold.what {
            Held::Tile(id) => self.model.read(cx).picture(id).map_or(Face::Empty, |picture| Face::Recipe(Box::new(picture.recipe.clone()))),
            Held::Library { face, .. } => face.clone(),
            _ => return,
        };
        let (place, from) = (hold.place, hold.from);
        let pile = match &hold.what {
            Held::Tile(id) => self.pile_of(id, cx),
            _ => Pile::default(),
        };
        self.point(None);
        self.lift = Some(Lift::new(face, pile, place, from));
    }

    fn pile_of(&self, id: &PictureID, cx: &mut Context<Self>) -> Pile {
        let all = self.with_it(id);
        let model = self.model.read(cx);
        let under = all.iter().filter(|other| *other != id).filter_map(|other| model.picture(other)).take(2);
        let under = under.map(|picture| picture.recipe.clone()).collect();
        Pile::new(all.len(), under, &self.model.clone(), cx)
    }

    /// Escape, or the collection changed under the hand: everything goes back, and letting go does nothing any more.
    pub(crate) fn cancel_hold(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(hold) = self.hold.take() else { return false };
        let is_pointer = matches!(hold.what, Held::Pointer(_));
        if let Some(lift) = &mut self.lift {
            lift.go(match hold.what {
                Held::Tile(id) => Goal::Slot(id),
                _ => Goal::Back(hold.place),
            });
        }
        (self.gap, self.drop_light) = (None, None);
        self.track.let_go();
        if hold.moves && is_pointer {
            self.rest_pointer(cx);
        }
        cx.notify();
        true
    }

    fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hold) = self.hold.take() else { return };
        self.mouse_is_at(hold.at);
        let (gap, light) = (self.gap.take(), self.drop_light.take());
        let id = self.id.clone();
        let goal = match hold.what {
            Held::Tile(tile) if !hold.moves => return self.press_tile(tile, hold.clicks, hold.keys, cx),
            Held::Library { item, .. } if !hold.moves => return self.click_shelf(item, window, cx),
            Held::Tile(tile) if self.chosen.has(&tile) => self.let_go_of_all(tile, gap, cx),
            Held::Tile(tile) => match gap {
                Some(gap) => {
                    if self.model.update(cx, |model, cx| model.place_picture(&tile, &id, gap, cx)) {
                        self.tiles.land(&tile, gap);
                        self.know_row(cx);
                    }
                    self.to_its_place(tile, cx)
                }
                None => {
                    self.model.update(cx, |model, cx| model.take_out(&tile, &id, cx));
                    let goal = self.to_its_place(tile.clone(), cx);
                    if matches!(goal, Goal::Away) {
                        self.tiles.forget(&tile);
                        self.know_row(cx);
                    }
                    goal
                }
            },
            Held::Library { item, .. } => match (light, gap) {
                (Some(light), _) => {
                    let picture = self.model.update(cx, |model, cx| {
                        let picture = model.kept(&item, cx);
                        model.swap_in(light, &picture, &id, cx);
                        picture
                    });
                    let shows = |all: WallpaperCollection| all.sun_slot(light).is_some_and(|slot| slot.picture == picture);
                    if self.stored(cx).is_some_and(shows) { Goal::Away } else { Goal::Back(hold.place) }
                }
                (None, Some(gap)) => {
                    let picture = self.model.update(cx, |model, cx| {
                        let picture = model.kept(&item, cx);
                        model.place_picture(&picture, &id, gap, cx).then_some(picture)
                    });
                    match picture {
                        Some(picture) => {
                            self.tiles.land(&picture, gap);
                            Goal::Slot(picture)
                        }
                        None => Goal::Back(hold.place),
                    }
                }
                (None, None) => Goal::Back(hold.place),
            },
            Held::Handle(drag) => {
                if let Some((index, minute)) = self.track.let_go().filter(|(_, minute)| *minute != drag.start) {
                    let light = SunLight::ALL[index];
                    let start = self.scene().map(|scene| scene.day.start(light, minute));
                    self.set_start(light, start, cx);
                    self.model.update(cx, |model, cx| model.know_tip("stage/day", cx));
                }
                return cx.notify();
            }
            Held::Pointer(light) => {
                if hold.moves {
                    self.rest_pointer(cx);
                } else if let Some(light) = light {
                    self.press_light(light, hold.clicks, cx);
                }
                return cx.notify();
            }
        };
        if let Some(lift) = &mut self.lift {
            lift.go(goal);
        }
        cx.notify();
    }

    /// The one under the hand flies there, and the others come up beside it.
    fn let_go_of_all(&mut self, tile: PictureID, gap: Option<usize>, cx: &mut Context<Self>) -> Goal {
        let all = self.chosen.ids().to_vec();
        match gap {
            Some(gap) if self.place_several(&all, gap, cx) => {
                for (offset, id) in all.iter().enumerate() {
                    if *id == tile { self.tiles.land(id, gap + offset) } else { self.tiles.arrive(id, gap + offset) }
                }
                self.know_row(cx);
            }
            None if self.take_several(&all, cx) => all.iter().for_each(|id| self.tiles.forget(id)),
            _ => {}
        }
        self.to_its_place(tile, cx)
    }

    /// Into the row, unless it isn't in the collection any more.
    fn to_its_place(&self, tile: PictureID, cx: &Context<Self>) -> Goal {
        let model = self.model.read(cx);
        let is_in = model.collection(&self.id).is_some_and(|stored| model.usable(stored).pictures.contains(&tile));
        if is_in { Goal::Slot(tile) } else { Goal::Away }
    }

    fn know_row(&self, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| model.know_tip("stage/row", cx));
    }

    /// Where what is held would land, and the row scrolls on by itself while it is held near one of its ends.
    pub(crate) fn settle_hand(&mut self, scene: &Scene, window: &mut Window, _: &mut Context<Self>) {
        let held = self.hold.as_ref().filter(|hold| hold.moves && matches!(hold.what, Held::Tile(_) | Held::Library { .. }));
        let at = held.map(|hold| hold.at).or(self.files);
        (self.gap, self.drop_light) = (None, None);
        let Some(at) = at else { return };
        let (y, frame) = (f32::from(at.y), scene.frame);
        let top = if scene.is_sun() { frame.floor() - frame.track() } else { frame.ceiling() };
        if y < top - OUT {
            // Files come in at the end wherever they are let go.
            self.gap = (self.files.is_some() && !scene.is_sun()).then_some(scene.all.pictures.len());
            return;
        }
        if scene.is_sun() {
            // The pictures without a light lie under the hours: one that is let go there stays there.
            let is_back = frame.under > 0.0 && y > frame.floor() + OVER_LABELS + LABELS + 4.0;
            if !is_back && !scene.is_empty() && self.hold.is_some() | self.files.is_some() {
                self.drop_light = Some(day::light_at(minute_at(&frame, at.x), &self.track.shown));
            }
            return;
        }
        let lifted = match held.map(|hold| &hold.what) {
            Some(Held::Tile(id)) => self.with_it(id),
            Some(Held::Library { item: RingItem::Picture(id), .. }) => vec![id.clone()],
            _ => Vec::new(),
        };
        let count = scene.all.pictures.iter().filter(|id| !lifted.contains(id)).count() + 1;
        self.tiles.pull(at, count, scene, window);
        self.gap = Some(self.tiles.gap_at(at, count, scene));
    }

    /// Hears the mouse for as long as something is held, wherever it goes.
    pub(crate) fn hands(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = cx.entity();
        let closed = self.hold.as_ref().is_some_and(|hold| hold.moves);
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if closed {
                    window.set_window_cursor_style(CursorStyle::ClosedHand);
                }
                let own = page.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || own.read(cx).hold.is_none() {
                        return;
                    }
                    own.update(cx, |own, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            own.moved(event.position, cx);
                        } else {
                            // The button came up over another app.
                            own.let_go(window, cx);
                        }
                        if own.is_dragging() {
                            cx.stop_propagation();
                        }
                    });
                });
                let own = page.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left && own.read(cx).hold.is_some() {
                        own.update(cx, |own, cx| own.let_go(window, cx));
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    pub(crate) fn lifted(&mut self, scene: &Scene, window: &mut Window, _: &mut Context<Self>) -> Option<AnyElement> {
        let slot = self.lift.as_ref()?.landing().map(|id| self.tiles.place(id, scene));
        let is_out = self.gap.is_none() && self.hold.as_ref().is_some_and(|hold| matches!(hold.what, Held::Tile(_)));
        let hand = self.hold.as_ref().map(|hold| hold.at);
        self.draw_lift(scene, slot, hand, is_out, window)
    }

    /// What a light would show if you let go now.
    pub(crate) fn held_over(&self, light: SunLight) -> Option<Face> {
        let hold = self.hold.as_ref().filter(|hold| hold.moves && self.drop_light == Some(light))?;
        if let Held::Library { face, .. } = &hold.what { Some(face.clone()) } else { None }
    }

    /// Whether what is held is, or would become, the picture all six lights are made of.
    pub(crate) fn is_main_held(&self, scene: &Scene) -> bool {
        let Some(main) = scene.all.sun_picture() else { return true };
        self.is_held(&item_of(main))
    }

    pub(crate) fn is_held(&self, item: &RingItem) -> bool {
        let is_it = |hold: &Hold| match &hold.what {
            Held::Tile(id) => item_of(id) == *item,
            Held::Library { item: other, .. } => other == item,
            _ => false,
        };
        self.hold.as_ref().is_some_and(|hold| hold.moves && is_it(hold))
    }
}

#[cfg(test)]
pub(crate) mod tests;
