//! The picture moves on the lock screen and rests once the Mac is unlocked. Somebody pulls the lock across to see both.

mod files;
mod notes;
mod track;
mod view;

use freshcoat_film::Grab;
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Bend, Face};
use freshcoat_ui::{Follow, Motion};
use gpui::{Context, Entity, EventEmitter, Pixels, Point, SharedString, Window};

use self::track::Track;
use crate::{
    desk::{letters::Shape, mac_time, menu_bar::HIGH},
    mine::Mine,
    scene::{Ask, Said, Scene, Tick},
    words::Scale,
};

/// On the lock screen it moves faster than elsewhere, so that everybody sees it.
const PACE: f32 = 1.6;
const TOLD: Motion = Motion::Ease(0.3);
const GONE: Motion = Motion::Ease(0.16);
const LINE: &str = "Locked, your picture moves.\nUnlocked, it rests.";

pub struct LockScreen {
    model: Entity<WallpaperModel>,
    mine: Entity<Mine>,
    track: Track,
    told: Follow,
    over: Follow,
    down: Follow,
    pointer: Option<[f32; 2]>,
    glass: Option<(SharedString, Option<Shape>)>,
    /// Frames it was on its way so far. In each of them something is drawn that nobody sees yet.
    early: usize,
    scale: Scale,
}

impl EventEmitter<Ask> for LockScreen {}

impl LockScreen {
    pub fn new(model: Entity<WallpaperModel>, mine: Entity<Mine>, _: &mut Window, _: &mut Context<Self>) -> Self {
        mac_time::read_again();
        let quick = Follow::new(0.0, Motion::EaseOut(0.12));
        Self {
            model,
            mine,
            track: Track::default(),
            told: Follow::new(0.0, TOLD),
            over: quick,
            down: quick,
            pointer: None,
            glass: None,
            early: 0,
            scale: Scale::new(1440.0, 900.0),
        }
    }

    fn grabbed(&mut self, grab: Grab, cx: &mut Context<Self>) {
        let place = |at: Point<Pixels>| [f32::from(at.x), f32::from(at.y)];
        match grab {
            Grab::Down(at) if self.told.target() > 0.0 && self.track.takes(place(at), self.scale) => {
                self.track.take(place(at), self.scale);
            }
            Grab::Move(at) if self.track.is_held() => self.track.pull(place(at), self.scale),
            Grab::Up(_) if self.track.is_held() => self.track.let_go(),
            _ => return,
        }
        cx.notify();
    }
}

impl Scene for LockScreen {
    fn enter(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) {}

    fn leave(&mut self, _: &mut Context<Self>) {
        (self.track, self.early, self.pointer) = (Track::default(), 0, None);
        self.told.snap(0.0);
    }

    fn step(&mut self, tick: &Tick, _: &mut Window, cx: &mut Context<Self>) -> Said {
        self.scale = Scale::new(tick.view.width.into(), tick.view.height.into());
        self.told.to_with(f32::from(tick.is_told), if tick.is_told { TOLD } else { GONE });
        if !tick.is_told {
            self.track.let_go();
        }
        self.track.step(tick.dt, tick.is_on);
        let is_over = self.track.is_held() || self.pointer.is_some_and(|at| self.track.takes(at, self.scale));
        self.over.to(f32::from(is_over));
        self.down.to(f32::from(self.track.is_held()));
        let follows = [&mut self.told, &mut self.over, &mut self.down];
        let is_moving = follows.into_iter().fold(false, |is_moving, follow| {
            follow.step(tick.dt);
            is_moving || follow.is_moving()
        });
        Said {
            title: Vec::new(),
            line: LINE.into(),
            face: Face::Picture(self.mine.read(cx).now()),
            change: None,
            catches: false,
            bend: Bend::default(),
            pace: PACE * self.track.locked(),
            button: Some("Continue".into()),
            top: HIGH,
            is_moving: is_moving || tick.is_on && self.track.goes_on(),
        }
    }

    fn first_words(&self) -> (Vec<SharedString>, SharedString) {
        (Vec::new(), LINE.into())
    }

    fn point(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        self.pointer = at.map(|at| [at.x.into(), at.y.into()]);
        cx.notify();
    }

    fn is_held(&self) -> bool {
        self.track.is_held()
    }
}
