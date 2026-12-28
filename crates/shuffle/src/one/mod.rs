//! Shuffle: one picture fills the window, the next one looks in at the edge. To the left is no, to the right is keep.

mod drums;
mod foot;
mod keep;
mod leaf;
mod learned;
mod prints;
mod side;
mod swipe;
mod table;
#[cfg(test)]
mod tests;
mod words;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use freshcoat_film::{Film, Grab, grab};
use freshcoat_kit::{PixelSize, Recipe};
use freshcoat_model::{Detail, Navigator, Route, WallpaperModel, page_frame, picture, tip_on};
use freshcoat_render::{Face, Shot, WallpaperRenderer};
use freshcoat_ui::{FADE, Follow, Presence, SNAPPY, page, tipped};
use gpui::{
    App, AppContext, Context, Entity, ExternalPaths, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels,
    Point, Render, ScrollDelta, ScrollEvent, StatefulInteractiveElement, Styled, Task, TouchPhase, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    Picker, ShuffleWall, TileID, Verdict, WallTile,
    actions::Around,
    ask::{drop_here, take},
    dock::Places,
    flow::Stand,
    paint::shade,
    pickers::Pickers,
};
use drums::Drums;
pub use drums::effect;
use foot::Foot;
use leaf::{Room, edge_place, pile_place};
use prints::Prints;
use swipe::{Fingers, PAUSE, Pull, Swipe};
use table::Table;
use words::Words;

/// A longer frame than this was a hiccup, and nothing jumps because of it.
const LONGEST: f32 = 0.05;
/// While a window is resized its pictures only stretch. So long after that they are drawn anew.
const SETTLES: Duration = Duration::from_millis(220);
/// What a key or a button gives a picture to start with, in widths a second.
const NUDGE: f32 = 1.1;

pub struct ShufflePage {
    around: Around,
    focus: FocusHandle,
    film: Film,
    prints: Entity<Prints>,
    table: Table,
    words: Words,
    foot: Foot,
    swipe: Swipe,
    room: Room,
    /// The window's pixels the pictures are drawn for, and the ones it has had since when.
    pixels: PixelSize,
    resized: (PixelSize, Instant),
    /// Said about this picture while the next one wasn't drawn yet.
    waits: Option<(TileID, Verdict, f32)>,
    /// The pointer is on the pile, and on the picture at the edge.
    over: [bool; 2],
    pickers: Pickers,
    places: Places,
    drop: Presence,
    /// How far up the notices sit.
    lift: Option<Follow>,
    /// Goes when a hand is on the picture.
    calm: Follow,
    drums: Drums,
    /// The drum the mouse was pressed on.
    pressed: Option<usize>,
    /// The picture that is there came back.
    is_undone: bool,
    /// Fingers on the picture and on a drum that may have gone without a word.
    pauses: [Option<Task<()>>; 2],
    began: Instant,
    last_frame: Option<Instant>,
}

impl ShufflePage {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let wall = ShuffleWall::of(&model, false, cx);
        let taste = model.read(cx).taste().clone();
        wall.update(cx, |wall, _| {
            wall.taste = taste;
            wall.arrive(None);
        });
        let mut changes = model.read(cx).shape_changes();
        cx.observe(&model, move |own, model, cx| {
            // Another shape, or one that looks otherwise now.
            if std::mem::replace(&mut changes, model.read(cx).shape_changes()) != changes {
                own.lose_grip();
                own.drums = Drums::new(&model, own.around.wall.read(cx).has_drums, cx);
            }
            cx.notify();
        })
        .detach();
        cx.observe(&navigator, |own, navigator, cx| {
            // It stays as it is under another page, but nobody comes back to what a hand held.
            if *navigator.read(cx).current() != Route::Shuffle {
                own.lose_grip();
                own.waits = None;
            }
            cx.notify();
        })
        .detach();
        cx.observe(&wall, |_, _, cx| cx.notify()).detach();
        let prints = cx.new(|_| Prints::new(model.clone()));
        cx.observe(&prints, |_, _, cx| cx.notify()).detach();
        cx.on_release(|own, cx| own.film.clear(cx)).detach();
        let shelf = model.read(cx).cache().shelf.clone();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let pixels = window_pixels(window);
        let drums = Drums::new(&model, wall.read(cx).has_drums, cx);
        Self {
            around: Around { wall, model, navigator },
            focus,
            film: Film::new(WallpaperRenderer::shared(), shelf),
            prints,
            table: Table::new(),
            words: Words::new(),
            foot: Foot::default(),
            swipe: Swipe::default(),
            room: Room::new(1440.0, 900.0),
            pixels,
            resized: (pixels, Instant::now()),
            waits: None,
            over: [false; 2],
            pickers: Pickers::default(),
            places: Places::default(),
            drop: Presence::new(false, FADE),
            lift: None,
            calm: Follow::new(1.0, FADE),
            drums,
            pressed: None,
            is_undone: false,
            pauses: [None, None],
            began: Instant::now(),
            last_frame: None,
        }
    }

    fn clock(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    /// The next picture, if it is drawn.
    fn next(&self, cx: &Context<Self>) -> Option<Arc<Recipe>> {
        let next = self.around.wall.read(cx).coming().next()?.recipe.clone();
        Some(Arc::new(next)).filter(|next| self.prints.read(cx).is_ready(next))
    }

    /// What a hand still pulls goes to its place, and the hand has nothing to do with what comes next.
    fn lose_grip(&mut self) {
        if self.swipe.cancel() {
            self.table.let_go(0.0);
        }
        self.drums.cancel();
        self.pressed = None;
    }

    /// `speed` is what the hand gave it, in points a second.
    pub fn answer(&mut self, verdict: Verdict, speed: f32, cx: &mut Context<Self>) {
        cx.notify();
        self.lose_grip();
        let Some(next) = self.next(cx) else {
            self.waits = self.tile(cx).map(|tile| (tile.id, verdict, speed));
            let is_in_place = verdict == Verdict::Next && self.room.has_drums;
            return self.table.let_go(if is_in_place { 0.0 } else { speed });
        };
        self.waits = None;
        let model = self.around.model.clone();
        if !self.around.go(cx, |wall, cx| wall.answer(verdict, &model, cx)) {
            return self.table.let_go(speed);
        }
        let wall = self.around.wall.read(cx);
        let kept = wall.before().filter(|_| verdict == Verdict::Keep).and_then(|(tile, _)| wall.picture(tile, model.read(cx)));
        let kept = kept.map(|kept| kept.id.clone());
        // Beside the drums it changes where it is.
        if verdict != Verdict::Next || !self.room.has_drums {
            self.table.send(verdict, &next, kept, speed);
        }
        let tip = if verdict == Verdict::Next { "one/next" } else { "one/swipe" };
        model.update(cx, |model, cx| model.know_tip(tip, cx));
    }

    /// The same without a hand.
    pub fn press(&mut self, verdict: Verdict, cx: &mut Context<Self>) {
        let way = if verdict == Verdict::Keep { NUDGE } else { -NUDGE };
        self.answer(verdict, way * self.room.width, cx);
    }

    pub fn take_back(&mut self, cx: &mut Context<Self>) {
        let model = self.around.model.clone();
        let wall = self.around.wall.read(cx);
        let kept = wall.before().and_then(|(tile, _)| wall.picture(tile, model.read(cx))).map(|kept| kept.id.clone());
        self.waits = None;
        self.lose_grip();
        let Some(verdict) = self.around.go(cx, |wall, cx| wall.take_back(&model, cx)) else { return };
        self.is_undone = true;
        let is_in_place = verdict == Verdict::Next && self.room.has_drums;
        if let Some(one) = self.around.wall.read(cx).one().filter(|_| !is_in_place) {
            self.table.bring_back(verdict, &Arc::new(one.recipe.clone()), kept.as_ref());
        }
        cx.notify();
    }

    // A hand --------------------------------------------------------------------------------------------------------

    fn pulled(&mut self, pull: Pull, cx: &mut Context<Self>) {
        match pull {
            Pull::None => return,
            Pull::To(by) => {
                self.waits = None;
                self.table.hold(by);
            }
            Pull::Gone(0.0, speed) => self.table.let_go(speed),
            Pull::Gone(way, speed) => self.answer(if way > 0.0 { Verdict::Keep } else { Verdict::NotThis }, speed, cx),
        }
        cx.notify();
    }

    fn on_grab(&mut self, grab: Grab, cx: &mut Context<Self>) {
        // Then it is what lies over the picture that is clicked away.
        if matches!(grab, Grab::Down(_)) && self.around.wall.read(cx).picker.is_some() {
            return;
        }
        let (now, point) = (self.clock(), |at: Point<Pixels>| [f32::from(at.x), f32::from(at.y)]);
        let pull = match grab {
            Grab::Down(at) => {
                self.swipe.press(point(at), self.table.off(), now);
                Pull::None
            }
            Grab::Move(at) => self.swipe.drag(point(at), now),
            Grab::Up(_) => self.swipe.release(self.room.width, now),
        };
        self.pulled(pull, cx);
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.around.wall.read(cx).picker.is_some() && !self.swipe.is_held() {
            return;
        }
        let (now, wide, off) = (self.clock(), self.room.width, self.table.off());
        let pull = match event.delta {
            ScrollDelta::Lines(lines) => self.swipe.turn(lines.x * 40.0, now),
            ScrollDelta::Pixels(points) => {
                let fingers = match event.touch_phase {
                    TouchPhase::Started => Fingers::Down,
                    TouchPhase::Moved => Fingers::Move,
                    TouchPhase::Ended | TouchPhase::Cancelled => Fingers::Up,
                };
                self.swipe.scroll(fingers, [points.x.into(), points.y.into()], wide, off, now)
            }
        };
        self.pulled(pull, cx);
        self.pauses[0] = self.swipe.is_held().then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs_f64(PAUSE)).await;
                this.update(cx, |own, cx| {
                    let pull = own.swipe.pause(own.room.width, own.clock());
                    own.pulled(pull, cx);
                })
                .ok();
            })
        });
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (key, with) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        // A text field has them otherwise.
        if !self.focus.is_focused(window) {
            return;
        }
        let is_undo = key == "z" && with.platform && !with.shift && !with.alt && !with.control;
        if with.modified() && !is_undo {
            return;
        }
        let is_open = self.around.wall.read(cx).picker.is_some();
        let verdict = match key {
            "left" => Verdict::NotThis,
            "k" | "enter" => {
                cx.stop_propagation();
                if !event.is_held {
                    self.keep(cx);
                }
                return;
            }
            "right" => Verdict::Keep,
            "space" => Verdict::Next,
            "z" if is_undo => {
                if self.around.wall.read(cx).goes_back_first(self.around.model.read(cx)) {
                    cx.stop_propagation();
                    self.take_back(cx);
                }
                return;
            }
            "up" | "down" if self.room.has_drums => {
                cx.stop_propagation();
                return self.turn_with_keys(if key == "up" { -1 } else { 1 }, cx);
            }
            "escape" if self.room.has_drums && !is_open => {
                cx.stop_propagation();
                return self.open_drums(false, cx);
            }
            "escape" if is_open => {
                cx.stop_propagation();
                return self.around.go(cx, |wall, _| wall.pick(None));
            }
            _ => return,
        };
        cx.stop_propagation();
        // Held down it would throw away pictures nobody looked at.
        if !event.is_held {
            self.press(verdict, cx);
        }
    }

    // Drawing -------------------------------------------------------------------------------------------------------

    /// Everything a frame further, and a wish for the next one if something isn't there yet.
    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = self.last_frame.replace(now).map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32()).min(LONGEST);
        let view = window.viewport_size();
        let has_drums = self.around.wall.read(cx).has_drums;
        self.room = Room { has_drums, ..Room::new(view.width.into(), view.height.into()) };
        self.settle(now, window, cx);
        // The dice may have put up another picture since.
        self.waits = self.waits.filter(|(said_of, ..)| self.tile(cx).is_some_and(|tile| tile.id == *said_of));
        if let Some((_, verdict, speed)) = self.waits.filter(|_| self.next(cx).is_some()) {
            self.answer(verdict, speed, cx);
        }
        let wall = self.around.wall.read(cx);
        let Some(one) = wall.one().map(|one| Arc::new(one.recipe.clone())) else { return };
        let coming: Vec<Arc<Recipe>> = wall.coming().take(ShuffleWall::AHEAD).map(|next| Arc::new(next.recipe.clone())).collect();
        let kept = wall.kept(self.around.model.read(cx)).into_iter().map(|kept| (kept.id.clone(), Arc::new(kept.recipe.clone())));
        let kept: Vec<_> = kept.collect();
        self.table.show(&one, coming.first(), &kept, self.room);
        let (mut large, small) = self.table.wants();
        large.splice(1..1, coming);
        let pixels = self.pixels;
        self.prints.update(cx, |prints, cx| prints.want(&large, &small, pixels, cx));
        self.around.wall.clone().update(cx, |wall, cx| self.drums.show(wall, !std::mem::take(&mut self.is_undone), cx));
        let prints = self.prints.read(cx);
        self.table.step(self.over, prints, dt);
        self.drums.step(self.drum_unit(), dt, cx);
        self.calm.to(f32::from(!self.swipe.is_held()));
        let cards = self.table.cards(prints, &self.words);
        self.film.step(Shot { cards, ..Shot::of(Face::Black) }, 0.0, window_pixels(window), dt, window, cx);
        if self.table.is_moving(self.over) || self.drums.is_moving(self.drum_unit()) {
            window.request_animation_frame();
        } else {
            // Its next move doesn't begin with the time it has rested.
            self.last_frame = None;
        }
    }

    fn settle(&mut self, now: Instant, window: &Window, cx: &mut Context<Self>) {
        let pixels = window_pixels(window);
        if self.resized.0 != pixels {
            self.resized = (pixels, now);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SETTLES).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        if now - self.resized.1 >= SETTLES - Duration::from_millis(20) {
            self.pixels = pixels;
        }
    }

    /// For the lab.
    pub fn report(&mut self) -> String {
        self.film.report()
    }

    fn tile(&self, cx: &Context<Self>) -> Option<WallTile> {
        self.around.wall.read(cx).one().cloned()
    }
}

fn window_pixels(window: &Window) -> PixelSize {
    let (view, scale) = (window.viewport_size(), window.scale_factor());
    let side = |points: Pixels| (f32::from(points) * scale).round().max(1.0) as u32;
    PixelSize::new(side(view.width), side(view.height))
}

impl Render for ShufflePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_current = *self.around.navigator.read(cx).current() == Route::Shuffle;
        // A text field that was left has let go of the keys.
        if is_current && window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
        // Back from the Studio this page was still there. The next visit begins anew.
        if is_current && self.around.wall.read(cx).stays_put {
            self.around.wall.update(cx, |wall, _| wall.stays_put = false);
        }
        self.step(window, cx);
        let room = self.room;
        let picker = self.around.wall.read(cx).picker;
        let own = cx.entity();
        let hand = grab(move |grab, _, cx| own.update(cx, |own, cx| own.on_grab(grab, cx)));
        let hand = hand.when(self.swipe.is_held(), |el| el.cursor_grabbing());
        let calm = self.calm.now(window);
        // Until the first frame is drawn, and where none can be.
        let still = self.tile(cx).filter(|_| !self.film.has_frame());
        let still = still.map(|tile| picture("still", &self.around.model, tile.recipe, Detail::Large).radius(0.0));
        let page_of = (&self.around.model, &self.around.navigator);
        let at = |[left, top, wide, high]: leaf::Place| div().absolute().left(px(left)).top(px(top)).w(px(wide)).h(px(high));
        let edge = at(edge_place(room)).id("edge").cursor_pointer().occlude();
        let edge = edge
            .on_hover(cx.listener(|own, is_over: &bool, _, cx| own.point(1, *is_over, cx)))
            .on_click(cx.listener(|own, _, _, cx| own.press(Verdict::Next, cx)));
        let is_calm = picker.is_none() && !self.swipe.is_held();
        let edge = tip_on("one/next", page_of, tipped(edge, "Another one (space)")).shown(is_calm);
        let open = self.drums.open.at().clamp(0.0, 1.0);
        let foot = self.foot(calm, open, window, cx);
        let panel = self.drum_panel(window, cx);
        let [_, top, _, high] = pile_place(room);
        // Clear of the panel's own row and of the buttons beside it.
        let foot_of_panel = (room.height - 900.0 * self.drum_unit()) / 2.0 + 88.0 * self.drum_unit().max(0.6);
        let foot_of_panel = foot_of_panel.max(foot::UP * room.unit + foot::buttons_high(room.unit) + 10.0);
        let over = match picker {
            Some(Picker::Kept) if room.has_drums => None,
            Some(Picker::Kept) => Some(166.0 * room.unit),
            picker => picker.map(|_| foot_of_panel),
        };
        let panel_top = over.zip(self.places.panel.get()).map(|(over, panel)| over + f32::from(panel.size.height) + 10.0);
        let top_of_foot = if open > 0.5 { self.side_top() } else { self.foot.top(room.unit) };
        let lift = self.lift.get_or_insert(Follow::new(top_of_foot, SNAPPY));
        lift.to(panel_top.unwrap_or(top_of_foot));
        let lift = lift.now(window);
        let stand = move |picker| match picker {
            Picker::Kept if room.has_drums => Stand::Under(top + high + 4.0),
            Picker::Kept => Stand::Over(166.0 * room.unit),
            _ => Stand::Over(foot_of_panel),
        };
        let hold = (open < 1.0 && !room.has_drums).then(|| self.hold_button((1.0 - open) * calm, cx));
        let frame = page_frame(&self.around.model, &self.around.navigator, cx)
            .wash(None)
            .map(|frame| match open > 0.5 {
                // Over the name at the right, clear of the drums.
                true => frame.notice_column_end(lift, room.width - self.right() - self.beside(), self.beside()),
                false => frame.notice_inset(lift),
            })
            .child(div().absolute().inset_0().children(still).children(self.film.has_frame().then(|| self.film.element())))
            .child(div().absolute().top_0().left_0().right_0().h(px(150.0 + 130.0 * open)).child(shade(true, 0.6 + 0.2 * open, 0.0)))
            .child(foot.shade)
            .child(hand)
            .children((!room.has_drums).then_some(edge))
            .children(panel)
            .children(hold)
            .child(foot.words)
            .child(at(pile_place(room)).child(self.pile(calm, cx)))
            .when(picker.is_some(), |el| {
                let around = self.around.clone();
                el.child(div().id("leave-picker").absolute().inset_0().on_click(move |_, _, cx| around.go(cx, |wall, _| wall.pick(None))))
            })
            .children(self.pickers.render(picker, &self.around, &self.places, stand, window, cx));
        if !cx.has_active_drag() {
            self.drop.show(false);
        }
        let held = self.drop.now(window).min(1.0);
        let around = self.around.clone();
        let drop = move |files: &ExternalPaths, _: &mut Window, cx: &mut App| {
            take(files.paths().to_vec(), &around.model, &around.navigator, cx);
        };
        page()
            .id("shuffle-page")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_drag_move::<ExternalPaths>(cx.listener(|own, _, _, cx| {
                own.drop.show(true);
                cx.notify();
            }))
            .on_drop::<ExternalPaths>(drop.clone())
            .child(frame.when(held > 0.0, |el| el.child(drop_here(held, window).on_drop::<ExternalPaths>(drop))))
    }
}

impl ShufflePage {
    fn point(&mut self, at: usize, is_over: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.over[at], is_over) != is_over {
            cx.notify();
        }
    }

    fn open_kept(&mut self, cx: &mut Context<Self>) {
        self.around.go(cx, |wall, _| wall.turn(Picker::Kept));
    }
}
