//! Photos and written words that stay in graphics memory for a while, because the next drawing needs them again.

use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use crate::RenderError;
use crate::gpu::Texture;
use crate::renderer::lock;

type PhotoLoad = Arc<OnceLock<Result<Texture, RenderError>>>;

struct HeldPhoto {
    key: String,
    is_large: bool,
    /// Drawings of the same photo wait for one load.
    load: PhotoLoad,
}

/// The photos in graphics memory.
pub struct PhotoHold {
    rest: Duration,
    most: usize,
    list: Mutex<Vec<HeldPhoto>>,
    /// When they go. Some while a thread waits for it.
    until: Mutex<Option<Instant>>,
}

impl PhotoHold {
    pub fn new(rest: Duration, most: usize) -> Self {
        Self { rest, most, list: Mutex::default(), until: Mutex::default() }
    }

    pub fn get(&self, key: String, is_large: bool, make: impl FnOnce() -> Result<Texture, RenderError>) -> Result<Texture, RenderError> {
        let load = {
            let mut list = lock(&self.list);
            if let Some(known) = list.iter().find(|photo| photo.key == key) {
                known.load.clone()
            } else {
                let load = PhotoLoad::default();
                list.push(HeldPhoto { key, is_large, load: load.clone() });
                // A large one takes 140 MB.
                if list.iter().filter(|photo| photo.is_large).count() > 2
                    && let Some(oldest) = list.iter().position(|photo| photo.is_large)
                {
                    list.remove(oldest);
                }
                if list.len() > self.most {
                    list.remove(0);
                }
                load
            }
        };
        let result = load.get_or_init(make).clone();
        if result.is_err() {
            lock(&self.list).retain(|photo| !Arc::ptr_eq(&photo.load, &load));
        }
        result
    }

    pub fn release_later(this: &Arc<Self>) {
        let mut until = lock(&this.until);
        let waits = until.is_some();
        *until = Some(Instant::now() + this.rest);
        if waits {
            return;
        }
        let hold = Arc::downgrade(this);
        let started = std::thread::Builder::new().name("photo rest".into()).spawn(move || Self::rest(&hold));
        if started.is_err() {
            *until = None;
        }
    }

    /// Lets go of those whose key isn't kept.
    pub fn retain(&self, keeps: impl Fn(&str) -> bool) {
        lock(&self.list).retain(|held| keeps(&held.key));
    }

    pub fn len(&self) -> usize {
        lock(&self.list).len()
    }

    fn rest(hold: &Weak<Self>) {
        loop {
            let Some(this) = hold.upgrade() else { return };
            let left = {
                let mut until = lock(&this.until);
                let left = until.map_or(Duration::ZERO, |until| until.saturating_duration_since(Instant::now()));
                if left.is_zero() {
                    *until = None;
                    lock(&this.list).clear();
                    return;
                }
                left
            };
            drop(this);
            std::thread::sleep(left);
        }
    }
}
