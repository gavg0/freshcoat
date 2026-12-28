//! What every page shares: the library as one gpui entity, where you are, pictures on screen, notices and the frame around a page.
//!
//! [`init`] comes once at start-up, after `freshcoat_ui::init`. A page reads the model in `render` and observes it:
//! `cx.observe(&model, |_, _, cx| cx.notify()).detach()`.

mod driver;
pub mod fixtures;
mod model;
mod moving;
mod navigator;
mod on_now;
mod order;
mod settings;
pub mod tips;
mod trying;
pub mod view;
mod waiting;
pub mod words;

pub use driver::{DesktopDriver, DesktopLook, LiveDriver, LockScreenNow, RecordingDriver};
pub use freshcoat_desktop::{Ahead, FilmSetup, Limit, LockScreenPicture, LockScreenRefusal, LockScreenState, LoopState, Rest};
pub use freshcoat_motion::Movement;
pub use model::library::{has_own_pictures, is_swapped, members};
pub use model::lock_screen::looks_same;
pub use model::{
    Added, Arrived, Before, Draft, DraggedImage, FilmMaker, Gone, ImageOut, Lack, LeftOver, Notice, PhotoInHand, Recent, Setting, Setup,
    Unfinished, WallpaperModel,
};
pub use moving::{Moving, Stands, together};
pub use navigator::{Like, Navigator, Origin, Route, Section};
pub use on_now::{BarText, Film, FilmTile, OnNow};
pub use order::{RingItem, RingOrder, WallpaperDrag};
pub use settings::Settings;
pub use tips::{hold_tips, tip_on};
pub use trying::{TryThis, set_try_on, try_on, try_on_recipe};
pub use view::{
    CropFrame, Detail, DraggedOut, Images, Leaving, LiveShape, LiveView, PageFrame, PhotoPeek, PictureView, Wash, crop_frame, drawn,
    framed, image_of, notices, page_frame, paint, paint_of, photo_colors, photo_part, picture, side,
};
pub use waiting::{DarkText, Waiting};
pub use words::{AccentText, HomeText, ScreenText, every, rhythm_label};

/// Text of drawn pictures is measured with macOS from here on.
pub fn init(_: &mut gpui::App) {
    freshcoat_render::set_up();
}
