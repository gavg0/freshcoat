use std::collections::BTreeMap;
use std::fs;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use freshcoat_kit::{PixelSize, Recipe, WallpaperFolder};
use objc2::rc::autoreleasepool;
use objc2_core_graphics::{CGColorSpace, CGImageAlphaInfo};
use serde::{Deserialize, Serialize};

use crate::{Bitmap, Cancel, Hues, MacAccent, PhotoSource, PictureCache, Quality, WallpaperRenderer, cg};

/// What a drawn picture looks like as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureTone {
    /// 0…1
    pub brightness: f64,
    /// The macOS accent that fits it.
    pub accent: MacAccent,
    /// None: measured by a version that didn't look for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hues: Option<Hues>,
}

impl PictureTone {
    /// Between Slow Halo at sunset (0.38), which reads as dark, and Ember Halo (0.39), which doesn't.
    pub const LIMIT: f64 = 0.385;

    pub fn is_dark(&self) -> bool {
        self.brightness < Self::LIMIT
    }
}

type Tones = BTreeMap<String, PictureTone>;

/// How bright pictures are and which accent fits them, each measured once.
///
/// Remembered in `desktop/tones.json`. Losing it only costs another measurement. Clones share everything.
#[derive(Clone)]
pub struct ToneMeter(Arc<Meter>);

struct Meter {
    folder: WallpaperFolder,
    photos: Arc<dyn PhotoSource>,
    renderer: Arc<WallpaperRenderer>,
    memory: Mutex<Memory>,
}

#[derive(Default)]
struct Memory {
    tones: Tones,
    /// When the file that was read last was written.
    read: Option<SystemTime>,
    /// Measured here.
    own: Tones,
    is_saving: bool,
}

impl ToneMeter {
    /// Any smaller, and engraved lines and dots blur into a grey the desktop never shows.
    const SIZE: PixelSize = PixelSize { width: 960, height: 600 };
    /// Measurements that finish close together are written together.
    const PAUSE: Duration = Duration::from_secs(1);
    /// Every edit of a picture leaves an entry behind. Past this many, only this run's stay.
    const MOST: usize = 4000;

    pub fn new(folder: WallpaperFolder, photos: Arc<dyn PhotoSource>, renderer: Arc<WallpaperRenderer>) -> Self {
        let mut memory = Memory::default();
        read_file(&folder, &mut memory);
        Self(Arc::new(Meter { folder, photos, renderer, memory: Mutex::new(memory) }))
    }

    /// None when it wasn't measured yet. An older measurement may lack the hues. Cheap enough to ask while drawing a page.
    pub fn known(&self, recipe: &Recipe) -> Option<PictureTone> {
        let key = Self::key(recipe);
        self.memory().tones.get(&key).copied()
    }

    /// Draws the picture, so not on the main thread. None when it can't be drawn: its photo isn't on this Mac yet, for
    /// example. Then the next call tries again.
    pub fn measure(&self, recipe: &Recipe, cancel: &Cancel) -> Option<PictureTone> {
        let key = Self::key(recipe);
        {
            let mut memory = self.memory();
            if !memory.tones.contains_key(&key) {
                read_file(&self.0.folder, &mut memory);
            }
            if let Some(there) = memory.tones.get(&key).filter(|there| there.hues.is_some()) {
                return Some(*there);
            }
        }
        let picture = self.0.renderer.image(recipe, Self::SIZE, Quality::Full, &*self.0.photos, cancel).ok()?;
        let tone =
            PictureTone { brightness: Self::brightness(&picture)?, accent: MacAccent::fitting(&picture), hues: Some(Hues::of(&picture)) };
        let saves = {
            let mut memory = self.memory();
            memory.tones.insert(key.clone(), tone);
            memory.own.insert(key, tone);
            !std::mem::replace(&mut memory.is_saving, true)
        };
        if saves {
            let meter = self.clone();
            let started = std::thread::Builder::new().name("tones".into()).spawn(move || {
                std::thread::sleep(Self::PAUSE);
                meter.save();
            });
            if started.is_err() {
                self.save();
            }
        }
        Some(tone)
    }

    pub fn key(recipe: &Recipe) -> String {
        PictureCache::key(recipe, Self::SIZE)
    }

    /// 0…1, the average grey of the whole picture.
    pub fn brightness(picture: &Bitmap) -> Option<f64> {
        const WIDTH: usize = 32;
        const HEIGHT: usize = 20;
        let mut bytes = [0_u8; WIDTH * HEIGHT];
        autoreleasepool(|_| {
            let canvas = cg::context(&mut bytes, WIDTH, HEIGHT, 1, &*CGColorSpace::new_device_gray()?, CGImageAlphaInfo::None.0).ok()?;
            canvas.draw(&*picture.image().ok()?, cg::rect(0.0, 0.0, WIDTH as f64, HEIGHT as f64));
            Some(())
        })?;
        let sum: u64 = bytes.iter().map(|byte| u64::from(*byte)).sum();
        Some((sum as f64 / bytes.len() as f64 / 255.0 * 10_000.0).round() / 10_000.0)
    }

    /// Writes what was measured here now, for example when the app quits. It happens by itself a second after a measurement.
    pub fn save(&self) {
        let own = {
            let mut memory = self.memory();
            memory.is_saving = false;
            memory.own.clone()
        };
        let folder = &self.0.folder;
        // The library was deleted meanwhile: writing would bring its folder back.
        if own.is_empty() || !folder.root.exists() {
            return;
        }
        let stored: Tones = folder.read(&folder.tones()).unwrap_or_default();
        let mut all = stored.clone();
        all.extend(own.iter().map(|(key, tone)| (key.clone(), *tone)));
        if all != stored {
            let _ = folder.write(if all.len() > Self::MOST { &own } else { &all }, &folder.tones());
        }
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.0.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn read_file(folder: &WallpaperFolder, memory: &mut Memory) {
    let Ok(written) = fs::metadata(folder.tones()).and_then(|about| about.modified()) else { return };
    if memory.read == Some(written) {
        return;
    }
    let Some(stored) = folder.read::<Tones>(&folder.tones()) else { return };
    memory.read = Some(written);
    for (key, tone) in stored {
        memory.tones.entry(key).or_insert(tone);
    }
}
