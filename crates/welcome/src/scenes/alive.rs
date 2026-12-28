//! A tired desktop gets a fresh coat of paint. It runs in to the middle, hangs there and leans after the pointer, and going on lets
//! it run over the rest.

mod desk;
mod hint;

use freshcoat_model::WallpaperModel;
use freshcoat_render::{Bend, Face, Passage, Way, coated};
use freshcoat_ui::{
    Follow, Motion,
    motion::{lerp, smoothstep},
};
use gpui::{
    AnyElement, Context, Entity, EventEmitter, IntoElement, ParentElement, Pixels, Point, Render, SharedString, Styled, Window, div,
};

use crate::{
    desk::menu_bar::HIGH,
    mine::Mine,
    scene::{Ask, Said, Scene, Tick},
    words::Scale,
};

/// The desktop is seen for a breath, then the paint comes, and the name with it.
const DRY: f32 = 0.45;
const NAME: f32 = 0.9;
const LINE: f32 = 1.7;
const BUTTON: f32 = 1.9;
const HINT: f32 = 2.7;
const FADES: f32 = 0.5;
const RUNS_IN: Motion = Motion::Ease(1.9);
/// Paint is heavy: it comes after the pointer late, and not all the way.
const LEANS: Motion = Motion::Spring { response: 1.1, damping: 0.86 };
const FAR: f32 = 0.42;
/// Where its largest wave hangs, from the top, and how far that goes with the pointer.
const HANGS: f32 = 0.56;
const SINKS: f32 = 0.55;
/// Its waves go round once in so many seconds.
const ROUND: f32 = 26.0;
const GOES: Motion = Motion::Ease(0.16);

const TITLE: &str = "Freshcoat";
const WORDS: &str = "New wallpapers for\nyour Mac, drawn here.";

pub struct Alive {
    model: Entity<WallpaperModel>,
    mine: Entity<Mine>,
    gone: f32,
    /// Where the edge of the paint is, in shares of the window from the left. None: it hasn't begun to run.
    edge: Option<Follow>,
    hangs: Follow,
    /// How far its waves have gone, in turns.
    turn: f32,
    /// The things on the desktop.
    there: Follow,
    /// The way to the next scene, 0..1.
    off: f32,
    pointer: Option<[f32; 2]>,
    scale: Scale,
}

impl EventEmitter<Ask> for Alive {}

impl Alive {
    pub fn new(model: Entity<WallpaperModel>, mine: Entity<Mine>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self {
            model,
            mine,
            gone: 0.0,
            edge: None,
            hangs: Follow::new(HANGS, LEANS),
            turn: 0.0,
            there: Follow::new(1.0, GOES),
            off: 0.0,
            pointer: None,
            scale: Scale::new(1440.0, 900.0),
        }
    }

    fn aspect(&self) -> f32 {
        self.scale.width / self.scale.height
    }

    /// Where the paint wants to hang.
    fn wants(&self) -> [f32; 2] {
        let Some([x, y]) = self.pointer else { return [0.5, HANGS] };
        [0.5 + (x - 0.5) * FAR, HANGS + (y - 0.5) * SINKS]
    }

    fn paint(&mut self, dt: f32) {
        let [edge, hangs] = self.wants();
        // On its way in it is still running, whatever the pointer does.
        let motion = if self.gone < DRY + 1.7 { RUNS_IN } else { LEANS };
        // Beyond the window at the right.
        let own = self.edge.get_or_insert_with(|| Follow::new(1.25, RUNS_IN));
        if motion == LEANS || !own.is_moving() {
            own.to_with(if motion == LEANS { edge } else { 0.5 }, motion);
        }
        own.step(dt);
        self.hangs.to(hangs);
        self.hangs.step(dt);
    }

    /// The same edge while all of it runs over the window.
    fn runs(&self) -> f32 {
        self.edge.map_or(1.3, |edge| lerp(edge.at(), -0.3, self.off))
    }
}

impl Scene for Alive {
    fn enter(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) {}

    fn leave(&mut self, _: &mut Context<Self>) {
        self.gone = f32::INFINITY;
        self.pointer = None;
        let edge = Follow::new(0.5, LEANS);
        (self.edge, self.hangs) = (Some(edge), Follow::new(HANGS, LEANS));
    }

    fn step(&mut self, tick: &Tick, _: &mut Window, cx: &mut Context<Self>) -> Said {
        self.scale = Scale::new(tick.view.width.into(), tick.view.height.into());
        self.off = tick.off.clamp(0.0, 1.0);
        if tick.is_on {
            self.gone += tick.dt;
            if self.gone > DRY {
                self.paint(tick.dt);
            }
        }
        self.turn = (self.turn + tick.dt / ROUND).fract();
        self.there.to(f32::from(!tick.is_leaving));
        self.there.step(tick.dt);
        let change = self.edge.map(|edge| Passage {
            to: Face::Picture(self.mine.read(cx).seen()),
            way: Way::Coat,
            done: coated(edge.at(), self.aspect()).clamp(0.001, 0.999),
            at: [self.turn, self.hangs.at()],
        });
        let from = |at: f32| self.gone > at;
        Said {
            title: if from(NAME) { vec![TITLE.into()] } else { Vec::new() },
            line: if from(LINE) { WORDS.into() } else { "".into() },
            face: Face::Grey,
            change,
            catches: false,
            bend: Bend::default(),
            pace: 1.0,
            button: from(BUTTON).then(|| "Begin".into()),
            top: HIGH,
            is_moving: tick.is_on || self.there.is_moving(),
        }
    }

    fn first_words(&self) -> (Vec<SharedString>, SharedString) {
        (vec![TITLE.into()], WORDS.into())
    }

    fn beside(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<AnyElement> {
        let shown = smoothstep(0.0, 1.0, (self.gone - HINT) / FADES);
        (shown > 0.0).then(|| hint::hint((self.gone - HINT).min(1e4)).opacity(shown).into_any_element())
    }

    fn point(&mut self, at: Option<Point<Pixels>>, _: &mut Context<Self>) {
        self.pointer = at.map(|at| [f32::from(at.x) / self.scale.width, f32::from(at.y) / self.scale.height]);
    }
}

impl Render for Alive {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let there = self.there.at();
        let is_early = self.gone <= 0.0;
        let desk = desk::Desk { is_early, scale: self.scale, edge: self.runs(), off: self.off, now: self.model.read(cx).now() };
        div().absolute().inset_0().overflow_hidden().opacity(there).children((there > 0.0).then(|| desk.element(window)))
    }
}

#[cfg(test)]
mod tests;
