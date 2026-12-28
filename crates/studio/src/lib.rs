//! The Studio: one picture filling the window, its layers, a tray with everything it could have, and every setting.
//!
//! The shell opens [`StudioPage`] for `Route::Studio`. What it works on is `model.draft`, or a fresh picture without one.

mod bar;
pub mod characters;
pub mod colors;
pub mod desk;
pub mod editor;
mod hand;
mod hold;
pub mod hsb;
mod kept;
mod layer_row;
mod layers;
mod look;
pub mod options;
mod own;
mod page;
mod photo_crop;
mod plan;
mod pull;
mod screens;
pub mod setting;
mod settings;
mod sheets;
mod soft;
pub mod text_geometry;
mod text_settings;
mod text_stage;
mod tray;
pub mod writer;

pub use page::StudioPage;
