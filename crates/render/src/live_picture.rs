use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use freshcoat_kit::{PixelSize, Recipe};

use crate::{Cancel, Drawn, PhotoSource, Quality, RenderError, WallpaperRenderer};

/// A drawing for the screen. One that fades comes in over the last; a step of a drag takes its place.
#[derive(Clone, Debug)]
pub struct LiveFrame {
    pub picture: Result<Drawn, RenderError>,
    /// What `show` returned for it.
    pub wish: u64,
    pub is_sharp: bool,
    pub fades: bool,
}

/// The picture as you work on it, on a thread of its own. Drafts follow the hand one after the other, always the newest; once
/// it rests, the sharp one comes.
pub struct LivePicture {
    /// Only ever holds the newest one.
    pub frames: Receiver<LiveFrame>,
    inner: Arc<Inner>,
}

struct Inner {
    renderer: Arc<WallpaperRenderer>,
    photos: Arc<dyn PhotoSource>,
    state: Mutex<State>,
    bell: Condvar,
}

#[derive(Default)]
struct State {
    wish: Option<Wish>,
    turn: u64,
    sharp: Cancel,
    is_closed: bool,
}

#[derive(Clone)]
struct Wish {
    recipe: Recipe,
    size: PixelSize,
    fades: bool,
    turn: u64,
}

impl LivePicture {
    /// How long the hand rests before the sharp one is drawn.
    pub const REST: Duration = Duration::from_millis(150);
    const DRAFT_PIXELS: f64 = 1152.0 * 720.0;

    pub fn new(renderer: Arc<WallpaperRenderer>, photos: Arc<dyn PhotoSource>) -> Self {
        let (sender, frames) = async_channel::bounded(1);
        let inner = Arc::new(Inner { renderer, photos, state: Mutex::default(), bell: Condvar::new() });
        let own = inner.clone();
        let _ = std::thread::Builder::new().name("live picture".into()).spawn(move || own.work(&sender));
        Self { frames, inner }
    }

    /// Draws this next. `fades` for a jump (another effect, undo), not for the steps of a drag.
    pub fn show(&self, recipe: &Recipe, size: PixelSize, fades: bool) -> u64 {
        let mut state = self.inner.state();
        if state.wish.as_ref().is_some_and(|wish| wish.recipe == *recipe && wish.size == size) {
            return state.turn;
        }
        state.turn += 1;
        let turn = state.turn;
        state.wish = Some(Wish { recipe: recipe.clone(), size, fades, turn });
        // The draft on its way is nearly done, and stopping every one of them would show nothing while you drag.
        state.sharp.cancel();
        drop(state);
        self.inner.bell.notify_one();
        turn
    }

    /// The same once more, after a problem.
    pub fn again(&self) {
        let Some(last) = self.inner.state().wish.take() else { return };
        self.show(&last.recipe, last.size, true);
    }

    /// The window's shape with about 1152 × 720 pixels, and never longer than the small copy of a photo.
    pub fn draft_size(size: PixelSize) -> PixelSize {
        let aspect = size.aspect();
        let width = (Self::DRAFT_PIXELS * aspect).sqrt().min(1400.0).min(1400.0 * aspect).min(size.width.into());
        PixelSize::new(width.round() as u32, (width / aspect).round() as u32)
    }
}

impl Drop for LivePicture {
    fn drop(&mut self) {
        let mut state = self.inner.state();
        state.is_closed = true;
        state.sharp.cancel();
        drop(state);
        self.inner.bell.notify_all();
    }
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn work(&self, frames: &Sender<LiveFrame>) {
        let mut done = 0;
        while let Some(wish) = self.next(done) {
            done = wish.turn;
            let draft = LivePicture::draft_size(wish.size);
            let picture = self.draw(&for_draft(&wish.recipe), draft, Quality::Draft, &Cancel::new());
            self.send(frames, LiveFrame { picture, wish: wish.turn, is_sharp: false, fades: wish.fades });
            let Some(cancel) = self.rests(done) else { continue };
            let picture = self.draw(&wish.recipe, wish.size, Quality::Full, &cancel);
            if !cancel.is_cancelled() {
                self.send(frames, LiveFrame { picture, wish: wish.turn, is_sharp: true, fades: true });
            }
        }
    }

    fn draw(&self, recipe: &Recipe, size: PixelSize, quality: Quality, cancel: &Cancel) -> Result<Drawn, RenderError> {
        self.renderer.image(recipe, size, quality, &*self.photos, cancel)?.drawn()
    }

    fn send(&self, frames: &Sender<LiveFrame>, frame: LiveFrame) {
        let _ = frames.force_send(frame);
    }

    /// Waits for a wish newer than the last one drawn.
    fn next(&self, done: u64) -> Option<Wish> {
        let mut state = self.state();
        loop {
            if state.is_closed {
                return None;
            }
            if let Some(wish) = state.wish.clone().filter(|wish| wish.turn != done) {
                return Some(wish);
            }
            state = self.bell.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Nothing else was asked for in a while.
    fn rests(&self, done: u64) -> Option<Cancel> {
        let until = Instant::now() + LivePicture::REST;
        let mut state = self.state();
        loop {
            if state.is_closed || state.turn != done {
                return None;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                state.sharp = Cancel::new();
                return Some(state.sharp.clone());
            }
            state = self.bell.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

/// A photo as it is would be read from its file for every draft. A trace of grain nobody can see keeps it on the GPU.
fn for_draft(recipe: &Recipe) -> Recipe {
    let mut copy = recipe.clone();
    if recipe.photo().is_some() && recipe.grain == 0.0 && recipe.vignette == 0.0 && recipe.light.is_none() {
        copy.grain = 0.000_01;
    }
    copy
}
