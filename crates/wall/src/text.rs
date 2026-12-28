use freshcoat_kit::{DesktopState, DisplayInfo, Mode, Showing, WallpaperCollection};
use freshcoat_model::every;

/// The words on covers and tiles.
pub struct Words;

impl Words {
    pub fn pictures(count: usize) -> String {
        if count == 1 { "1 picture".into() } else { format!("{count} pictures") }
    }

    /// "every 2 hours", "with the sun", "one stays up". Nothing for a single picture that has nothing to change with.
    pub fn rhythm(collection: &WallpaperCollection) -> String {
        match collection.mode {
            Mode::Sun => "with the sun".into(),
            Mode::Interval if collection.pictures.len() > 1 => every(&collection.interval),
            Mode::Single if collection.pictures.len() > 1 => "one stays up".into(),
            _ => Self::pictures(collection.pictures.len()),
        }
    }

    /// "14 pictures, every 2 hours", "1 picture, with the sun", "10 pictures, one stays up".
    pub fn facts(collection: &WallpaperCollection) -> String {
        let count = collection.pictures.len();
        let all = Self::pictures(count);
        match collection.mode {
            Mode::Sun => format!("{all}, with the sun"),
            _ if count < 2 => all,
            _ => format!("{all}, {}", Self::rhythm(collection)),
        }
    }

    /// "in Glass Works and Posters"
    pub fn homes<S: AsRef<str>>(names: &[S]) -> String {
        match names {
            [] => "in no collection".into(),
            [one] => format!("in {}", one.as_ref()),
            [one, two] => format!("in {} and {}", one.as_ref(), two.as_ref()),
            [one, two, more @ ..] => format!("in {}, {} and {} more", one.as_ref(), two.as_ref(), more.len()),
        }
    }

    /// Where something is on: "On now", and the display while each has its own.
    pub fn on_now(showing: &Showing, state: &DesktopState, displays: &[DisplayInfo]) -> Option<String> {
        let shows = |id: &str| state.running(id).is_some_and(|running| running.showing == *showing);
        if !state.separate || displays.len() < 2 {
            return shows(displays.first().map_or("", |display| &display.id)).then(|| "On now".into());
        }
        let on: Vec<_> = displays.iter().filter(|display| shows(&display.id)).collect();
        match &on[..] {
            [] => None,
            all if all.len() == displays.len() => Some("On now".into()),
            [one] => Some(format!("On {}", one.name)),
            some => Some(format!("On {} displays", some.len())),
        }
    }
}
