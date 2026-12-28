//! What the panel says: one line for every way the lock screen can stand, and what can be done about it.

use std::path::Path;

use freshcoat_kit::{Layer, Recipe, ShapeKind};
use freshcoat_model::{LockScreenRefusal, LockScreenState, LoopState, Rest};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    TryAgain,
    /// Only the film: whatever was picked on the displays stays.
    FilmAgain,
    /// Another wallpaper was set, and Freshcoat only comes back when you say so.
    UseAgain,
    OpenWallpaper,
    OpenExtensions,
    /// This copy of Freshcoat.
    ShowInFinder,
    /// The one that is in the way.
    ShowCopy,
    Choose,
}

impl Act {
    pub fn title(self) -> &'static str {
        match self {
            Self::TryAgain | Self::FilmAgain => "Try again",
            Self::UseAgain => "Use Freshcoat again",
            Self::OpenWallpaper => "Open Wallpaper settings",
            Self::OpenExtensions => "Open Extensions",
            Self::ShowInFinder | Self::ShowCopy => "Show in Finder",
            Self::Choose => "Choose a collection",
        }
    }
}

/// Why a picture can't move.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    Photo,
    /// It is a video, and Freshcoat still makes its loop.
    Preparing,
    /// The same, but the disk is full.
    NoRoom,
    /// Its photo came from a video, but there is something on top of it.
    Covered,
    Effect(&'static str),
    Shape(ShapeKind),
    Unknown,
}

impl Why {
    /// `moves` says whether a picture can. What stands in its way is found by leaving things out.
    pub fn of(recipe: &Recipe, moves: impl Fn(&Recipe) -> bool) -> Self {
        if let Some(photo) = recipe.photo() {
            return if moves(&Recipe::plain(photo.clone())) { Self::Covered } else { Self::Photo };
        }
        let with = |layers: &[Layer]| moves(&recipe.clone().with_layers(layers));
        if !with(&[]) {
            return recipe.shape().map_or(Self::Unknown, Self::Shape);
        }
        let holds = |layer: &&Layer| layer.is_on && !with(std::slice::from_ref(*layer));
        recipe.layers.iter().find(holds).map_or(Self::Unknown, |layer| Self::Effect(layer.kind.title()))
    }
}

/// The picture on a display.
#[derive(Clone, Debug, PartialEq)]
pub struct Up {
    pub name: Option<String>,
    pub movement: LoopState,
    pub why: Why,
    /// Another wallpaper was set on the display, and Freshcoat stays away.
    pub is_other: bool,
    /// The app that set it.
    pub other_app: Option<String>,
}

/// Everything the line depends on.
#[derive(Clone, Debug)]
pub struct Known<'a> {
    pub is_on: bool,
    pub state: &'a LockScreenState,
    /// None while nothing is set.
    pub up: Option<Up>,
    /// Nothing is, because Freshcoat was told to leave the desktop alone, or what was set is deleted.
    pub is_left: bool,
    /// The displays differ, so what is said is about one of them.
    pub is_one_of_several: bool,
    /// Low on power or hot nothing moves. On battery only new films wait.
    pub rest: Option<Rest>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub line: String,
    /// How far the film is.
    pub film: Option<f32>,
    pub acts: &'static [Act],
    /// Whether the small lock screen moves too.
    pub moves: bool,
    /// It is switched on, and something is in the way that you can do something about.
    pub is_stuck: bool,
}

const OFF: &str = "Off: your picture stands still there. On, it moves until you unlock, and macOS shows Freshcoat as your wallpaper.";

impl Said {
    fn new(line: impl Into<String>) -> Self {
        Self { line: line.into(), ..Self::default() }
    }

    fn with(line: impl Into<String>, acts: &'static [Act]) -> Self {
        Self { acts, is_stuck: !acts.contains(&Act::Choose), ..Self::new(line) }
    }

    pub fn of(known: &Known) -> Self {
        match known.state {
            LockScreenState::NotInstalled => {
                let line = "Move Freshcoat to the Applications folder first. macOS only takes it from there.";
                return Self { is_stuck: false, ..Self::with(line, &[Act::ShowInFinder]) };
            }
            _ if !known.is_on => return Self::new(OFF),
            LockScreenState::NotStarted => {
                let line = "macOS didn't start Freshcoat's part of the lock screen, so your picture stands still there.";
                return Self::with(line, &[Act::TryAgain, Act::OpenWallpaper]);
            }
            LockScreenState::Refused(LockScreenRefusal::SwitchedOff) => {
                let line = "Freshcoat is switched off in System Settings, under Extensions. Allow it there, then try again.";
                return Self::with(line, &[Act::OpenExtensions, Act::TryAgain]);
            }
            LockScreenState::Refused(LockScreenRefusal::Picked(None)) => {
                let line = "Another wallpaper was set on this Mac, so Freshcoat leaves the lock screen alone.";
                return Self::with(line, &[Act::UseAgain]);
            }
            LockScreenState::Refused(LockScreenRefusal::Picked(Some(app))) => {
                let line = format!("{app} set another wallpaper. Switch that off there, then use Freshcoat again.");
                return Self::with(line, &[Act::UseAgain]);
            }
            LockScreenState::Refused(LockScreenRefusal::OtherCopy(app)) if is_disk_image(app) => {
                return Self::with(
                    "macOS uses the Freshcoat on its disk image. Eject that, then try again.",
                    &[Act::ShowCopy, Act::TryAgain],
                );
            }
            LockScreenState::Refused(LockScreenRefusal::OtherCopy(app)) => {
                let place = app.parent().and_then(|folder| folder.file_name()).map(|folder| format!(", in {}", folder.display()));
                let line = format!("macOS uses another copy of Freshcoat{}. Remove that one, then try again.", place.unwrap_or_default());
                return Self::with(line, &[Act::ShowCopy, Act::TryAgain]);
            }
            LockScreenState::Refused(LockScreenRefusal::Full) => {
                return Self::with("There is no room left on this Mac's disk. Make some, then try again.", &[Act::TryAgain]);
            }
            LockScreenState::Refused(LockScreenRefusal::Because(why)) => {
                return Self::with(ended(why), &[Act::TryAgain, Act::OpenWallpaper]);
            }
            _ => {}
        }
        let Some(up) = &known.up else {
            if known.is_left {
                return Self::with("Nothing moves until you set a picture or a collection again.", &[Act::Choose]);
            }
            if known.is_one_of_several {
                return Self::with("Nothing is set on this display yet. What you set there moves on its lock screen.", &[Act::Choose]);
            }
            return Self::with("Nothing is set yet. Your first picture moves here when you lock your Mac.", &[Act::Choose]);
        };
        if up.is_other {
            let line = up.other_app.as_ref().map_or_else(
                || "Another wallpaper was set on this display, so Freshcoat leaves its lock screen alone.".into(),
                |app| format!("{app} set another wallpaper on this display. Switch that off there, then use Freshcoat again."),
            );
            return Self::with(line, &[Act::UseAgain]);
        }
        let name = up.name.as_deref().unwrap_or("This picture");
        let is_preparing = up.movement == LoopState::Still && matches!(up.why, Why::Preparing | Why::NoRoom);
        if up.movement == LoopState::Still && !is_preparing {
            return Self::new(match &up.why {
                Why::Photo => format!("{name} stands still: photos don't move, videos you bring in do."),
                Why::Covered => format!("{name} stands still: a video only moves with nothing on top of it."),
                Why::Effect(effect) => format!("{name} stands still: with {effect} on top it would only flicker."),
                Why::Shape(shape) => format!("{name} stands still: {} look better at rest.", shape.title()),
                Why::Preparing | Why::NoRoom | Why::Unknown => format!("{name} stands still."),
            });
        }
        if is_preparing && up.why == Why::NoRoom {
            return Self::new(format!("{name} can't move yet: this Mac needs 3 GB of free space for it."));
        }
        match known.rest {
            Some(Rest::LowPower) => return Self::new(format!("{name} stands still while your Mac is in Low Power Mode.")),
            Some(Rest::Hot) => return Self::new(format!("{name} stands still until your Mac has cooled down.")),
            Some(Rest::Battery) if matches!(up.movement, LoopState::Waiting | LoopState::Making(_)) => {
                return Self { moves: true, ..Self::new(format!("{name} moves once your Mac is plugged in. Its video is made then.")) };
            }
            Some(Rest::Battery) | None => {}
        }
        if is_preparing {
            return Self::new(format!("{name} moves soon: Freshcoat is still preparing the video."));
        }
        if matches!(known.state, LockScreenState::Starting | LockScreenState::Off) {
            return Self { moves: true, ..Self::new("macOS is getting ready. This takes a few seconds.") };
        }
        match &up.movement {
            LoopState::Still => Self::default(),
            LoopState::Waiting => {
                Self { moves: true, ..Self::new(format!("{name} moves soon: Freshcoat makes its video first, which takes a few minutes.")) }
            }
            LoopState::Making(share) => Self {
                moves: true,
                film: Some(*share),
                ..Self::new(format!("Freshcoat is making {name}'s video. It moves once that is done."))
            },
            LoopState::Ready(_) if matches!(known.state, LockScreenState::On { playing: true }) => {
                Self { moves: true, ..Self::new(format!("{name} is moving right now.")) }
            }
            LoopState::Ready(_) => Self { moves: true, ..Self::new(format!("{name} moves when you lock your Mac.")) },
            LoopState::Failed(reason) => Self::with(format!("{name} stands still. {}", ended(reason)), &[Act::FilmAgain]),
        }
    }
}

/// `/Volumes/Freshcoat/Freshcoat.app`, or `Freshcoat 1` when there are two.
fn is_disk_image(app: &Path) -> bool {
    app.parent()
        .and_then(|volume| volume.strip_prefix("/Volumes").ok())
        .is_some_and(|name| name.components().count() == 1 && name.to_string_lossy().starts_with("Freshcoat"))
}

/// Reasons come from several places, some of them without a full stop.
fn ended(reason: &str) -> String {
    let reason = reason.trim();
    if reason.ends_with(['.', '!', '?', '…']) { reason.to_owned() } else { format!("{reason}.") }
}

#[cfg(test)]
mod tests {
    use freshcoat_kit::{EffectKind, PhotoBase, PhotoBaseSource, RGB};

    use super::*;

    fn up(movement: LoopState) -> Option<Up> {
        Some(Up { name: Some("First Light".into()), movement, why: Why::Photo, is_other: false, other_app: None })
    }

    fn said(state: &LockScreenState, up: Option<Up>) -> Said {
        Said::of(&Known { is_on: true, state, up, is_left: false, is_one_of_several: false, rest: None })
    }

    const ON: LockScreenState = LockScreenState::On { playing: false };

    fn states() -> Vec<LockScreenState> {
        let refused = LockScreenState::Refused;
        vec![
            LockScreenState::Off,
            LockScreenState::Starting,
            ON,
            LockScreenState::On { playing: true },
            LockScreenState::NotStarted,
            refused("macOS's wallpaper settings couldn't be read.".into()),
            refused(LockScreenRefusal::SwitchedOff),
            refused(LockScreenRefusal::Picked(None)),
            refused(LockScreenRefusal::OtherCopy("/Users/you/Downloads/Freshcoat.app".into())),
            refused(LockScreenRefusal::Full),
            LockScreenState::NotInstalled,
            refused(LockScreenRefusal::Picked(Some("Bright Walls".into()))),
        ]
    }

    fn movements() -> Vec<LoopState> {
        let failed = LoopState::Failed("macOS can't play its loop.".into());
        vec![LoopState::Still, LoopState::Waiting, LoopState::Making(0.4), LoopState::Ready("/a.mov".into()), failed]
    }

    #[test]
    fn every_state_says_whole_sentences_and_only_moves_where_it_will() {
        for state in states() {
            for movement in movements() {
                for rest in [None, Some(Rest::LowPower), Some(Rest::Hot), Some(Rest::Battery)] {
                    for is_on in [false, true] {
                        let known =
                            Known { is_on, state: &state, up: up(movement.clone()), is_left: false, is_one_of_several: false, rest };
                        let said = Said::of(&known);
                        assert!(said.line.ends_with('.') && !said.line.contains(".."), "{state:?} {movement:?}: {}", said.line);
                        assert!(said.line.chars().count() < 135, "{}", said.line);
                        assert!(is_on || !said.moves);
                        assert!(
                            !said.moves || matches!(rest, None | Some(Rest::Battery)) && said.acts.is_empty(),
                            "{state:?} {movement:?}"
                        );
                        assert!(said.film.is_none() || said.moves);
                        assert!(!said.is_stuck || is_on && !said.moves && !said.acts.is_empty());
                    }
                }
            }
        }
    }

    #[test]
    fn trouble_comes_with_a_way_out() {
        let ready = || up(LoopState::Ready("/a.mov".into()));
        let acts: Vec<_> = states().iter().map(|state| said(state, ready()).acts.len()).collect();
        assert_eq!(acts, [0, 0, 0, 0, 2, 2, 2, 1, 2, 1, 1, 1]);
        assert_eq!(said(&states()[6], ready()).acts[0], Act::OpenExtensions);
        assert_eq!(said(&states()[7], ready()).acts, [Act::UseAgain]);
        let copy = said(&states()[8], ready());
        assert_eq!(copy.line, "macOS uses another copy of Freshcoat, in Downloads. Remove that one, then try again.");
        assert_eq!(copy.acts, [Act::ShowCopy, Act::TryAgain]);
        let line = |app: &str| said(&LockScreenState::Refused(LockScreenRefusal::OtherCopy(app.into())), None).line;
        for volume in ["Freshcoat", "Freshcoat 1"] {
            let image = line(&format!("/Volumes/{volume}/Freshcoat.app"));
            assert_eq!(image, "macOS uses the Freshcoat on its disk image. Eject that, then try again.");
        }
        assert!(line("/Volumes/USB/Freshcoat.app").contains(", in USB. Remove"));
        assert!(line("/Volumes/USB/Freshcoat/Freshcoat.app").contains(", in Freshcoat. Remove"));
        assert_eq!(said(&ON, None).acts, [Act::Choose]);
        // What stands in the way comes before a missing picture.
        assert_eq!(said(&LockScreenState::NotStarted, None).acts[0], Act::TryAgain);
        assert_eq!(said(&ON, up(LoopState::Failed("There is less than 3 GB of free space on this Mac".into()))).acts, [Act::FilmAgain]);
    }

    #[test]
    fn another_app_is_named_where_it_is_known() {
        let picked = |app: Option<&str>| said(&LockScreenState::Refused(LockScreenRefusal::Picked(app.map(str::to_owned))), None);
        assert_eq!(picked(None).line, "Another wallpaper was set on this Mac, so Freshcoat leaves the lock screen alone.");
        let named = picked(Some("Bright Walls"));
        assert_eq!(named.line, "Bright Walls set another wallpaper. Switch that off there, then use Freshcoat again.");
        assert_eq!(named.acts, [Act::UseAgain]);
        // The same on one of several displays.
        let one = |app: Option<&str>| {
            let up = up(LoopState::Still).map(|up| Up { is_other: true, other_app: app.map(str::to_owned), ..up });
            said(&ON, up)
        };
        assert!(one(None).line.starts_with("Another wallpaper was set on this display,"));
        assert!(one(Some("Bright Walls")).line.starts_with("Bright Walls set another wallpaper on this display."));
        assert_eq!((one(None).acts, one(Some("Bright Walls")).acts), (&[Act::UseAgain][..], &[Act::UseAgain][..]));
    }

    #[test]
    fn the_film_has_a_share_and_the_mac_can_rest() {
        assert_eq!(said(&ON, up(LoopState::Making(0.4))).film, Some(0.4));
        assert_eq!(said(&ON, up(LoopState::Ready("/a.mov".into()))).line, "First Light moves when you lock your Mac.");
        let rests = Known {
            is_on: true,
            state: &ON,
            up: up(LoopState::Waiting),
            is_left: false,
            is_one_of_several: false,
            rest: Some(Rest::LowPower),
        };
        assert_eq!(Said::of(&rests).line, "First Light stands still while your Mac is in Low Power Mode.");
        let battery = Known { rest: Some(Rest::Battery), ..rests.clone() };
        assert_eq!(Said::of(&battery).line, "First Light moves once your Mac is plugged in. Its video is made then.");
        let made = Known { up: up(LoopState::Ready("/a.mov".into())), ..battery };
        assert_eq!(Said::of(&made).line, "First Light moves when you lock your Mac.");
        // Something that never moves doesn't wait for that.
        let photo = Known { up: up(LoopState::Still), ..rests };
        assert!(Said::of(&photo).line.contains("photos don't move"));
        let video = up(LoopState::Still).map(|up| Up { why: Why::Preparing, ..up });
        assert_eq!(said(&ON, video.clone()).line, "First Light moves soon: Freshcoat is still preparing the video.");
        assert!(Said::of(&Known { up: video, ..photo.clone() }).line.contains("Low Power Mode"));
        let full = up(LoopState::Still).map(|up| Up { why: Why::NoRoom, ..up });
        assert_eq!(Said::of(&Known { up: full, ..photo }).line, "First Light can't move yet: this Mac needs 3 GB of free space for it.");
    }

    #[test]
    fn finds_what_holds_a_picture() {
        let shaped = |shape: ShapeKind| Recipe::shaped(shape, [], [RGB::new(0.0, 0.0, 0.0), RGB::new(1.0, 1.0, 1.0)]);
        let layered =
            |kinds: &[EffectKind]| shaped(ShapeKind::Halo).with_layers(kinds.iter().map(|kind| Layer::new(*kind)).collect::<Vec<_>>());
        // As `freshcoat_motion::moves` decides it.
        let moves = |recipe: &Recipe| {
            let holds = |layer: &Layer| layer.is_on && layer.kind == EffectKind::Ascii;
            recipe.shape().is_some_and(|shape| shape != ShapeKind::Blocks) && !recipe.layers.iter().any(holds)
        };
        assert_eq!(Why::of(&shaped(ShapeKind::Blocks), moves), Why::Shape(ShapeKind::Blocks));
        assert_eq!(Why::of(&layered(&[EffectKind::Reeded, EffectKind::Ascii]), moves), Why::Effect("ASCII"));
        let mut hidden = layered(&[EffectKind::Ascii]);
        hidden.layers[0].is_on = false;
        assert_eq!(Why::of(&hidden, moves), Why::Unknown);
        let photo = Recipe::plain(PhotoBase::new(PhotoBaseSource::Mac("Peak".into())));
        assert_eq!(Why::of(&photo, |_| false), Why::Photo);
        let covered = photo.clone().with_layers([Layer::new(EffectKind::Reeded)]);
        assert_eq!(Why::of(&covered, |recipe| recipe.is_plain_photo()), Why::Covered);
    }
}
