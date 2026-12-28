//! The introduction: six scenes, each a picture as large as the window that Freshcoat draws while you look at it.

pub mod desk;
mod life;
mod mine;
mod motion;
mod page;
mod place;
mod press;
mod read;
pub mod scene;
pub mod scenes;
#[cfg(test)]
mod tests;
mod words;

use std::rc::Rc;

use freshcoat_desktop::LoginItemStatus;

pub use page::{Welcome, WelcomeDid};

/// Opening at login, which only the app itself can switch.
#[derive(Clone)]
pub struct LoginSwitch {
    pub status: Rc<dyn Fn() -> LoginItemStatus>,
    pub set: Rc<dyn Fn(bool) -> Result<(), String>>,
}
