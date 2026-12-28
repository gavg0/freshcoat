//! Why Freshcoat isn't the chosen wallpaper.

use std::{fmt, io, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LockScreenRefusal {
    /// Another wallpaper was set on every display Freshcoat is set on: picked in System Settings, or put there by an app, named
    /// where its picture says so.
    Picked(Option<String>),
    /// Its extension is switched off in System Settings.
    SwitchedOff,
    /// macOS goes on using the extension of this other copy of the app.
    OtherCopy(PathBuf),
    /// No room left on the disk.
    Full,
    /// Whole sentences to show, in plain words. What macOS said is in the log.
    Because(String),
}

impl LockScreenRefusal {
    pub(crate) fn of(what: &str, error: &io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::Full,
            _ => Self::Because(format!("{what}.")),
        }
    }
}

impl From<&str> for LockScreenRefusal {
    fn from(why: &str) -> Self {
        Self::Because(why.to_owned())
    }
}

/// For the log.
impl fmt::Display for LockScreenRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Picked(None) => f.write_str("another wallpaper was set"),
            Self::Picked(Some(app)) => write!(f, "{app} set another wallpaper"),
            Self::SwitchedOff => f.write_str("the extension is switched off in System Settings"),
            Self::OtherCopy(app) => write!(f, "macOS uses the extension in {}", app.display()),
            Self::Full => f.write_str("the disk is full"),
            Self::Because(why) => f.write_str(why),
        }
    }
}
