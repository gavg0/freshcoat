//! A picture that moves in its place. A thread draws or decodes its frames, always one ahead, and hands each over when it is due
//! and the one before was painted. So nothing happens while nobody sees it, and there are never more than three frames in memory.
//! They lie over the still, which stays where it is: stopping only means fading them out.

use std::{
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use freshcoat_kit::{PhotoBase, PixelSize, Recipe};
use freshcoat_motion::{Movement, Reel, SECONDS};
use freshcoat_render::{Cancel, Drawn, PhotoSource, Quality, RenderError, WallpaperRenderer};
use freshcoat_ui::{Follow, Motion};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Styled, Task, Window, canvas, div};

use super::{
    images::{Fit, Images},
    live_view::LiveView,
    pace::{Clock, Pace, Step},
    sheet::{Sheet, begins},
};

/// The frames come in over the still and leave it behind again.
const OVER: Motion = Motion::Ease(0.25);
/// Of a drawn picture, in seconds.
const INTERVAL: f64 = 1.0 / 30.0;

/// The frames of one picture in one view.
pub(super) struct Playing {
    recipe: Recipe,
    desk: Arc<Desk>,
    up: Option<Frame>,
    shown: Follow,
    /// On its way out.
    ends: bool,
    /// Its thread stopped by itself: no more frames come.
    pub is_over: bool,
    _frames: Task<()>,
}

pub(super) struct Frame {
    number: u64,
    sheet: Arc<Sheet>,
}

impl Playing {
    /// Nothing for a picture that stands still.
    pub fn start(recipe: &Recipe, movement: Movement, size: PixelSize, cx: &mut Context<LiveView>, tools: Tools) -> Option<Self> {
        let film = match movement {
            Movement::Still => return None,
            Movement::Drawn => Film::Drawn { recipe: recipe.clone(), tools },
            Movement::Video(file) => Film::Video { file, photo: recipe.photo()?.clone() },
        };
        let (sender, frames) = async_channel::bounded(1);
        let desk = Arc::new(Desk::new(size));
        let own = desk.clone();
        let started = thread::Builder::new().name("moving picture".into()).spawn(move || {
            if let Err(problem) = own.work(film, &sender) {
                let _ = sender.force_send(Err(problem));
            }
        });
        started.ok()?;
        let follow = cx.spawn(async move |this, cx| {
            while let Ok(frame) = frames.recv().await {
                if this.update(cx, |this, cx| this.next_frame(frame, cx)).is_err() {
                    return;
                }
            }
        });
        Some(Self { recipe: recipe.clone(), desk, up: None, shown: Follow::new(0.0, OVER), ends: false, is_over: false, _frames: follow })
    }

    pub fn is_of(&self, recipe: Option<&Recipe>) -> bool {
        Some(&self.recipe) == recipe
    }

    /// The one before leaves graphics memory with the next frame of the window.
    pub fn put(&mut self, frame: Frame, cx: &mut App) {
        Images::pass(&frame.sheet, cx);
        if let Some(before) = self.up.replace(frame) {
            before.sheet.unload(None, cx);
        }
    }

    pub fn end(mut self, cx: &mut App) {
        if let Some(last) = self.up.take() {
            last.sheet.unload(None, cx);
        }
    }

    pub fn goes_on(&mut self, size: PixelSize) {
        self.desk.resize(size);
        self.ends = false;
        if self.up.is_some() && self.shown.target() < 1.0 {
            self.shown.to_with(1.0, OVER);
        }
    }

    /// Lets the still show again. It goes on moving meanwhile.
    pub fn fade(&mut self, motion: Option<Motion>) {
        self.ends = true;
        if self.shown.target() > 0.0 {
            self.shown.to_with(0.0, motion.unwrap_or(OVER));
        }
    }

    /// How much of it is there in this frame.
    pub fn step(&mut self, window: &Window) -> f32 {
        self.shown.now(window)
    }

    /// Whether the still can't be seen.
    pub fn covers(&self) -> bool {
        self.shown.at() >= 1.0
    }

    pub fn is_gone(&self) -> bool {
        self.ends && !self.shown.is_moving()
    }

    pub fn element(&self, fit: Fit, opacity: f32) -> Option<AnyElement> {
        let Frame { number, sheet } = self.up.as_ref()?;
        let (number, sheet, desk) = (*number, sheet.clone(), self.desk.clone());
        let paint = canvas(
            |_, window, _| begins(window),
            move |room, (), window, _| {
                // Scrolled out of sight it waits like in a window nobody sees.
                if window.content_mask().bounds.intersects(&room) {
                    fit.paint(room, &sheet, false, window);
                    desk.painted(number);
                }
            },
        );
        Some(div().absolute().inset_0().opacity(opacity).child(paint.size_full()).into_any_element())
    }

    pub fn report(&self) -> String {
        self.desk.state().report.clone()
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.desk.close();
    }
}

/// What a drawn picture is drawn with.
pub(super) struct Tools {
    pub renderer: Arc<WallpaperRenderer>,
    pub photos: Arc<dyn PhotoSource>,
}

enum Film {
    Drawn { recipe: Recipe, tools: Tools },
    Video { file: PathBuf, photo: PhotoBase },
}

/// A film opened on its thread.
enum Source {
    Drawn { recipe: Recipe, tools: Tools },
    Video { reel: Reel, photo: PhotoBase },
}

impl Source {
    fn open(film: Film, cancel: &Cancel) -> Result<Self, RenderError> {
        Ok(match film {
            Film::Drawn { recipe, tools } => Self::Drawn { recipe, tools },
            Film::Video { file, photo } => Self::Video { reel: Reel::open_until(&file, cancel).map_err(unplayable)?, photo },
        })
    }

    /// A video keeps its own pace: any other would show some frames longer than others.
    fn interval(&self) -> f64 {
        match self {
            Self::Drawn { .. } => INTERVAL,
            Self::Video { reel, .. } => 1.0 / reel.rate().min(60.0),
        }
    }

    /// The frame so many seconds into the movement. Nothing when it is still the one before.
    fn frame(&mut self, at: f64, step: Step, cancel: &Cancel) -> Result<Option<Drawn>, RenderError> {
        match self {
            Self::Drawn { recipe, tools } => {
                let share = (at / SECONDS).rem_euclid(1.0) as f32;
                let Tools { renderer, photos } = tools;
                freshcoat_motion::frame(renderer, recipe, share, step.size, step.quality, &**photos, cancel)?.drawn().map(Some)
            }
            Self::Video { reel, photo } => {
                let part = photo.crop(reel.size().aspect() as f32, step.size.aspect() as f32);
                reel.frame(at, step.size, part).map_err(unplayable)
            }
        }
    }
}

fn unplayable(error: freshcoat_motion::FilmError) -> RenderError {
    RenderError::Failed(error.to_string())
}

/// Between the view and its thread.
struct Desk {
    state: Mutex<State>,
    bell: Condvar,
    cancel: Cancel,
}

struct State {
    size: PixelSize,
    handed: u64,
    handed_at: Instant,
    painted: u64,
    /// How long the last one waited until it was painted.
    lag: Option<Duration>,
    is_closed: bool,
    report: String,
}

type Frames = async_channel::Sender<Result<Frame, RenderError>>;

impl Desk {
    fn new(size: PixelSize) -> Self {
        let state = State { size, handed: 0, handed_at: Instant::now(), painted: 0, lag: None, is_closed: false, report: String::new() };
        Self { state: Mutex::new(state), bell: Condvar::new(), cancel: Cancel::new() }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn resize(&self, size: PixelSize) {
        if size.width > 0 && size.height > 0 {
            self.state().size = size;
        }
    }

    fn painted(&self, number: u64) {
        let mut state = self.state();
        if number > state.painted {
            (state.painted, state.lag) = (number, Some(state.handed_at.elapsed()));
            drop(state);
            self.bell.notify_one();
        }
    }

    fn close(&self) {
        self.state().is_closed = true;
        self.cancel.cancel();
        self.bell.notify_all();
    }

    /// Waits until the last frame was painted and the next one is due, and gives its number and how long the last one
    /// waited. Nothing when it is over.
    fn wait(&self, due: Instant) -> Option<(u64, Option<Duration>)> {
        let mut state = self.state();
        loop {
            if state.is_closed {
                return None;
            }
            let left = due.saturating_duration_since(Instant::now());
            state = if state.painted < state.handed {
                self.bell.wait(state).unwrap_or_else(PoisonError::into_inner)
            } else if left.is_zero() {
                return Some((state.handed + 1, state.lag.take()));
            } else {
                self.bell.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0
            };
        }
    }

    fn work(&self, film: Film, frames: &Frames) -> Result<(), RenderError> {
        let done = self.play(film, frames);
        if self.state().is_closed { Ok(()) } else { done }
    }

    fn play(&self, film: Film, frames: &Frames) -> Result<(), RenderError> {
        let mut source = Source::open(film, &self.cancel)?;
        let interval = source.interval();
        let mut pace = Pace::new(self.state().size, interval, matches!(source, Source::Drawn { .. }));
        if let Source::Drawn { .. } = source {
            self.rehearse(&mut source, &mut pace)?;
        }
        let mut clock = Clock::new(interval, Instant::now());
        loop {
            let place = self.state().size;
            if place != pace.place {
                pace.fit(place);
            }
            let (began, step) = (Instant::now(), pace.step());
            let made = match source.frame(clock.at, step, &self.cancel)? {
                Some(drawn) => Some(Sheet::new(&drawn).ok_or(RenderError::TooLarge)?),
                None => None,
            };
            let took = began.elapsed();
            let Some((number, lag)) = self.wait(clock.due()) else { return Ok(()) };
            if let Some(sheet) = made {
                pace.took(took);
                let mut state = self.state();
                (state.handed, state.handed_at) = (number, Instant::now());
                state.report = report(number, step, pace.cost());
                drop(state);
                if frames.force_send(Ok(Frame { number, sheet })).is_err() {
                    return Ok(());
                }
            }
            clock.go_on(Instant::now(), lag);
        }
    }

    /// Finds out how large the frames can be before the first one is seen, so they don't get sharper in front of you. The very
    /// first one doesn't count: it makes what the others are drawn with.
    fn rehearse(&self, source: &mut Source, pace: &mut Pace) -> Result<(), RenderError> {
        // At 0 it would be the still, which is drawn another way.
        let mut draw = |step: Step| {
            let began = Instant::now();
            source.frame(0.001, step, &self.cancel).map(|_| began.elapsed())
        };
        pace.begin_small();
        draw(pace.step())?;
        // The quicker of two: once is easily disturbed.
        while pace.climb(draw(pace.step())?.min(draw(pace.step())?)) {}
        Ok(())
    }
}

fn report(number: u64, step: Step, cost: f64) -> String {
    let quality = if step.quality == Quality::Full { "smooth" } else { "plain" };
    format!("frame {number}, {} {quality}, {:.1} ms each", step.size.text(), Duration::from_secs_f64(cost).as_secs_f64() * 1000.0)
}

#[cfg(test)]
mod tests {
    use freshcoat_kit::{PhotoBaseSource, Samples};

    use super::*;

    struct NoPhotos;

    impl PhotoSource for NoPhotos {
        fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
            None
        }
    }

    const SIZE: PixelSize = PixelSize { width: 420, height: 260 };

    fn recipe() -> Recipe {
        Samples::pictures().iter().find(|picture| freshcoat_motion::moves(&picture.recipe)).expect("one that moves").recipe.clone()
    }

    fn film() -> Film {
        Film::Drawn { recipe: recipe(), tools: Tools { renderer: WallpaperRenderer::shared(), photos: Arc::new(NoPhotos) } }
    }

    type Coming = async_channel::Receiver<Result<Frame, RenderError>>;

    fn start(film: Film) -> (Arc<Desk>, Coming, thread::JoinHandle<Result<(), RenderError>>) {
        let desk = Arc::new(Desk::new(SIZE));
        let (sender, frames) = async_channel::bounded(1);
        let own = desk.clone();
        (desk, frames, thread::spawn(move || own.work(film, &sender)))
    }

    #[test]
    fn it_begins_with_the_still_and_moves_from_there() {
        let (desk, frames, work) = start(film());
        let still = WallpaperRenderer::shared().image(&recipe(), SIZE, Quality::Full, &NoPhotos, &Cancel::new()).expect("a still");
        let apart = |frame: &Frame| {
            let pixels = still.size().width as usize * still.size().height as usize;
            let sum: u64 = still.bgra.iter().zip(frame.sheet.pixels()).map(|(one, two)| u64::from(one.abs_diff(*two))).sum();
            sum as f64 / pixels as f64 / 3.0
        };
        let first = frames.recv_blocking().expect("a frame").expect("drawn");
        // The smooth one or the plain one, whichever this Mac has time for.
        assert!(first.number == 1 && apart(&first) < 4.0, "{}", apart(&first));
        let mut last = first;
        for number in 2..=60 {
            desk.painted(last.number);
            last = frames.recv_blocking().expect("a frame").expect("drawn");
            assert_eq!(last.number, number);
        }
        assert!(apart(&last) > 0.05, "{}", apart(&last));
        desk.close();
        assert_eq!(work.join().expect("no panic"), Ok(()));
    }

    #[test]
    fn nothing_is_drawn_for_a_window_nobody_sees() {
        let (desk, frames, work) = start(film());
        let first = frames.recv_blocking().expect("a frame").expect("drawn");
        thread::sleep(Duration::from_millis(300));
        assert!(frames.is_empty(), "the first one was never painted");
        desk.painted(first.number);
        assert_eq!(frames.recv_blocking().expect("a frame").expect("drawn").number, 2);
        // An older one that is painted once more changes nothing.
        desk.painted(first.number);
        thread::sleep(Duration::from_millis(200));
        assert!(frames.is_empty());
        desk.close();
        assert_eq!(work.join().expect("no panic"), Ok(()));
        assert!(frames.recv_blocking().is_err(), "the thread is gone");
    }

    #[test]
    fn a_film_that_is_gone_says_so() {
        let photo = PhotoBase::file("gone.heic");
        let (_desk, _frames, work) = start(Film::Video { file: "/nowhere/gone.mov".into(), photo });
        assert!(matches!(work.join().expect("no panic"), Err(RenderError::Failed(_))));
    }
}
