//! The picture that was kept, in your hands: a sheet of glass is pulled over it, and drops of colour fall into it.

mod fall;
mod look;
mod view;

use std::sync::Arc;

use freshcoat_film::Grab;
use freshcoat_kit::Recipe;
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Bend, Face, Passage, Strip, Way};
use freshcoat_ui::{Follow, Motion};
use gpui::{Context, Entity, EventEmitter, Pixels, Point, SharedString, Window};

use self::{
    fall::{Fall, Soak},
    look::{DROPS, Look, OWN},
};
use crate::{
    mine::Mine,
    scene::{Ask, Said, Scene, Tick},
    words::Scale,
};

const LINE: &str = "Pull the glass across. Drop a colour in.";
/// How far the glass is at first, and where it goes to once and back when nobody touches it.
const BEGINS: f32 = 0.55;
const SWAYS: f32 = 0.24;
const SWAY: Motion = Motion::Ease(1.0);
const JUMPS: Motion = Motion::EaseOut(0.22);
/// What it does by itself, in seconds after nobody has touched it: away, back, another colour, and its own again.
const ITSELF: [f32; 4] = [0.7, 1.7, 2.9, 5.6];
/// The drop that shows itself.
const SHOWN: usize = 1;
/// Moved less than this it was a click, in points.
const MOVED: f32 = 5.0;
const TOLD: Motion = Motion::Ease(0.3);
const GONE: Motion = Motion::Ease(0.16);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hand {
    Glass,
    /// Where it was pressed, until it has moved.
    Drop(Option<[f32; 2]>),
}

/// A drop at its place.
struct Hung {
    over: Follow,
    /// Round the one whose colours are in the picture.
    ring: Follow,
    there: Follow,
}

impl Hung {
    fn new(is_chosen: bool) -> Self {
        let quick = Motion::EaseOut(0.12);
        let there = Follow::new(1.0, Motion::Spring { response: 0.4, damping: 0.7 });
        Self { over: Follow::new(0.0, quick), ring: Follow::new(f32::from(is_chosen), Motion::Ease(0.3)), there }
    }

    fn parts(&mut self) -> [&mut Follow; 3] {
        [&mut self.over, &mut self.ring, &mut self.there]
    }
}

pub struct Yours {
    mine: Entity<Mine>,
    look: Look,
    /// The colours that are in it, and those that somebody dropped in last.
    chosen: usize,
    picked: Option<usize>,
    /// The left part of the window that is under glass. It trails a little when somebody presses beside its edge.
    glass: f32,
    trails: Follow,
    held: Option<Hand>,
    rail: [Hung; DROPS],
    falls: Vec<Fall>,
    /// The drop that is back at its place in this frame.
    returned: Option<usize>,
    soak: Option<Soak>,
    /// What fell while that one still spreads, and where.
    wish: Option<(usize, [f32; 2])>,
    /// Seconds nobody has touched it for, and how much of `ITSELF` is through.
    waits: (f32, usize),
    has_moved_glass: bool,
    over: Follow,
    told: Follow,
    pointer: Option<[f32; 2]>,
    scale: Scale,
}

impl EventEmitter<Ask> for Yours {}

impl Yours {
    pub fn new(_: Entity<WallpaperModel>, mine: Entity<Mine>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::new(mine.read(cx).now());
        Self {
            mine,
            look,
            chosen: OWN,
            picked: None,
            glass: BEGINS,
            trails: Follow::new(0.0, JUMPS),
            held: None,
            rail: std::array::from_fn(|index| Hung::new(index == OWN)),
            falls: Vec::new(),
            returned: None,
            soak: None,
            wish: None,
            waits: (0.0, 0),
            has_moved_glass: false,
            over: Follow::new(0.0, Motion::EaseOut(0.12)),
            told: Follow::new(0.0, TOLD),
            pointer: None,
            scale: Scale::new(1440.0, 900.0),
        }
    }

    /// Where the edge is seen, in shares of the window.
    fn edge(&self) -> f32 {
        (self.glass + self.trails.at()).clamp(0.0, 1.0)
    }

    fn put_glass(&mut self, to: f32, motion: Option<Motion>) {
        let to = to.clamp(0.0, 1.0);
        if let Some(motion) = motion {
            self.trails = Follow::new(self.edge() - to, motion);
            self.trails.to(0.0);
        }
        self.glass = to;
    }

    fn grabbed(&mut self, grab: Grab, cx: &mut Context<Self>) {
        match grab {
            Grab::Down(at) if self.told.target() > 0.0 => {
                self.take([at.x.into(), at.y.into()]);
                self.tell(cx);
            }
            Grab::Move(at) if self.held.is_some() => self.pull([at.x.into(), at.y.into()], cx),
            Grab::Up(_) if self.held.is_some() => self.let_go(cx),
            _ => return,
        }
        cx.notify();
    }

    fn take(&mut self, at: [f32; 2]) {
        // A colour that only showed itself still goes again.
        if self.waits.1 < 3 {
            self.waits.1 = ITSELF.len();
        }
        if let Some(index) = view::drop_at(at, self.scale) {
            self.held = Some(Hand::Drop(Some(at)));
            self.falls.push(Fall::take(index, view::home(index, self.scale), at));
        } else {
            self.held = Some(Hand::Glass);
            self.has_moved_glass = true;
            self.put_glass(at[0] / self.scale.width, Some(JUMPS));
        }
    }

    fn pull(&mut self, at: [f32; 2], cx: &mut Context<Self>) {
        match &mut self.held {
            Some(Hand::Glass) => {
                self.put_glass(at[0] / self.scale.width, None);
                self.tell(cx);
            }
            Some(Hand::Drop(from)) => {
                if from.is_some_and(|from| (at[0] - from[0]).hypot(at[1] - from[1]) > MOVED) {
                    *from = None;
                }
                if let Some(fall) = self.falls.last_mut().filter(|_| from.is_none()) {
                    fall.pull(at);
                }
            }
            None => {}
        }
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        let scale = self.scale;
        if let Some(Hand::Drop(pressed)) = self.held.take()
            && let Some(fall) = self.falls.last_mut().filter(|fall| fall.is_held())
        {
            if pressed.is_some() {
                fall.fly(view::middle(scale));
            } else if view::is_over_picture(fall.at(), scale) {
                fall.sink();
            } else {
                return fall.give_back(view::home(fall.index, scale));
            }
            (self.picked, self.waits.1) = (Some(fall.index), ITSELF.len());
        }
        self.tell(cx);
    }

    /// Shows itself: the drop goes the way a click sends it.
    fn drop_by_itself(&mut self, index: usize) {
        let home = view::home(index, self.scale);
        let mut fall = Fall::take(index, home, home);
        fall.fly(view::middle(self.scale));
        self.falls.push(fall);
    }

    fn show(&mut self, dt: f32) {
        let (waits, next) = &mut self.waits;
        *waits += dt;
        if self.held.is_some() || ITSELF.get(*next).is_none_or(|at| *waits < *at) {
            return;
        }
        *next += 1;
        match *next {
            1 => self.put_glass(SWAYS, Some(SWAY)),
            2 => self.put_glass(BEGINS, Some(SWAY)),
            3 => self.drop_by_itself(SHOWN),
            _ => self.drop_by_itself(OWN),
        }
    }

    /// The colour under the drops, from its first pool to the edges of the window. One after the other, and only the newest waits.
    fn wet(&mut self, dt: f32) {
        let scale = self.scale;
        let share = |at: [f32; 2]| [at[0] / scale.width, at[1] / scale.height];
        for fall in &mut self.falls {
            if fall.lands() {
                self.wish = Some((fall.index, share(fall.at())));
            }
        }
        let held = self.falls.iter().find(|fall| fall.is_held() && view::is_over_picture(fall.at(), scale));
        let held = held.map(|fall| (fall.index, share(fall.at())));
        if let Some(soak) = self.soak.as_mut().filter(|soak| !soak.has_fallen()) {
            let own = |wish: &(usize, [f32; 2])| wish.0 == soak.index;
            if let Some((_, at)) = self.wish.filter(own) {
                (soak.at, self.wish) = (at, None);
                soak.fall();
            } else {
                let pool = held.filter(own);
                soak.pool(pool.is_some());
                soak.at = pool.map_or(soak.at, |(_, at)| at);
            }
        }
        match &mut self.soak {
            Some(soak) => {
                if self.wish.is_some() || held.is_some_and(|(index, _)| index != soak.index) {
                    soak.hurry();
                }
                soak.step(dt);
                if soak.is_through() {
                    self.chosen = soak.index;
                }
                if soak.is_through() || soak.is_dry() {
                    self.soak = None;
                }
            }
            None => {
                if let Some((index, at)) = self.wish.take().filter(|(index, _)| *index != self.chosen) {
                    let mut soak = Soak::new(index, at);
                    soak.fall();
                    self.soak = Some(soak);
                } else if let Some((index, at)) = held.filter(|(index, _)| *index != self.chosen) {
                    self.soak = Some(Soak::new(index, at));
                }
            }
        }
        self.returned = self.falls.iter().find(|fall| fall.is_returning() && fall.is_over()).map(|fall| fall.index);
        self.falls.retain(|fall| !fall.is_over());
    }

    fn hang(&mut self, dt: f32) {
        // It goes round the next one as soon as that has fallen in.
        let chosen = self.soak.as_ref().filter(|soak| soak.has_fallen()).map_or(self.chosen, |soak| soak.index);
        let pointed = self.pointer.filter(|_| self.held.is_none()).and_then(|at| view::drop_at(at, self.scale));
        for (index, hung) in self.rail.iter_mut().enumerate() {
            let is_away = self.falls.iter().any(|fall| fall.index == index && !fall.has_sunk());
            hung.over.to(f32::from(pointed == Some(index)));
            hung.ring.to(f32::from(chosen == index));
            if is_away {
                hung.there.snap(0.0);
            } else if self.returned == Some(index) {
                hung.there.snap(1.0);
            }
            hung.there.to(f32::from(!is_away));
            hung.parts().into_iter().for_each(|follow| _ = follow.step(dt));
        }
    }

    /// What somebody has made of it.
    fn made(&self) -> Arc<Recipe> {
        if self.picked.is_none() && !self.has_moved_glass {
            return self.look.own().clone();
        }
        self.look.picture(self.picked.unwrap_or(OWN), self.glass > 0.5)
    }

    fn tell(&mut self, cx: &mut Context<Self>) {
        let made = self.made();
        if made != self.mine.read(cx).now() {
            self.mine.update(cx, |mine, _| mine.change(made));
        }
    }

    fn face(&self, drop: usize) -> Face {
        let edge = self.edge();
        let strip = |has_glass: bool, left: f32, right: f32| {
            let recipe = self.look.picture(drop, has_glass);
            (right > left).then_some(Strip { recipe, left, right, shift: 0.0, comes: 1.0, from_above: false })
        };
        if edge <= 0.0 || edge >= 1.0 {
            return Face::Picture(self.look.picture(drop, edge >= 1.0));
        }
        Face::Strips(Box::new(Face::Black), [strip(true, 0.0, edge), strip(false, edge, 1.0)].into_iter().flatten().collect())
    }

    /// Another one may have been kept since, on the page before.
    fn catch_up(&mut self, cx: &mut Context<Self>) {
        let now = self.mine.read(cx).now();
        if now != self.made() {
            self.look = Look::new(now);
            (self.chosen, self.picked, self.glass, self.has_moved_glass) = (OWN, None, BEGINS, false);
        }
    }
}

impl Scene for Yours {
    fn enter(&mut self, _: bool, _: &mut Window, cx: &mut Context<Self>) {
        self.catch_up(cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.chosen = self.picked.unwrap_or(OWN);
        if self.waits.1 < ITSELF.len() {
            (self.waits, self.glass) = ((0.0, 0), if self.has_moved_glass { self.glass } else { BEGINS });
        }
        (self.held, self.soak, self.wish, self.pointer) = (None, None, None, None);
        self.falls.clear();
        self.trails.snap(0.0);
        self.told.snap(0.0);
        self.mine.update(cx, |mine, cx| mine.settle(cx));
    }

    fn step(&mut self, tick: &Tick, _: &mut Window, cx: &mut Context<Self>) -> Said {
        self.scale = Scale::new(tick.view.width.into(), tick.view.height.into());
        if tick.is_told && self.told.target() == 0.0 {
            self.catch_up(cx);
        }
        self.told.to_with(f32::from(tick.is_told), if tick.is_told { TOLD } else { GONE });
        if !tick.is_told && self.held.is_some() {
            self.let_go(cx);
        }
        if tick.is_on {
            self.show(tick.dt);
        }
        let is_over = self.held == Some(Hand::Glass) || self.pointer.is_some_and(|at| view::is_on_edge(at, self.edge(), self.scale));
        self.over.to(f32::from(is_over && !matches!(self.held, Some(Hand::Drop(_)))));
        [&mut self.told, &mut self.trails, &mut self.over].into_iter().for_each(|follow| _ = follow.step(tick.dt));
        self.falls.iter_mut().for_each(|fall| fall.step(tick.dt));
        self.wet(tick.dt);
        self.hang(tick.dt);
        let (title, line) = self.first_words();
        let change = self.soak.as_ref().map(|soak| Passage { to: self.face(soak.index), way: Way::Soak, done: soak.done(), at: soak.at });
        let hung = self.rail.iter().flat_map(|hung| [&hung.over, &hung.ring, &hung.there]);
        let is_moving = [&self.told, &self.trails, &self.over].into_iter().chain(hung).any(Follow::is_moving);
        Said {
            title,
            line,
            face: self.face(self.chosen),
            change,
            catches: false,
            bend: Bend::default(),
            pace: 1.0,
            button: Some("Continue".into()),
            top: 0.0,
            is_moving: is_moving || self.soak.is_some() || self.wish.is_some() || !self.falls.is_empty(),
        }
    }

    fn first_words(&self) -> (Vec<SharedString>, SharedString) {
        (vec!["Make it".into(), "yours".into()], LINE.into())
    }

    fn point(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        self.pointer = at.map(|at| [at.x.into(), at.y.into()]);
        cx.notify();
    }

    fn is_held(&self) -> bool {
        self.held.is_some()
    }
}

#[cfg(test)]
mod tests;
