use std::{
    cell::RefCell,
    collections::HashMap,
    ops::Deref,
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU64, Ordering::Relaxed},
    },
};

use freshcoat_render::{Drawn, room};
use gpui::{App, RenderImage, Window, WindowId};
use image::{Frame, RgbaImage};

/// For what is shown once and by nobody else. Copies the pixels: a large one belongs on another thread.
pub fn image_of(drawn: &Drawn) -> Option<Arc<RenderImage>> {
    let pixels = RgbaImage::from_raw(drawn.width as u32, drawn.height as u32, drawn.bgra.to_vec())?;
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

/// An image and the pixels it was made from. gpui paints from its own copy in graphics memory and asks for these again only
/// after it let go of that. So while a window paints it they can be lent to the kernel: they don't count as Freshcoat's
/// memory, and when somebody else needs the room, often after seconds already, they are gone.
pub(super) struct Sheet {
    image: Arc<RenderImage>,
    /// The window that painted it last, and in which frame. After a frame without it gpui may let go of its copy.
    window: AtomicU64,
    frame: AtomicU64,
    pixels: AtomicU8,
}

/// Whose the pixels are.
const OURS: u8 = 0;
const LENT: u8 = 1;
const LOST: u8 = 2;

impl Sheet {
    /// Copies the pixels: a large one belongs on another thread.
    pub fn new(drawn: &Drawn) -> Option<Arc<Self>> {
        let image = image_of(drawn)?;
        Some(Arc::new(Self { image, window: AtomicU64::new(0), frame: AtomicU64::new(0), pixels: AtomicU8::new(OURS) }))
    }

    pub fn pixels(&self) -> &[u8] {
        self.image.as_bytes(0).unwrap_or_default()
    }

    /// Lends the pixels to the kernel until somebody needs them.
    pub fn lend(&self) {
        if self.pixels.load(Relaxed) == OURS && room::lend(self.pixels()) {
            self.pixels.store(LENT, Relaxed);
        }
    }

    /// Whether the last frame of a window has it, asked between two frames.
    pub fn is_painted(&self) -> bool {
        let window = self.window.load(Relaxed);
        window != 0 && self.frame.load(Relaxed) == frame(window)
    }

    /// Takes the pixels back. False when they are gone.
    pub fn wake(&self) -> bool {
        if self.pixels.load(Relaxed) == LENT {
            // The kernel says it only once.
            self.pixels.store(if room::take_back(self.pixels()) { OURS } else { LOST }, Relaxed);
        }
        self.pixels.load(Relaxed) == OURS
    }

    /// Whether this window can paint it, asked before a frame is painted. `None` for a window that isn't known yet.
    pub fn is_there(&self, window: Option<WindowId>) -> bool {
        window.is_some_and(|window| self.window.load(Relaxed) == window.as_u64()) && self.is_painted() || self.wake()
    }

    /// The image, for painting it right now. `is_new`: also when the last frame didn't have it.
    pub fn painted(&self, is_new: bool, window: &Window) -> Option<Arc<RenderImage>> {
        let (name, now) = (name(window), begun(window));
        let was_there = self.window.load(Relaxed) == name && self.frame.load(Relaxed) + 1 >= now;
        (was_there || is_new && self.wake()).then(|| {
            self.window.store(name, Relaxed);
            self.frame.store(now, Relaxed);
            self.image.clone()
        })
    }

    /// Leaves graphics memory, of this window or of all.
    pub fn unload(&self, window: Option<&mut Window>, cx: &mut App) {
        self.window.store(0, Relaxed);
        cx.drop_image(self.image.clone(), window);
    }
}

impl Deref for Sheet {
    type Target = RenderImage;

    fn deref(&self) -> &RenderImage {
        &self.image
    }
}

/// Never 0.
fn name(window: &Window) -> u64 {
    window.window_handle().window_id().as_u64()
}

thread_local! {
    /// How many frames with images each window painted, and whether the next one is on its way.
    static FRAMES: RefCell<HashMap<u64, (u64, bool)>> = RefCell::default();
}

fn frame(window: u64) -> u64 {
    FRAMES.with_borrow(|frames| frames.get(&window).map_or(0, |(frame, _)| *frame))
}

/// Every image calls this in prepaint, which is over for all of a window before the first one is painted.
pub(super) fn begins(window: &Window) {
    FRAMES.with_borrow_mut(|frames| frames.entry(name(window)).or_default().1 = true);
}

/// The number of the frame that is being painted.
fn begun(window: &Window) -> u64 {
    FRAMES.with_borrow_mut(|frames| {
        let (frame, is_next) = frames.entry(name(window)).or_default();
        *frame += u64::from(std::mem::take(is_next));
        *frame
    })
}
