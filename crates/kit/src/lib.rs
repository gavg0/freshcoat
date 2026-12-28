//! The wallpaper library without macOS: what a picture is, how collections run and how both are kept on disk.
//!
//! Text is measured by whoever draws it. Call [`set_measure`] once at start-up, before the first [`PosterLayout::block`]:
//! until then words are fitted by an estimate.

pub mod bundle;
pub mod catalog;
pub mod collection;
pub mod deleted;
pub mod effects;
pub mod folder;
pub mod geometry;
pub mod incoming;
pub mod inks;
pub mod json;
pub mod movie;
pub mod names;
pub mod own;
pub mod palette;
pub mod photo_base;
pub mod photos;
pub mod picture;
pub mod plain;
pub mod random;
pub mod recipe;
pub mod samples;
pub mod schedule;
pub mod shapes;
pub mod shuffler;
pub mod starters;
pub mod state;
pub mod styles;
pub mod sun_clock;
pub mod taste;
pub mod text_block;

pub use bundle::{Bundle, BundleError, Imported};
pub use catalog::{CharacterRamp, Param, ParamStyle};
pub use collection::{Anchor, FocusRule, IntervalSetup, LightStart, Mode, PictureSlot, SunLight, SunSetup, WallpaperCollection};
pub use deleted::deleted_now;
pub use effects::{EffectKind, Tray};
pub use folder::{ImportError, WallpaperFolder};
pub use geometry::{DisplayInfo, PixelSize, Rect, Size};
pub use incoming::{Incoming, IncomingNote, VIDEO_ENDINGS, bytes_in};
pub use inks::Inks;
pub use own::{KeptShape, Mistake, Own, OwnFile, ShapeFile, WaitingShape};
pub use palette::{Palette, RGB, linear_rgb, oklab};
pub use photo_base::{PhotoBase, PhotoBaseSource};
pub use picture::{Picture, PictureKind};
pub use random::{Dice, RandomNumberGenerator, SystemRandom};
pub use recipe::{Base, Layer, Recipe, Values, values};
pub use samples::Samples;
pub use schedule::{LightSpan, Now, Schedule};
pub use shapes::ShapeKind;
pub use shuffler::{ShuffleOptions, ShuffleText, Shuffler};
pub use starters::Starters;
pub use state::{DesktopState, DesktopStatus, DesktopStatusDisplay, DisplayMemory, FocusMode, Left, Place, Running, Showing, TryOn};
pub use styles::{Hue, Style, Wish};
pub use sun_clock::SunDay;
pub use taste::{Part, Taste, Tint};
pub use text_block::{Align, Fill, InkItem, Mark, PosterLayout, TextBlock, TypeFace, set_measure};

/// A moment, to the nanosecond. In documents it is written to the millisecond.
pub type Date = jiff::Timestamp;
pub type PictureID = String;
pub type CollectionID = String;

pub fn new_id() -> String {
    uuid::Uuid::new_v4().hyphenated().to_string()
}

/// This moment as a document keeps it, so what is in memory equals what is read back.
pub fn now() -> Date {
    let now = Date::now();
    Date::from_millisecond(now.as_millisecond()).unwrap_or(now)
}

/// `date` moved by this many seconds; the ends of time stay the ends.
pub fn adding(date: Date, seconds: f64) -> Date {
    let nanoseconds = (seconds * 1e9).round() as i128;
    Date::from_nanosecond(date.as_nanosecond().saturating_add(nanoseconds)).unwrap_or(if seconds < 0.0 { Date::MIN } else { Date::MAX })
}

/// Seconds from `from` to `to`.
pub fn seconds_between(from: Date, to: Date) -> f64 {
    (to.as_nanosecond() - from.as_nanosecond()) as f64 / 1e9
}
