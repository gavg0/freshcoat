//! Scene 5: a day with the sun, which is pulled along its arc, or a rhythm, whose pictures lie in a ring round a clock.

mod dial;
mod path;
mod sunlit;
mod view;

use std::sync::Arc;

use freshcoat_film::Grab;
use freshcoat_kit::{IntervalSetup, Recipe, SunLight};
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Bend, Card, Face, Print, Way};
use freshcoat_ui::{Follow, Motion, motion::smoothstep};
use gpui::{Bounds, Context, Entity, EventEmitter, Pixels, SharedString, Window, point, px, size};

use self::{
    dial::{Dial, way},
    path::{Path, Spot},
    sunlit::Sunlit,
};
use super::{reel::Reel, starter};
use crate::{
    desk::{mac_time, menu_bar::HIGH},
    mine::Mine,
    scene::{Ask, Room, Said, Scene, Tick},
    words::{self, Scale},
};

const TITLE: [&str; 2] = ["The rest", "runs itself"];
/// In the ring, after what was kept here.
const OTHERS: [&str; 12] = [
    "starter-copper-sheet",
    "starter-blue-sheets",
    "starter-petrol",
    "starter-rose-metal",
    "starter-golden-pour",
    "starter-jade",
    "starter-ember-pour",
    "starter-night-chrome",
    "starter-last-light",
    "starter-pilot-light",
    "starter-wet-asphalt",
    "starter-reeded-sheets",
];

/// The sun's whole way, in seconds, and how far it goes by itself.
const SUNS: f32 = 9.5;
const EVENING: f32 = 0.985;
/// Seconds for a picture when the hand goes by itself, and how many it goes on for.
const BEATS: f32 = 1.05;
const GOES_ON: f32 = 7.0;
/// When nobody has touched anything for so long the switch turns once.
const TURNS: f32 = 6.0;
const TOLD: Motion = Motion::Ease(0.3);
const GONE: Motion = Motion::Ease(0.16);
const ROUND: Motion = Motion::Spring { response: 0.85, damping: 0.92 };
/// To where somebody pressed.
const JUMPS: Motion = Motion::EaseOut(0.2);
const CHANGES: f32 = 0.95;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Runs {
    /// By itself, for so many seconds more.
    On(f32),
    Held,
    Rests,
}

pub struct Day {
    model: Entity<WallpaperModel>,
    mine: Entity<Mine>,
    lit: Sunlit,
    lights: Vec<Arc<Recipe>>,
    pool: Vec<Arc<Recipe>>,
    setup: IntervalSetup,
    is_clock: bool,
    /// Where the sun is on its way, and the clock in minutes since this morning's midnight. Each of them trails a little when
    /// somebody presses beside it.
    sun: f32,
    minutes: f32,
    trails: Follow,
    runs: Runs,
    /// How fast it runs just now, of its speed.
    speed: Follow,
    /// Seconds since anybody could touch it. None: somebody has.
    waits: Option<f32>,
    round: Follow,
    /// How many pictures the ring has, on the way from one rhythm to the next, and how far the hand still is from its place.
    count: Follow,
    turned: Follow,
    over: Follow,
    down: Follow,
    told: Follow,
    reel: Reel,
    shown: Option<Arc<Recipe>>,
    next: Option<Arc<Recipe>>,
    cards: Vec<Card>,
    pointer: Option<[f32; 2]>,
    scale: Scale,
}

impl EventEmitter<Ask> for Day {}

impl Day {
    pub fn new(model: Entity<WallpaperModel>, mine: Entity<Mine>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        mac_time::read_again();
        cx.observe(&mine, |_, _, cx| cx.notify()).detach();
        let lit = Sunlit::new(&model.read(cx).schedule(), model.read(cx).now());
        let setup = IntervalSetup::new(30);
        let mut own = Self {
            model,
            mine,
            lit,
            lights: Vec::new(),
            pool: Vec::new(),
            setup,
            is_clock: false,
            sun: 0.0,
            minutes: 0.0,
            trails: Follow::new(0.0, JUMPS),
            runs: Runs::Rests,
            speed: Follow::new(0.0, Motion::Ease(0.5)),
            waits: Some(0.0),
            round: Follow::new(0.0, ROUND),
            count: Follow::new(24.0, Motion::Ease(0.5)),
            turned: Follow::new(0.0, Motion::Ease(0.5)),
            over: Follow::new(0.0, Motion::EaseOut(0.12)),
            down: Follow::new(0.0, Motion::EaseOut(0.12)),
            told: Follow::new(0.0, TOLD),
            reel: Reel::new(Face::Black),
            shown: None,
            next: None,
            cards: Vec::new(),
            pointer: None,
            scale: Scale::new(1440.0, 900.0),
        };
        own.begin(cx);
        own
    }

    /// Everything as it is when somebody comes for the first time.
    fn begin(&mut self, cx: &mut Context<Self>) {
        let mine = self.mine.read(cx);
        let of = |light| Arc::new(Recipe { light: Some(light), ..(*mine.now()).clone() });
        self.lights = SunLight::ALL.map(of).to_vec();
        self.pool = mine.kept().chain(OTHERS.iter().filter_map(|id| starter(id))).take(OTHERS.len()).collect();
        self.setup = IntervalSetup::new(30);
        (self.is_clock, self.sun, self.waits, self.runs) = (false, Sunlit::place(0), Some(0.0), Runs::On(f32::INFINITY));
        self.count.snap(self.dial().count as f32);
        for follow in [&mut self.round, &mut self.turned, &mut self.trails, &mut self.speed, &mut self.over, &mut self.down, &mut self.told]
        {
            follow.snap(0.0);
        }
        self.minutes = self.lit.minutes(self.sun);
        self.reel = Reel::new(Face::Picture(self.lights[0].clone()));
        (self.shown, self.next) = (Some(self.lights[0].clone()), None);
        self.cards.clear();
    }

    fn dial(&self) -> Dial {
        Dial::new(&self.setup)
    }

    fn path(&self) -> Path {
        Path::new(self.scale, self.round.at().clamp(0.0, 1.0))
    }

    /// Where the sun is seen, and the time that is seen.
    fn sun_at(&self) -> f32 {
        if self.is_clock { self.lit.at(self.minutes) } else { (self.sun + self.trails.at()).clamp(0.0, 1.0) }
    }

    fn time(&self) -> f32 {
        if self.is_clock { self.minutes + self.trails.at() } else { self.lit.minutes(self.sun_at()) }
    }

    /// Where the hand is seen.
    fn phase(&self) -> f32 {
        (self.dial().phase(self.time()) + self.turned.at()).rem_euclid(1.0)
    }

    fn handle(&self) -> [f32; 2] {
        self.path().handle(self.sun_at(), self.phase())
    }

    fn touched(&mut self) {
        self.waits = None;
    }

    /// From the sun to the clock, or back. The time stays the same.
    fn turn(&mut self, to_clock: bool) {
        if to_clock == self.is_clock {
            return;
        }
        let time = self.time();
        self.trails.snap(0.0);
        if to_clock {
            self.minutes = time;
        } else {
            self.sun = self.lit.at(time);
        }
        self.is_clock = to_clock;
        self.round.to(f32::from(to_clock));
        self.runs = Runs::On(if to_clock { GOES_ON } else { f32::INFINITY });
        self.speed.snap(0.0);
    }

    fn set_step(&mut self, direction: i64) {
        self.touched();
        let phase = self.phase();
        self.setup = self.setup.stepped(direction);
        let dial = self.dial();
        self.count.to(dial.count as f32);
        self.turned.snap(way(dial.phase(self.time()), phase));
        self.turned.to(0.0);
        self.runs = Runs::On(GOES_ON);
    }

    pub(crate) fn is_held(&self) -> bool {
        self.runs == Runs::Held
    }

    fn grabbed(&mut self, grab: Grab, cx: &mut Context<Self>) {
        let place = |at: gpui::Point<Pixels>| [f32::from(at.x), f32::from(at.y)];
        match grab {
            Grab::Down(at) => {
                let at = place(at);
                if self.told.target() == 0.0 || !self.path().holds(at, self.handle()) {
                    return;
                }
                self.touched();
                self.runs = Runs::Held;
                self.pull(at, true);
            }
            Grab::Move(at) if self.is_held() => self.pull(place(at), false),
            Grab::Up(_) if self.is_held() => {
                self.runs = Runs::On(if self.is_clock { GOES_ON } else { f32::INFINITY });
                self.speed.snap(0.0);
            }
            _ => return,
        }
        cx.notify();
    }

    /// `glides`: there was a way to go to where it was pressed.
    fn pull(&mut self, at: [f32; 2], glides: bool) {
        let path = self.path();
        let far = if self.is_clock {
            let dial = self.dial();
            let far = way(dial.phase(self.minutes), path.phase(at)) * dial.span();
            self.minutes += far;
            far
        } else {
            let to = path.along(at[0]);
            let far = to - self.sun;
            self.sun = to;
            far
        };
        if glides {
            self.trails.snap(-far);
            self.trails.to(0.0);
        }
    }

    /// Goes on by itself, from the first moment nobody holds it.
    fn run(&mut self, dt: f32) {
        self.speed.to(f32::from(matches!(self.runs, Runs::On(_))));
        self.speed.step(dt);
        let Runs::On(left) = &mut self.runs else { return };
        *left -= dt;
        let (is_over, speed) = (*left <= 0.0, self.speed.at());
        if !self.is_clock {
            self.sun = (self.sun + dt / SUNS * speed).min(EVENING.max(self.sun));
            if self.sun >= EVENING {
                self.runs = Runs::Rests;
            }
            return;
        }
        let step = self.setup.minutes as f32;
        let part = (self.minutes / step).rem_euclid(1.0);
        // It comes to rest in the middle of a picture.
        let slow = if is_over && part < 0.6 { ((0.55 - part) / 0.3).clamp(0.0, 1.0) } else { 1.0 };
        self.minutes += dt * step / BEATS * speed * slow;
        if slow < 0.02 {
            self.runs = Runs::Rests;
        }
    }

    /// The picture that belongs to the time.
    fn wanted(&self) -> Arc<Recipe> {
        if self.is_clock {
            let index = self.dial().index(self.time());
            return self.pool[index % self.pool.len()].clone();
        }
        self.lights[Sunlit::light(self.sun_at()) as usize].clone()
    }

    fn change(&mut self, dt: f32) {
        let wanted = self.wanted();
        if self.reel.is_running() {
            self.next = (self.shown.as_ref() != Some(&wanted)).then_some(wanted);
            if self.next.is_some() {
                self.reel.hurry(dt);
            }
        } else if self.shown.as_ref() != Some(&wanted) {
            let [x, y] = self.handle();
            self.reel.answer(Face::Picture(wanted.clone()), Way::Ring, [x / self.scale.width, y / self.scale.height], CHANGES);
            (self.shown, self.next) = (Some(wanted), None);
        }
        self.reel.step(dt);
    }

    /// How large the handle is, in points.
    fn knob(&self) -> f32 {
        let round = self.path().round;
        (86.0 + (60.0 - 86.0) * round) * self.scale.unit * (1.0 + 0.06 * self.over.at() - 0.05 * self.down.at())
    }

    fn lay(&mut self, cx: &mut Context<Self>) {
        self.cards.clear();
        let (path, told) = (self.path(), self.told.at());
        let (window, unit) = ([self.scale.width, self.scale.height], self.scale.unit);
        if told <= 0.0 {
            // Drawn before anybody sees them.
            let ahead: Vec<_> = self.lights.iter().chain(&self.pool).cloned().collect();
            return self.mine.update(cx, |mine, cx| ahead.iter().for_each(|recipe| _ = mine.plate(recipe, cx)));
        }
        let high = window[1];
        let card = |spot: Spot, print, rim: f32, radius: f32, shown: f32| Card {
            turn: spot.turn,
            curve: spot.curve * high,
            radius: radius * unit / high,
            rim: rim * unit.max(0.75) / high,
            shadow: 0.42,
            shown: shown * told,
            ..Card::new(print, [spot.at[0] / window[0], spot.at[1] / window[1]], spot.size.map(|side| side / high))
        };
        let (ring, arc) = (smoothstep(0.15, 0.6, path.round), 1.0 - smoothstep(0.25, 0.7, path.round));
        let mut cards = Vec::new();
        self.mine.update(cx, |mine, cx| {
            if arc > 0.0 {
                let on = Sunlit::light(self.sun_at());
                for (index, recipe) in self.lights.iter().enumerate() {
                    let rim = if SunLight::ALL[index] == on { 3.0 } else { 1.6 };
                    cards.push(card(path.light(Sunlit::place(index)), Print::Plate(mine.plate(recipe, cx)), rim, 10.0, arc));
                }
            }
            if ring > 0.0 {
                let (count, hand) = (self.count.at(), self.phase());
                let mut pieces: Vec<(f32, Card)> = Vec::new();
                for index in 0..count.ceil() as usize {
                    let (from, to) = (index as f32 / count, ((index + 1) as f32 / count).min(1.0));
                    let away = way((index as f32 + 0.5) / count, hand).abs() * count;
                    let lift = 1.0 - smoothstep(0.42, 0.58, away);
                    let print = Print::Plate(mine.plate(&self.pool[index % self.pool.len()], cx));
                    pieces.push((lift, card(path.piece(from, to, lift), print, 3.5 * lift, 3.0, ring)));
                }
                // The one that is up lies over its neighbours.
                pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
                cards.extend(pieces.into_iter().map(|(_, card)| card));
            }
        });
        self.cards = cards;
    }
}

impl Scene for Day {
    fn enter(&mut self, _: bool, _: &mut Window, cx: &mut Context<Self>) {
        self.lit = Sunlit::new(&self.model.read(cx).schedule(), self.model.read(cx).now());
        self.begin(cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.begin(cx);
    }

    fn step(&mut self, tick: &Tick, _: &mut Window, cx: &mut Context<Self>) -> Said {
        self.scale = Scale::new(tick.view.width.into(), tick.view.height.into());
        self.told.to_with(f32::from(tick.is_told), if tick.is_told { TOLD } else { GONE });
        if !tick.is_told && self.is_held() {
            self.runs = Runs::Rests;
        }
        if tick.is_on {
            if let Some(waits) = &mut self.waits {
                *waits += tick.dt;
                if *waits > TURNS {
                    self.waits = None;
                    self.turn(true);
                }
            }
            self.run(tick.dt);
        }
        let is_over = self.is_held() || self.pointer.is_some_and(|at| self.path().holds(at, self.handle()));
        self.over.to(f32::from(is_over));
        self.down.to(f32::from(self.is_held()));
        let follows =
            [&mut self.told, &mut self.round, &mut self.count, &mut self.turned, &mut self.trails, &mut self.over, &mut self.down];
        let mut is_moving = false;
        for follow in follows {
            follow.step(tick.dt);
            is_moving |= follow.is_moving();
        }
        if tick.is_on {
            self.change(tick.dt);
        }
        self.lay(cx);
        let line = if self.is_clock { "Pull the hand, or change the time." } else { "Pull the sun through a day." };
        Said {
            title: self.first_words().0,
            line: line.into(),
            face: self.reel.face(),
            change: self.reel.change(),
            catches: false,
            bend: Bend::default(),
            pace: 1.0,
            button: Some("Continue".into()),
            top: HIGH,
            is_moving: is_moving || self.reel.is_running() || tick.is_on && (self.runs != Runs::Rests || self.waits.is_some()),
        }
    }

    fn cards(&self) -> Vec<Card> {
        self.cards.clone()
    }

    fn first_words(&self) -> (Vec<SharedString>, SharedString) {
        (TITLE.map(Into::into).to_vec(), "Pull the sun through a day.".into())
    }

    fn rooms(&self) -> Vec<Room> {
        let (path, scale) = (self.path(), self.scale);
        let room =
            |[x, y]: [f32; 2], wide: f32, high: f32| Bounds::new(point(px(x - wide / 2.0), px(y - high / 2.0)), size(px(wide), px(high)));
        let mut rooms = vec![Room { at: self.small_line_room(), shown: 1.0, is_large: false }];
        let ring = smoothstep(0.7, 1.0, path.round);
        if ring > 0.0 {
            let [x, y] = path.middle();
            rooms.push(Room { at: room([x, y], path.inner() * 1.5, 150.0 * scale.unit), shown: ring, is_large: true });
        }
        rooms
    }

    fn point(&mut self, at: Option<gpui::Point<Pixels>>, cx: &mut Context<Self>) {
        self.pointer = at.map(|at| [f32::from(at.x), f32::from(at.y)]);
        cx.notify();
    }

    fn is_held(&self) -> bool {
        Self::is_held(self)
    }
}

impl Day {
    fn switch_top(&self) -> f32 {
        self.scale.below(2, HIGH) + 34.0 * self.scale.unit
    }

    fn small_line_room(&self) -> Bounds<Pixels> {
        let scale = self.scale;
        let type_size = view::small(scale);
        let top = self.switch_top() + view::switch_high(scale) + 14.0 * scale.unit;
        let wide = words::wide([view::CHOICE].into_iter(), scale) * type_size / scale.line();
        Bounds::new(point(px(scale.side()), px(top)), size(px(wide), px(type_size * 1.35)))
    }
}

#[cfg(test)]
mod tests;
