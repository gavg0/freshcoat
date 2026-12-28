//! The three tools: one wide open and working right there, the others beside it as strips.

pub mod aim;
mod big;
mod controls;
mod foot;
pub mod library;
mod shuffle;
mod stage;
mod studio;
mod turn;
mod words;

use std::time::{Duration, Instant};

use freshcoat_kit::PixelSize;
use freshcoat_model::{Route, WallpaperModel};
use freshcoat_ui::{Follow, HOVER, SNAPPY, is_occupied};
use gpui::{App, Context, Entity, Task, Window};

use crate::{HomePage, layout::Stage};
use aim::Aim;
use library::Library;
use shuffle::Shuffle;
use studio::Studio;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Studio,
    Shuffle,
    Library,
}

impl Tool {
    /// From left to right.
    pub const ALL: [Self; 3] = [Self::Studio, Self::Shuffle, Self::Library];

    pub fn index(self) -> usize {
        self as usize
    }

    /// As it is in the settings.
    pub fn key(self) -> &'static str {
        ["studio", "shuffle", "library"][self.index()]
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.key() == key)
    }

    pub fn title(self) -> &'static str {
        ["Studio", "Shuffle", "Library"][self.index()]
    }

    /// The one beside it, or itself at the end.
    pub fn beside(self, by: isize) -> Self {
        Self::ALL[self.index().saturating_add_signed(by).min(2)]
    }

    pub fn route(self) -> Route {
        [Route::Studio, Route::Shuffle, Route::LIBRARY][self.index()].clone()
    }
}

/// What all three need to know in one frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub stage: Stage,
    /// How much each is open. A spring goes a little beyond 0 and 1.
    pub shares: [f32; 3],
    /// Of a picture that is wide open.
    pub pixels: PixelSize,
    /// The one that moves: open, at rest, on screen and in front.
    moving: Option<Tool>,
}

impl Frame {
    fn moves(&self, tool: Tool) -> bool {
        self.moving == Some(tool)
    }

    /// The part of the picture that is behind the words, from left to right.
    fn words(&self, tool: Tool) -> (f32, f32) {
        let share = self.shares[tool.index()].clamp(0.0, 1.0);
        let half = self.stage.wide(share) / self.stage.open.max(1.0) / 2.0;
        (0.5 - half, 0.5 + half * (1.0 - 0.5 * share))
    }
}

pub struct Tools {
    pub open: Tool,
    shares: [Follow; 3],
    /// How much a strip answers the pointer.
    hovers: [Follow; 3],
    pub aim: Aim,
    pub studio: Studio,
    pub shuffle: Shuffle,
    pub library: Library,
    began: Instant,
    /// When the one that is open began to open.
    opened: f64,
    waits: Option<Task<()>>,
    /// What the settings were told.
    remembered: Tool,
}

impl Tools {
    pub fn new(model: &Entity<WallpaperModel>, cx: &mut Context<HomePage>) -> Self {
        let open = model.read(cx).home_tool().and_then(Tool::from_key).unwrap_or(Tool::Shuffle);
        Self {
            open,
            shares: Tool::ALL.map(|tool| Follow::new(f32::from(tool == open), SNAPPY)),
            hovers: [Follow::new(0.0, HOVER); 3],
            aim: Aim::default(),
            studio: Studio::new(model, cx),
            shuffle: Shuffle::new(model, cx),
            library: Library::new(model, cx),
            began: Instant::now(),
            opened: -1.0,
            waits: None,
            remembered: open,
        }
    }

    pub fn clock(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    pub fn is_swinging(&self) -> bool {
        self.shares.iter().any(Follow::is_moving)
    }

    /// Somebody has something in hand that isn't the pointer alone.
    pub fn is_free(&self, cx: &App) -> bool {
        !self.studio.is_pulled && !is_occupied(cx)
    }

    pub fn clear(&mut self, cx: &mut App) {
        for big in [&mut self.studio.big, &mut self.shuffle.big, &mut self.library.big] {
            big.film.clear(cx);
        }
    }

    /// One line for each film, for the lab.
    pub fn report(&mut self) -> String {
        let all = [("studio", &mut self.studio.big), ("shuffle", &mut self.shuffle.big), ("library", &mut self.library.big)];
        all.map(|(name, big)| format!("{name}: {}", big.film.report())).join("\n")
    }

    fn open(&mut self, tool: Tool) {
        (self.open, self.opened) = (tool, self.clock());
        for (index, share) in self.shares.iter_mut().enumerate() {
            share.to(f32::from(index == tool.index()));
        }
    }

    /// Everything a frame further. While nothing of the tools is on screen nothing is drawn for them.
    pub fn step(&mut self, stage: Stage, is_seen: bool, is_front: bool, window: &mut Window, cx: &mut App) -> Frame {
        let [studio, shuffle, _] = std::array::from_fn(|index| self.shares[index].now(window));
        // Together they are always one, so no gap opens at the window's right edge.
        let shares = [studio, shuffle, 1.0 - studio - shuffle];
        let over = self.aim.over(self.open);
        for (tool, hover) in Tool::ALL.into_iter().zip(&mut self.hovers) {
            hover.to(f32::from(over == Some(tool)));
            hover.now(window);
        }
        let pixels = shuffle::pixels(stage.open, stage.height, window.scale_factor());
        let moving = (is_front && !self.is_swinging() && !is_occupied(cx)).then_some(self.open);
        let frame = Frame { stage, shares, pixels, moving };
        if is_seen {
            self.studio.step(&frame, window, cx);
            self.shuffle.step(&frame, window, cx);
            self.library.step(&frame, window, cx);
        } else {
            [&mut self.studio.big, &mut self.shuffle.big, &mut self.library.big].into_iter().for_each(big::Big::rest);
        }
        frame
    }
}

impl HomePage {
    /// Swings it open, wherever the others are.
    pub fn open_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        if self.tools.open != tool {
            self.tools.open(tool);
            cx.notify();
        }
    }

    /// The page of a tool, with what is here now.
    pub fn go_to(&mut self, tool: Tool, cx: &mut Context<Self>) {
        match tool {
            Tool::Studio => return self.open_studio(cx),
            Tool::Shuffle => self.dice.update(cx, |wall, _| wall.stays_put = true),
            Tool::Library => {}
        }
        self.navigator.update(cx, |navigator, cx| navigator.open(tool.route(), cx));
    }

    /// The settings hear of the tool once it stands open.
    pub(crate) fn remember_tool(&mut self, cx: &mut Context<Self>) {
        let open = self.tools.open;
        if self.tools.is_swinging() || self.tools.remembered == open {
            return;
        }
        self.tools.remembered = open;
        let model = self.model.clone();
        cx.defer(move |cx| model.update(cx, |model, cx| model.set_home_tool(open.key(), cx)));
    }

    /// The pointer is somewhere on the page: `x` and `y` in the window.
    pub(crate) fn point(&mut self, x: f32, y: f32, is_pressed: bool, cx: &mut Context<Self>) {
        let (now, before) = (self.tools.clock(), self.tools.aim.over(self.tools.open));
        let on_page = y + self.scroll.y() as f32;
        let over = self.stage.at(x, on_page, self.tools.open).filter(|_| !self.is_covered(y, cx));
        let is_free = !is_pressed && self.tools.is_free(cx);
        let meant = self.tools.aim.moved((x, y), over, self.tools.open, is_free, now);
        self.mean(meant, before, cx);
    }

    fn mean(&mut self, meant: Option<Tool>, before: Option<Tool>, cx: &mut Context<Self>) {
        if let Some(tool) = meant {
            self.open_tool(tool, cx);
        }
        if self.tools.aim.over(self.tools.open) != before {
            cx.notify();
        }
        self.tools.waits = self.tools.aim.wait(self.tools.open, self.tools.clock()).map(|wait| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs_f64(wait)).await;
                this.update(cx, |own, cx| {
                    let (now, before) = (own.tools.clock(), own.tools.aim.over(own.tools.open));
                    let is_free = own.tools.is_free(cx);
                    if let Some(tool) = own.tools.aim.waited(own.tools.open, is_free, now) {
                        own.mean(Some(tool), before, cx);
                    }
                })
                .ok();
            })
        });
    }
}
