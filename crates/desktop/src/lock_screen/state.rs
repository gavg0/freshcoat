//! What the pages are told.

use std::path::PathBuf;

use freshcoat_kit::Recipe;

use super::LockScreenRefusal;

#[derive(Clone, Debug, PartialEq)]
pub enum LockScreenState {
    Off,
    /// Chosen or about to be, and the extension isn't up yet.
    Starting,
    On {
        /// The Mac is locked, or System Settings shows its preview.
        playing: bool,
    },
    /// Chosen, but macOS didn't start the extension.
    NotStarted,
    /// Freshcoat isn't the chosen wallpaper.
    Refused(LockScreenRefusal),
    /// This copy has no extension or isn't in Applications.
    NotInstalled,
}

/// What is up on a display.
#[derive(Clone, Debug, PartialEq)]
pub struct LockScreenPicture {
    pub display: String,
    pub still: PathBuf,
    pub recipe: Option<Recipe>,
    pub movement: LoopState,
    /// Somebody else set another wallpaper here. Freshcoat leaves this lock screen alone until `use_again`.
    pub is_declined: bool,
    /// The app that did, where its picture says so.
    pub other_app: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoopState {
    /// This picture doesn't move.
    Still,
    /// Its film is made soon: after another one, or when the Mac isn't saving power or hot any more.
    Waiting,
    /// How far it is, 0 to 1.
    Making(f32),
    Ready(PathBuf),
    Failed(String),
}
