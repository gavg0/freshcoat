//! The large picture of a tool: it moves while its tool is open and at rest, and stands still otherwise.

use std::time::Instant;

use freshcoat_film::Film;
use freshcoat_kit::PixelSize;
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Shot, WallpaperRenderer};
use freshcoat_ui::{Follow, Motion, motion::smoothstep};
use gpui::{App, Bounds, Div, Entity, ParentElement, Styled, Window, div, point, size};

/// A longer frame than this was a hiccup, and nothing jumps because of it.
const LONGEST: f32 = 0.05;
/// How fast it goes through its movement. 1 is the lock screen's 16 seconds.
const PACE: f32 = 0.6;
/// It comes out of the ground.
const COMES: Motion = Motion::Ease(0.6);

pub struct Big {
    pub film: Film,
    pace: Follow,
    comes: Follow,
    /// How light it is behind the words, from 0 to 1.
    light: Follow,
    last: Option<Instant>,
}

impl Big {
    pub fn new(model: &Entity<WallpaperModel>, cx: &App) -> Self {
        let shelf = model.read(cx).cache().shelf.clone();
        Self {
            film: Film::new(WallpaperRenderer::shared(), shelf),
            pace: Follow::new(0.0, Motion::Quick { up: 0.9, down: 0.14 }),
            comes: Follow::new(0.0, COMES),
            light: Follow::new(0.3, Motion::Ease(0.5)),
            last: None,
        }
    }

    /// `words` is the part of the picture they stand on, in shares.
    pub fn step(&mut self, shot: Shot, moves: bool, pixels: PixelSize, words: (f32, f32), window: &mut Window, cx: &mut App) {
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32()).min(LONGEST);
        self.pace.to(f32::from(moves));
        let pace = self.pace.now(window) * PACE;
        self.film.step(shot, pace, pixels, dt, window, cx);
        if self.film.has_frame() {
            self.comes.to(1.0);
            let room = Bounds::new(point(words.0, 0.5), size((words.1 - words.0).max(0.01), 0.48));
            let lightest = smoothstep(0.3, 0.85, self.film.light(room)[1]);
            // In steps, or it would follow every gleam that passes.
            self.light.to((lightest * 5.0).round() / 5.0);
        }
        self.comes.now(window);
        self.light.now(window);
    }

    pub fn light(&self) -> f32 {
        self.light.at()
    }

    /// How much of it has come out of the ground.
    pub fn shown(&self) -> f32 {
        self.comes.at()
    }

    /// Nothing of it is on screen.
    pub fn rest(&mut self) {
        self.pace.snap(0.0);
        self.last = None;
    }

    pub fn element(&self) -> Div {
        div().absolute().inset_0().child(self.film.element().opacity(self.comes.at()))
    }
}
