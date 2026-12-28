use std::{
    any::Any,
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

use freshcoat_kit::{Date, DisplayInfo, PixelSize, Recipe};
use freshcoat_render::{AccentSetup, PictureTone, RenderError};
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

use crate::later::Later;

/// A desktop picture and how macOS fits it to the display.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DesktopImage {
    pub file: PathBuf,
    /// `NSImageScaling`. None when macOS doesn't say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scaling: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clips: Option<bool>,
}

impl DesktopImage {
    /// `NSImageScaleProportionallyUpOrDown`
    pub const FILL: u64 = 3;

    pub fn filling(file: impl Into<PathBuf>) -> Self {
        Self { file: file.into(), scaling: Some(Self::FILL), clips: Some(true) }
    }

    /// What macOS names while something that isn't a file is on, a moving landscape for example. Setting it would replace that.
    pub fn is_stand_in(&self) -> bool {
        self.file == Path::new("/System/Library/CoreServices/DefaultDesktop.heic")
    }
}

/// Why the desktop may need another look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopEvent {
    Started,
    Changed,
    Space,
    Displays,
    Woke,
    Clock,
    Appearance,
    Alarm,
}

/// Everything the engine reaches outside its folder. Tests bring their own.
pub trait DesktopWorld {
    fn now(&self) -> Date;
    fn zone(&self) -> TimeZone;
    fn displays(&self) -> Vec<DisplayInfo>;
    /// The ones whose front Space is a full-screen app.
    fn full_screen(&self, displays: &[DisplayInfo]) -> BTreeSet<String>;
    /// What the Space in front shows.
    fn shown(&self, display: &DisplayInfo) -> Option<DesktopImage>;
    fn set(&self, image: &DesktopImage, display: &DisplayInfo) -> Result<(), String>;
    /// False when macOS only reaches the Space in front: then each gets its picture when it comes to the front.
    fn can_spread(&self) -> bool;
    /// Gives the display's desktops that aren't in front this picture, where they have another one.
    fn spread(&self, file: &Path, display: &DisplayInfo);
    fn draw(&self, recipe: &Recipe, size: PixelSize) -> Later<Result<PathBuf, RenderError>>;
    /// Removes old drawings except these file names.
    fn trim(&self, keeping: HashSet<String>);
    /// Everything the running collections show on their displays, beginning with what is up. Said once in a round.
    fn coming(&self, _pictures: Vec<(Recipe, PixelSize)>) {}
    /// Whether macOS is in dark mode.
    fn is_dark(&self) -> bool;
    /// How bright a picture is and which accent fits it. None when it can't be drawn.
    fn tone(&self, recipe: &Recipe) -> Later<Option<PictureTone>>;
    /// Whether macOS's accent follows the picture on the main display.
    fn accent_follows(&self) -> bool;
    fn accent(&self) -> AccentSetup;
    fn set_accent(&self, setup: &AccentSetup);
    /// One alarm by the wall clock. A new one replaces the old one, None turns it off.
    fn alarm(&self, date: Option<Date>, ring: Rc<dyn Fn()>);
    /// Reports events for as long as the returned value lives.
    fn watch(&self, report: Rc<dyn Fn(DesktopEvent)>) -> Box<dyn Any>;
}
