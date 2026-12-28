//! Draws the film on a thread of its own: always the newest shot that was asked for, one after the other.

use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use freshcoat_kit::PixelSize;
use freshcoat_render::{Cancel, Composer, Face, PhotoSource, RenderError, Shot, Still, WallpaperRenderer};
use gpui::{RenderImage, Window};
use image::{Frame, RgbaImage};

use super::{detail::Detail, light::Light};

/// The pictures of a still have twice the window's pixels, as they have on the desktop.
const STILL: f32 = 2.0;
/// But no more than so many along the longer side. A 5K display would take a gigabyte for what nobody sees.
const FINEST: f32 = 8192.0;
/// After so many failures in a row nobody waits for another frame.
const GIVES_UP: usize = 3;

pub struct Wish {
    pub shot: Shot,
    /// How far through their movement the pictures are, 0..1.
    pub share: f32,
    pub size: PixelSize,
    /// What `Face::Held` is.
    pub held: Option<Arc<RenderImage>>,
    pub is_still: bool,
    /// Later wishes have higher ones.
    pub turn: u64,
    pub since: Instant,
}

pub struct Print {
    pub image: Arc<RenderImage>,
    /// It without its cards, if a change was running in it.
    pub bare: Option<Arc<RenderImage>>,
    pub light: Light,
    pub turn: u64,
    pub is_still: bool,
    pub since: Instant,
    pub about: About,
}

/// How a frame came about, for the lab.
#[derive(Clone, Copy, Debug, Default)]
pub struct About {
    pub detail: f32,
    pub pictures: f32,
    pub join: f32,
    /// Milliseconds from its wish to when it was done.
    pub took: f32,
}

#[derive(Default)]
struct Desk {
    wish: Option<Wish>,
    print: Option<Print>,
    /// The still that is being drawn. It is out of date with the next wish.
    still: Option<Cancel>,
    is_ready: bool,
    /// The window looks for the next frame already.
    is_awaited: bool,
    is_working: bool,
    is_closed: bool,
    failed: usize,
}

struct Shared {
    desk: Mutex<Desk>,
    /// Something new was asked for.
    bell: Condvar,
    /// Something is done.
    done: Condvar,
}

#[derive(Clone)]
pub struct Studio(Arc<Shared>);

impl Studio {
    pub fn new(renderer: Arc<WallpaperRenderer>, photos: Arc<dyn PhotoSource>) -> Self {
        let shared = Arc::new(Shared { desk: Mutex::default(), bell: Condvar::new(), done: Condvar::new() });
        let own = shared.clone();
        let work = move || own.work(renderer.prepare_film(), Composer::new(renderer, photos));
        if let Err(error) = std::thread::Builder::new().name("film".into()).spawn(work) {
            eprintln!("the film has no thread: {error}");
            shared.desk().failed = GIVES_UP;
        }
        Self(shared)
    }

    pub fn ask(&self, wish: Wish) {
        let mut desk = self.0.desk();
        if let Some(still) = desk.still.take() {
            still.cancel();
        }
        desk.wish = Some(wish);
        drop(desk);
        self.0.bell.notify_one();
    }

    /// Nothing that was asked for until now is wanted any more.
    pub fn forget(&self) {
        let mut desk = self.0.desk();
        if let Some(still) = desk.still.take() {
            still.cancel();
        }
        (desk.wish, desk.print) = (None, None);
    }

    /// The newest frame that is done, once.
    pub fn take(&self) -> Option<Print> {
        self.0.desk().print.take()
    }

    /// The frame of this turn if it is done within so long.
    pub fn wait_for(&self, turn: u64, patience: Duration) -> Option<Print> {
        let is_open = |desk: &mut Desk| desk.print.as_ref().is_none_or(|print| print.turn < turn) && desk.failed == 0;
        let waited = self.0.done.wait_timeout_while(self.0.desk(), patience, is_open);
        waited.unwrap_or_else(PoisonError::into_inner).0.print.take()
    }

    /// The shaders are there, so the next frame comes at once.
    pub fn is_ready(&self) -> bool {
        self.0.desk().is_ready
    }

    pub fn is_busy(&self) -> bool {
        let desk = self.0.desk();
        desk.failed < GIVES_UP && (!desk.is_ready || desk.wish.is_some() || desk.is_working || desk.print.is_some())
    }

    pub fn has_failed(&self) -> bool {
        self.0.desk().failed >= GIVES_UP
    }

    /// Has the window drawn again as soon as there is something new to show, and leaves it alone until then: painting it costs
    /// the graphics chip time the next frame needs.
    pub fn wake(&self, window: &Window) {
        if !std::mem::replace(&mut self.0.desk().is_awaited, true) {
            self.clone().look(window);
        }
    }

    fn look(self, window: &Window) {
        window.on_next_frame(move |window, _| {
            let mut desk = self.0.desk();
            let is_coming = desk.failed < GIVES_UP && desk.print.is_none() && (desk.is_working || desk.wish.is_some() || !desk.is_ready);
            if is_coming && !desk.is_closed {
                drop(desk);
                return self.look(window);
            }
            desk.is_awaited = false;
            window.refresh();
        });
    }

    #[cfg(any(test, feature = "bench"))]
    pub fn fail(&self) {
        self.close();
        // A frame that is still being drawn would say that all is well again.
        while self.0.desk().is_working {
            std::thread::yield_now();
        }
        self.0.desk().failed = GIVES_UP;
    }

    pub fn close(&self) {
        self.forget();
        self.0.desk().is_closed = true;
        self.0.bell.notify_all();
    }
}

impl Shared {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `idle` is called once when there is nothing to do for a while.
    fn next(&self, mut idle: impl FnMut()) -> Option<(Wish, Cancel)> {
        const REST: Duration = Duration::from_millis(400);
        let mut desk = self.desk();
        let mut rests = false;
        loop {
            desk.is_working = false;
            if desk.is_closed {
                return None;
            }
            if let Some(wish) = desk.wish.take() {
                let cancel = Cancel::new();
                desk.is_working = true;
                desk.still = wish.is_still.then(|| cancel.clone());
                return Some((wish, cancel));
            }
            let (next, waited) = if rests {
                (self.bell.wait(desk).unwrap_or_else(PoisonError::into_inner), false)
            } else {
                let (next, waited) = self.bell.wait_timeout(desk, REST).unwrap_or_else(PoisonError::into_inner);
                (next, waited.timed_out())
            };
            desk = next;
            if waited && desk.wish.is_none() {
                rests = true;
                idle();
            }
        }
    }

    fn work(&self, ready: Result<(), RenderError>, mut composer: Composer) {
        if let Err(error) = ready {
            eprintln!("the film's pictures: {error}");
            self.desk().failed = GIVES_UP;
            return;
        }
        self.desk().is_ready = true;
        let (mut detail, mut held) = (Detail::default(), None);
        while let Some((wish, cancel)) = self.next(|| composer.rest()) {
            let made = draw(&mut composer, &wish, &mut held, &mut detail, &cancel);
            let mut desk = self.desk();
            match made {
                Ok(print) if !cancel.is_cancelled() => (desk.print, desk.failed) = (Some(print), 0),
                Ok(_) | Err(RenderError::Cancelled) => {}
                Err(error) => {
                    desk.failed += 1;
                    eprintln!("the film's pictures: {error}");
                }
            }
            drop(desk);
            self.done.notify_all();
        }
    }
}

fn draw(
    composer: &mut Composer,
    wish: &Wish,
    held: &mut Option<Arc<RenderImage>>,
    detail: &mut Detail,
    cancel: &Cancel,
) -> Result<Print, RenderError> {
    if held.as_ref().map(|image| image.id) != wish.held.as_ref().map(|image| image.id) {
        composer.hold(wish.held.as_deref().and_then(still))?;
        held.clone_from(&wish.held);
    }
    let work = Composer::work(&wish.shot, wish.size.aspect() as f32);
    let is_plain = wish.shot.passage.is_none() && wish.shot.cards.is_empty() && matches!(wish.shot.face, Face::Picture(_));
    let drawn_at = match wish.is_still {
        true if is_plain => still_detail(wish.size),
        true => 1.0,
        false => detail.pick(&work, wish.shot.passage.is_some(), wish.size),
    };
    composer.hurries = !wish.is_still;
    let frame = composer.compose(&wish.shot, wish.share, wish.size, drawn_at, cancel)?;
    if !wish.is_still {
        detail.learn(&work, wish.size, drawn_at, frame.pictures);
    }
    let light = Light::of(&frame.bgra, frame.width, frame.height);
    let image = |bgra: Vec<u8>| {
        let pixels = RgbaImage::from_raw(frame.width as u32, frame.height as u32, bgra);
        let pixels = pixels.ok_or_else(|| RenderError::Failed("A frame has the wrong size.".into()))?;
        Ok::<_, RenderError>(Arc::new(RenderImage::new([Frame::new(pixels)])))
    };
    let (image, bare) = (image(frame.bgra)?, frame.bare.map(image).transpose()?);
    let took = wish.since.elapsed().as_secs_f32() * 1000.0;
    Ok(Print {
        image,
        bare,
        light,
        turn: wish.turn,
        is_still: wish.is_still,
        since: wish.since,
        about: About { detail: drawn_at, pictures: frame.pictures, join: frame.join, took },
    })
}

fn still_detail(size: PixelSize) -> f32 {
    (FINEST / size.width.max(size.height) as f32).clamp(1.0, STILL)
}

fn still(image: &RenderImage) -> Option<Still<'_>> {
    let size = image.size(0);
    Some(Still { width: size.width.0 as usize, height: size.height.0 as usize, bgra: image.as_bytes(0)? })
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;
    use crate::tests::NoPhotos;

    #[test]
    fn without_shaders_nothing_is_tried_again() {
        let studio = Studio(Arc::new(Shared { desk: Mutex::default(), bell: Condvar::new(), done: Condvar::new() }));
        let own = studio.0.clone();
        let composer = Composer::new(WallpaperRenderer::shared(), Arc::new(NoPhotos));
        let works = thread::spawn(move || own.work(Err(RenderError::NoGraphics), composer));
        (0..200).take_while(|_| !works.is_finished()).for_each(|_| thread::sleep(Duration::from_millis(10)));
        let ended = works.is_finished();
        studio.close();
        assert!(ended && studio.has_failed() && !studio.is_ready() && !studio.is_busy());
    }

    #[test]
    fn a_still_is_no_larger_than_anybody_can_see() {
        let at = |width, height| still_detail(PixelSize::new(width, height));
        assert_eq!((at(3456, 2160), at(3840, 2160)), (2.0, 2.0));
        assert_eq!((at(5120, 2880), at(2880, 5120), at(10240, 2880)), (1.6, 1.6, 1.0));
    }
}
