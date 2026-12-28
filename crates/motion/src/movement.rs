use std::path::PathBuf;

use freshcoat_kit::{Recipe, WallpaperFolder};

use crate::moves;

/// What a picture does on the lock screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Movement {
    /// It stands still.
    Still,
    /// Freshcoat draws it moving: `Loops` makes the film.
    Drawn,
    /// It came from a video, and this is its loop. The photo's crop counts for it, too.
    Video(PathBuf),
}

impl Movement {
    /// Looks for the video on disk, so not in a frame.
    pub fn of(recipe: &Recipe, folder: &WallpaperFolder) -> Self {
        if moves(recipe) {
            return Self::Drawn;
        }
        // With anything on top it is a drawing of its first frame.
        let video = recipe.photo().filter(|_| recipe.is_plain_photo()).and_then(|photo| folder.video_of(&photo.source));
        video.map_or(Self::Still, Self::Video)
    }

    pub fn moves(&self) -> bool {
        *self != Self::Still
    }
}
