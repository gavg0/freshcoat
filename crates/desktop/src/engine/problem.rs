use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopProblem {
    Refused(String),
    TooOften,
    NothingToPutBack,
    BeforeIsGone,
    MovingLandscape,
    StillRuns,
    FullScreen,
}

impl fmt::Display for DesktopProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Refused(reason) => return write!(f, "macOS didn't take the picture: {reason}"),
            Self::TooOften => "The picture changed too often in a minute, so Freshcoat waits a moment.",
            Self::NothingToPutBack => "macOS doesn't say which wallpaper is on, so it couldn't be put back after trying one on.",
            Self::BeforeIsGone => "The wallpaper from before was deleted, so it couldn't be put back.",
            Self::MovingLandscape => "A moving macOS landscape was on. Only System Settings can bring it back.",
            Self::StillRuns => "Freshcoat still shows a picture on this display.",
            Self::FullScreen => "A full-screen app is in front on this display. Once you leave it, your wallpaper comes back.",
        })
    }
}

impl std::error::Error for DesktopProblem {}

/// Why a picture can't be tried on a display. Set works in the cases where only the way back is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TryOnProblem {
    MovingLandscape,
    /// macOS doesn't say what is on.
    Unnamed,
    /// The file of the wallpaper that is on was deleted.
    FileIsGone,
    /// There is no desktop to see it on.
    FullScreen,
}

impl TryOnProblem {
    /// Whether setting the picture for good would work instead.
    pub fn can_set(self) -> bool {
        self != Self::FullScreen
    }
}

impl fmt::Display for TryOnProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::MovingLandscape => {
                "A moving macOS landscape is on, and only System Settings can bring it back. So it can't be put back after trying one on."
            }
            Self::Unnamed => "macOS doesn't say which wallpaper is on, so it can't be put back after trying one on.",
            Self::FileIsGone => "The file of your wallpaper was deleted, so it can't be put back after trying one on.",
            Self::FullScreen => "A full-screen app is in front on this display. Leave it to try a picture on.",
        })
    }
}
