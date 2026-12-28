//! The film behind the introduction by itself, over a ground of coloured tiles that shows where it has a hole.
//!
//! `show <face>`, `to <way> <face> [seconds] [x y]` plays a change, `hold <done>` keeps it there, `pull <seconds>` moves it to
//! and fro as fingers do, `between <way> <face> <face> <done>` is one frame of a change. `strips <starter> …`, `hover <n>`,
//! `bend <x> <y> <strength>`, `pace <n>`, `catch <way> <face> <done>` holds what is on screen and goes on from there, `film`
//! prints how the frames came, `light` how light the frame is. A face is a starter's name without `starter-`, `black` or `clear`.

use std::{sync::Arc, time::Instant};

use freshcoat_film::Film;
use freshcoat_kit::{PhotoBaseSource, PixelSize, Samples};
use freshcoat_render::{Bend, Face, Passage, PhotoSource, Shot, Strip, WallpaperRenderer, Way};
use freshcoat_ui::{lab, motion::smoothstep};
use gpui::{AppContext, Bounds, Context, IntoElement, ParentElement, Render, Styled, Window, div, point, px, size};

struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<std::path::PathBuf> {
        None
    }
}

struct Bench {
    film: Film,
    shot: Shot,
    pace: f32,
    /// Seconds the change takes, if it runs by itself. Below 0 it goes to and fro.
    runs: f32,
    at: f32,
    before: Option<Instant>,
}

fn face(name: &str) -> Face {
    match name {
        "black" => Face::Black,
        "clear" => Face::Clear,
        "held" => Face::Held,
        name => {
            let id = format!("starter-{name}");
            let found = Samples::pictures().iter().find(|picture| picture.id == id);
            found.map_or_else(
                || {
                    eprintln!("no starter {name}");
                    Face::Black
                },
                |picture| Face::Picture(Arc::new(picture.recipe.clone())),
            )
        }
    }
}

fn way(name: &str) -> Way {
    match name {
        "ring" => Way::Ring,
        "grain" => Way::Grain,
        "melt" => Way::Melt,
        "slices" => Way::Slices,
        _ => Way::Glass,
    }
}

fn number(word: Option<&&str>, instead: f32) -> f32 {
    word.and_then(|word| word.parse().ok()).unwrap_or(instead)
}

impl Bench {
    fn does(&mut self, name: &str, words: &[&str]) {
        match name {
            "show" => (self.shot, self.runs) = (Shot::of(face(words[0])), 0.0),
            "to" => {
                if let Some(passage) = self.shot.passage.take() {
                    self.shot.face = passage.to;
                }
                let at = [number(words.get(3), 0.5), number(words.get(4), 0.5)];
                self.shot.passage = Some(Passage { to: face(words[1]), way: way(words[0]), done: 0.0, at });
                (self.runs, self.at) = (number(words.get(2), 1.4), 0.0);
            }
            "between" => {
                let at = [number(words.get(4), 0.5), number(words.get(5), 0.5)];
                let passage = Passage { to: face(words[2]), way: way(words[0]), done: number(words.get(3), 0.5), at };
                (self.shot, self.runs) = (Shot { passage: Some(passage), ..Shot::of(face(words[1])) }, 0.0);
            }
            "hold" => {
                self.runs = 0.0;
                if let Some(passage) = &mut self.shot.passage {
                    passage.done = number(words.first(), 0.5);
                }
            }
            "pull" => self.runs = -number(words.first(), 2.0),
            "strips" => {
                let count = words.len() as f32;
                let strips = words.iter().enumerate().filter_map(|(index, name)| {
                    let Face::Picture(recipe) = face(name) else { return None };
                    let (left, right) = (index as f32 / count, (index + 1) as f32 / count);
                    let shift = ((left + right) / 2.0 - 0.5) * 0.92;
                    Some(Strip { recipe, left, right, shift, comes: 1.0, from_above: index % 2 == 0 })
                });
                (self.shot, self.runs) = (Shot::of(Face::Strips(Box::new(Face::Black), strips.collect())), 0.0);
            }
            "comes" => {
                if let Face::Strips(_, strips) = &mut self.shot.face {
                    strips.iter_mut().for_each(|strip| strip.comes = number(words.first(), 1.0));
                }
            }
            "bend" => {
                self.shot.bend = Bend { at: [number(words.first(), 0.5), number(words.get(1), 0.5)], strength: number(words.get(2), 1.0) }
            }
            "pace" => self.pace = number(words.first(), 1.0),
            "catch" => {
                self.film.catch();
                let passage = Passage { to: face(words[1]), way: way(words[0]), done: number(words.get(2), 0.0), at: [0.5, 0.5] };
                (self.shot, self.runs) = (Shot { passage: Some(passage), ..Shot::of(Face::Held) }, 0.0);
            }
            "film" => eprintln!("{}", self.film.report()),
            _ => eprintln!("{:?}", self.film.light(Bounds::new(point(0.0, 0.0), size(0.5, 0.4)))),
        }
    }

    fn run(&mut self, dt: f32) {
        let Some(passage) = self.shot.passage.as_mut().filter(|_| self.runs != 0.0) else { return };
        self.at += dt / self.runs.abs();
        if self.runs < 0.0 {
            passage.done = 0.5 - 0.5 * (self.at * std::f32::consts::TAU).cos();
        } else {
            passage.done = smoothstep(0.0, 1.0, self.at);
            if self.at >= 1.0 {
                (self.shot, self.runs) = (Shot { bend: self.shot.bend, ..Shot::of(passage.to.clone()) }, 0.0);
            }
        }
    }
}

impl Render for Bench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let dt = self.before.replace(now).map_or(0.0, |before| now.duration_since(before).as_secs_f32().min(0.1));
        self.run(dt);
        let pixels = window.viewport_size().map(|side| (f32::from(side) * window.scale_factor()).round() as u32);
        self.film.step(self.shot.clone(), self.pace, PixelSize::new(pixels.width, pixels.height), dt, window, cx);
        let tile = |i: u32| div().w(px(260.0)).h(px(160.0)).rounded(px(14.0)).bg(gpui::hsla(0.07 * i as f32, 0.6, 0.5, 1.0));
        let under = div().absolute().inset_0().bg(gpui::rgb(0x2A3A50)).p(px(24.0)).flex().flex_wrap().gap(px(24.0));
        div().size_full().relative().child(under.children((0..30).map(tile))).child(self.film.element())
    }
}

fn main() {
    lab::run("Film", (1440.0, 900.0), |_, cx| {
        let film = Film::new(WallpaperRenderer::shared(), Arc::new(NoPhotos));
        let bench = cx.new(|_| Bench { film, shot: Shot::of(Face::Black), pace: 1.0, runs: 0.0, at: 0.0, before: None });
        let names = ["show", "to", "between", "hold", "pull", "strips", "comes", "bend", "pace", "catch", "film", "light"];
        for name in names {
            let bench = bench.clone();
            lab::command(name, cx, move |rest, _, cx| {
                let words: Vec<&str> = rest.split_whitespace().collect();
                bench.update(cx, |bench, cx| {
                    bench.does(name, &words);
                    cx.notify();
                });
            });
        }
        bench
    });
}
