use std::fmt;

use freshcoat_kit::Own;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    NoGraphics,
    PhotoMissing,
    PhotoUnreadable,
    TooLarge,
    /// The file of its shape or of one of its effects isn't here, and there is no picture of it either.
    ShapeMissing(Own),
    /// It took the graphics chip far longer than it may, and is put aside.
    ShapeRests(Own),
    /// Nobody waits for the picture any more. Never shown.
    Cancelled,
    Failed(String),
}

impl RenderError {
    pub(crate) fn failed(reason: impl Into<String>) -> Self {
        Self::Failed(reason.into())
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoGraphics => "This Mac has no Metal device.",
            Self::PhotoMissing => "The photo isn't on this Mac.",
            Self::PhotoUnreadable => "The photo couldn't be read.",
            Self::ShapeMissing(own) => return write!(f, "\"{}\" isn't in the Shapes folder.", own.title()),
            Self::ShapeRests(own) => return write!(f, "\"{}\" takes the graphics chip too long.", own.title()),
            Self::TooLarge => "That display is larger than Metal can draw.",
            Self::Cancelled => "The drawing was stopped.",
            Self::Failed(reason) => reason,
        })
    }
}

impl std::error::Error for RenderError {}
