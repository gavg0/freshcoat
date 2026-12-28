//! A picture as large as the window that Freshcoat draws anew for every frame, with cards lying on it: takes the newest frame
//! that was drawn and asks for the next one. The introduction and Shuffle run on it.

mod detail;
mod grab;
mod light;
mod studio;
#[cfg(test)]
mod tests;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use freshcoat_kit::PixelSize;
use freshcoat_render::{Card, Face, PhotoSource, Shot, WallpaperRenderer, moves};
use freshcoat_ui::ground;
use gpui::{App, Bounds, Corners, Div, ParentElement, RenderImage, Styled, Window, canvas, div, prelude::FluentBuilder};

pub use grab::{Grab, grab};
use light::Light;
pub use light::{chroma, luminance};
use studio::{Print, Studio, Wish};

/// How long a picture takes to go through its movement at pace 1, in seconds. As on the lock screen.
const ROUND: f32 = 16.0;
/// A shot that stands still for so long, in seconds, is drawn as finely as a wallpaper.
const REST: f32 = 0.12;
/// How long that one takes to come in over the last frame, in seconds. It only gets finer.
const SHARPEN: f32 = 0.25;
/// How much of a screen's frame may be spent waiting for the picture, and from how long a frame on. A faster screen shows the
/// picture with its next frame, which is sooner than this one would be done.
const PATIENCE: f32 = 0.6;
const SLOW_SCREEN: Duration = Duration::from_millis(12);

/// What the window shows.
enum Shown {
    Nothing,
    /// Freshcoat's black.
    Ground,
    Frame(Print),
}

pub struct Film {
    studio: Studio,
    shown: Shown,
    /// The frame under a still that comes in, and how far that is, 0..1.
    under: Option<(Arc<RenderImage>, f32)>,
    /// What was asked for last.
    asked: Option<(Shot, PixelSize)>,
    turn: u64,
    /// Frames of an older turn come too late.
    since: u64,
    phase: f32,
    rested: f32,
    has_still: bool,
    held: Option<Arc<RenderImage>>,
    is_caught: bool,
    log: Vec<Seen>,
    /// When the log began, and the first turn since then that something else was asked for in.
    began: (Instant, Option<u64>),
}

/// When a frame reached the window, for the lab.
struct Seen {
    at: Instant,
    turn: u64,
    lag: f32,
    about: studio::About,
}

impl Film {
    pub fn new(renderer: Arc<WallpaperRenderer>, photos: Arc<dyn PhotoSource>) -> Self {
        Self {
            studio: Studio::new(renderer, photos),
            shown: Shown::Ground,
            under: None,
            asked: None,
            turn: 0,
            since: 0,
            phase: 0.0,
            rested: 0.0,
            has_still: false,
            held: None,
            is_caught: false,
            log: Vec::new(),
            began: (Instant::now(), None),
        }
    }

    /// What the window shows now. Takes the newest frame that was drawn and asks for the next one. `pace` as in `Said`.
    pub fn step(&mut self, shot: Shot, pace: f32, view: PixelSize, dt: f32, window: &mut Window, cx: &mut App) {
        if let Some(print) = self.studio.take() {
            self.show(print, window, cx);
        }
        if let Some((_, shown)) = &mut self.under {
            *shown += dt / SHARPEN;
            if *shown >= 1.0 {
                self.uncover(window, cx);
            }
        }
        if !holds(&shot) {
            (self.held, self.is_caught) = (None, false);
        } else if !std::mem::replace(&mut self.is_caught, true) {
            self.held = match &self.shown {
                Shown::Frame(print) => Some(print.bare.as_ref().unwrap_or(&print.image).clone()),
                _ => None,
            };
            self.since = self.turn + 1;
        }
        let shot = if self.held.is_some() { shot } else { unheld(shot) };
        if let Some(flat) = flat(&shot) {
            self.rest_on(flat, window, cx);
            self.asked = Some((shot, view));
        } else {
            let is_moving = pace > 0.0 && has_movement(&shot);
            let is_new = self.asked.as_ref().is_none_or(|(asked, size)| *asked != shot || *size != view);
            if is_moving {
                self.phase = (self.phase + dt * pace / ROUND).fract();
            }
            self.rested = if is_moving || is_new { 0.0 } else { self.rested + dt };
            let is_still = self.rested >= REST && has_pictures(&shot);
            if is_moving || is_new || is_still && !self.has_still {
                self.ask(&shot, view, is_still);
                if !is_still {
                    self.wait(window, cx);
                }
            }
            if is_new {
                self.asked = Some((shot, view));
            }
        }
        if self.is_moving() {
            self.studio.wake(window);
        } else if self.has_failed() {
            // Or `light` would go by a frame that nobody sees any more.
            self.put(if self.is_open() { Shown::Nothing } else { Shown::Ground }, window, cx);
        }
    }

    fn ask(&mut self, shot: &Shot, size: PixelSize, is_still: bool) {
        self.turn += 1;
        if self.asked.as_ref().is_none_or(|(asked, _)| asked != shot) {
            self.began.1.get_or_insert(self.turn);
        }
        // Plates don't get any finer.
        self.has_still = is_still || !has_pictures(shot);
        let (shot, held) = (shot.clone(), self.held.clone());
        self.studio.ask(Wish { shot, share: self.phase, size, held, is_still, turn: self.turn, since: Instant::now() });
    }

    /// On a slow screen the next frame is far away, and the picture would trail behind the fingers by one.
    fn wait(&mut self, window: &mut Window, cx: &mut App) {
        let Some(frame) = window.refresh_interval(cx).filter(|frame| *frame > SLOW_SCREEN) else { return };
        let patience = frame.mul_f32(PATIENCE);
        let last = self.log.last().map_or(f32::MAX, |seen| seen.about.took);
        if last < patience.as_secs_f32() * 1000.0
            && let Some(print) = self.studio.wait_for(self.turn, patience)
        {
            self.show(print, window, cx);
        }
    }

    fn show(&mut self, print: Print, window: &mut Window, cx: &mut App) {
        if print.turn < self.since {
            return;
        }
        self.log.push(Seen { at: Instant::now(), turn: print.turn, lag: print.since.elapsed().as_secs_f32() * 1000.0, about: print.about });
        if self.log.len() > 2000 {
            self.log.drain(..1000);
        }
        self.put(Shown::Frame(print), window, cx);
    }

    /// The frame before leaves graphics memory as soon as the window no longer shows it.
    fn put(&mut self, next: Shown, window: &mut Window, cx: &mut App) {
        self.uncover(window, cx);
        // Two of them over each other would close a hole.
        let is_still = matches!(&next, Shown::Frame(print) if print.is_still) && !self.is_open();
        if let Shown::Frame(before) = std::mem::replace(&mut self.shown, next) {
            if is_still {
                self.under = Some((before.image, 0.0));
            } else {
                cx.drop_image(before.image, Some(window));
            }
        }
    }

    fn uncover(&mut self, window: &mut Window, cx: &mut App) {
        if let Some((image, _)) = self.under.take() {
            cx.drop_image(image, Some(window));
        }
    }

    /// Nothing has to be drawn for this.
    fn rest_on(&mut self, flat: Shown, window: &mut Window, cx: &mut App) {
        if matches!(self.shown, Shown::Frame(_)) || self.studio.is_busy() {
            self.studio.forget();
        }
        self.since = self.turn + 1;
        self.put(flat, window, cx);
    }

    /// Lets go of what it shows, in every window: for the end, also when a hidden window never draws the last frame of it.
    pub fn clear(&mut self, cx: &mut App) {
        self.studio.forget();
        self.since = self.turn + 1;
        let shown = match std::mem::replace(&mut self.shown, Shown::Nothing) {
            Shown::Frame(print) => Some(print.image),
            _ => None,
        };
        let under = self.under.take().map(|(image, _)| image);
        shown.into_iter().chain(under).for_each(|image| cx.drop_image(image, None));
    }

    /// The next Held is the frame that is on screen then, also if the shots before had one.
    pub fn catch(&mut self) {
        self.is_caught = false;
    }

    /// The first frame can come at once: the shaders are ready.
    pub fn is_there(&self) -> bool {
        self.studio.is_ready()
    }

    /// Nothing can be drawn on this Mac: a plain dark ground instead.
    pub fn has_failed(&self) -> bool {
        self.studio.has_failed()
    }

    /// The window shows a frame that was drawn for it.
    pub fn has_frame(&self) -> bool {
        matches!(self.shown, Shown::Frame(_))
    }

    /// It needs another frame of the window.
    fn is_moving(&self) -> bool {
        if self.has_failed() {
            return false;
        }
        let rests = self.asked.as_ref().is_none_or(|(shot, _)| flat(shot).is_some()) || self.has_still;
        !rests || self.under.is_some() || self.studio.is_busy()
    }

    /// As large as the window.
    pub fn element(&self) -> Div {
        let whole = div().absolute().inset_0();
        match &self.shown {
            _ if self.has_failed() => whole.when(!self.is_open(), |whole| whole.bg(ground())),
            Shown::Nothing => whole,
            Shown::Ground => whole.bg(ground()),
            Shown::Frame(print) => {
                let shown = self.under.as_ref().map_or(1.0, |(_, shown)| *shown);
                let under = self.under.as_ref().map(|(image, _)| painted(image.clone()));
                whole.children(under).child(painted(print.image.clone()).opacity(shown))
            }
        }
    }

    fn is_open(&self) -> bool {
        let shot = self.asked.as_ref().map(|(shot, _)| shot);
        shot.is_some_and(|shot| shot.face == Face::Clear || shot.passage.as_ref().is_some_and(|passage| passage.to == Face::Clear))
    }

    /// How light the newest frame is in a room of the window (shares), darkest and lightest: for what words need under them.
    pub fn light(&self, room: Bounds<f32>) -> [f32; 2] {
        match &self.shown {
            Shown::Frame(print) => print.light.within(room),
            _ => Light::flat(ground().l).within(room),
        }
    }

    /// The colour that is seen most of in a room of the window.
    pub fn color(&self, room: Bounds<f32>) -> [f32; 3] {
        match &self.shown {
            Shown::Frame(print) => print.light.color(room),
            _ => Light::flat(ground().l).color(room),
        }
    }

    /// One line about the frames that reached the window since the last one, for the lab.
    pub fn report(&mut self) -> String {
        let log = std::mem::take(&mut self.log);
        let (began, turn) = std::mem::replace(&mut self.began, (Instant::now(), None));
        let first = turn.and_then(|turn| log.iter().find(|seen| seen.turn >= turn));
        let first = first.map_or("none".to_owned(), |seen| format!("{:.0} ms", seen.at.duration_since(began).as_secs_f32() * 1000.0));
        let stats = |mut all: Vec<f32>| {
            all.sort_by(f32::total_cmp);
            let at = |share: f32| all.get((all.len().saturating_sub(1) as f32 * share).round() as usize).copied().unwrap_or(0.0);
            format!("{:.1} p95 {:.1} max {:.1}", all.iter().sum::<f32>() / all.len().max(1) as f32, at(0.95), at(1.0))
        };
        let gaps: Vec<f32> = log.windows(2).map(|pair| pair[1].at.duration_since(pair[0].at).as_secs_f32() * 1000.0).collect();
        let a_second = gaps.len() as f32 * 1000.0 / gaps.iter().sum::<f32>().max(1.0);
        let of = |part: fn(&Seen) -> f32| stats(log.iter().map(part).collect());
        format!(
            "film {} frames, {a_second:.0} a second; first change after {first}; gap {}; lag {}; took {}; pictures {}; join {}; detail {}",
            log.len(),
            stats(gaps),
            of(|seen| seen.lag),
            of(|seen| seen.about.took),
            of(|seen| seen.about.pictures),
            of(|seen| seen.about.join),
            of(|seen| seen.about.detail),
        )
    }
}

#[cfg(any(test, feature = "bench"))]
impl Film {
    pub fn asked(&self) -> Option<&Shot> {
        self.asked.as_ref().map(|(shot, _)| shot)
    }

    /// As if the graphics chip had stopped working.
    pub fn fail(&self) {
        self.studio.fail();
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        self.studio.close();
    }
}

fn painted(image: Arc<RenderImage>) -> Div {
    let paint = move |room, (), window: &mut Window, _: &mut App| {
        window.paint_image(room, room, Corners::default(), image, 0, false).ok();
    };
    div().absolute().inset_0().child(canvas(|_, _, _| (), paint).size_full())
}

/// Every face of a shot that shows.
fn any(shot: &Shot, is: &dyn Fn(&Face) -> bool) -> bool {
    fn inside(face: &Face, is: &dyn Fn(&Face) -> bool) -> bool {
        is(face) || matches!(face, Face::Strips(under, _) if inside(under, is))
    }
    inside(&shot.face, is) || shot.passage.as_ref().is_some_and(|passage| inside(&passage.to, is))
}

fn holds(shot: &Shot) -> bool {
    any(shot, &|face| *face == Face::Held)
}

/// Nothing had been drawn yet when it was to be held, so what stood still is Freshcoat's black.
fn unheld(mut shot: Shot) -> Shot {
    fn black(face: &mut Face) {
        match face {
            Face::Held => *face = Face::Black,
            Face::Strips(under, _) => black(under),
            _ => {}
        }
    }
    black(&mut shot.face);
    if let Some(passage) = &mut shot.passage {
        black(&mut passage.to);
    }
    shot
}

/// Something in it is drawn for this frame.
fn has_pictures(shot: &Shot) -> bool {
    shot.cards.iter().any(|card| card.is_seen() && matches!(card.print, freshcoat_render::Print::Picture(_)))
        || any(shot, &|face| matches!(face, Face::Picture(_) | Face::Strips(..) | Face::Grey | Face::Held))
}

fn has_movement(shot: &Shot) -> bool {
    let is_moved = |card: &Card| card.is_seen() && matches!(&card.print, freshcoat_render::Print::Picture(recipe) if moves(recipe));
    shot.cards.iter().any(is_moved)
        || any(shot, &|face| match face {
            Face::Picture(recipe) => moves(recipe),
            Face::Strips(_, strips) => strips.iter().any(|strip| moves(&strip.recipe)),
            _ => false,
        })
}

/// A shot that is no picture at all.
fn flat(shot: &Shot) -> Option<Shown> {
    if shot.cards.iter().any(Card::is_seen) {
        return None;
    }
    let face = match &shot.passage {
        Some(passage) if passage.done >= 1.0 => &passage.to,
        Some(passage) if passage.done > 0.0 => return None,
        _ => &shot.face,
    };
    match face {
        Face::Black => Some(Shown::Ground),
        Face::Clear => Some(Shown::Nothing),
        _ => None,
    }
}
