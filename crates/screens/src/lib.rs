//! Displays: how one is drawn, how several stand beside each other. And Try on: a picture on the real desktop, with a panel to
//! leave it on or to go back, for every page.
//!
//! The app calls [`init`] once after `freshcoat_model::init`. From then on `freshcoat_model::try_on` ends up here, too.

mod cross;
pub mod display;
mod pictures;
mod strip;
pub mod try_on;

pub use display::{DisplayShape, DisplayTile, beside};
pub use try_on::{Backstage, LiveBackstage, Moment, RecordingBackstage, Shell, TryOnSession, TryOnView, init, init_with, try_on};
