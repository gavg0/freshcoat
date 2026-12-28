//! What has to be known about a picture that should move on the lock screen, without a look into Settings.

use crate::{LoopState, Rest};

#[derive(Clone, Debug, PartialEq)]
pub enum Moving {
    /// Its film is made first, which takes a few minutes. No share while it waits for its turn.
    Soon { name: String, share: Option<f32> },
    /// The same, but the Mac has to rest first, or you want it plugged in for that.
    Waits { name: String, rest: Rest },
    /// The film was finished a moment ago.
    Now { name: String },
    /// Nothing moves, although it was asked for.
    Stands(Stands),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    /// Another wallpaper was set, and the app that did it where its picture says so. `use_lock_screen_again` takes it back.
    OtherApp(Option<String>),
    /// The film of this picture couldn't be made.
    Film(String),
    /// Settings says what it is and what helps.
    Trouble,
}

impl Moving {
    /// The same thing to say, however far it is.
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Soon { name, .. }, Self::Soon { name: other, .. }) | (Self::Now { name }, Self::Now { name: other }) => name == other,
            (Self::Waits { name, rest }, Self::Waits { name: other, rest: why }) => name == other && rest == why,
            (Self::Stands(why), Self::Stands(other)) => why == other,
            _ => false,
        }
    }

    /// The longest way to say it first.
    pub fn words(&self) -> [String; 2] {
        match self {
            Self::Soon { name, share: Some(_) } => {
                [format!("Getting {name} ready to move on the lock screen"), format!("{name} moves soon")]
            }
            Self::Soon { name, share: None } => [format!("{name} moves on the lock screen soon"), format!("{name} moves soon")],
            Self::Waits { name, rest } => {
                let until = match rest {
                    Rest::Battery => "once your Mac is plugged in",
                    Rest::LowPower => "after Low Power Mode",
                    Rest::Hot => "once your Mac has cooled down",
                };
                [format!("{name} moves {until}"), format!("{name} moves later")]
            }
            Self::Now { name } => [format!("{name} moves on your lock screen now"), format!("{name} moves now")],
            Self::Stands(Stands::OtherApp(None)) => {
                ["Another app took over your lock screen".into(), "Your lock screen stands still".into()]
            }
            Self::Stands(Stands::OtherApp(Some(app))) => {
                [format!("{app} took over your lock screen"), "Your lock screen stands still".into()]
            }
            Self::Stands(Stands::Film(name)) => [format!("{name} couldn't get ready to move"), format!("{name} stands still")],
            Self::Stands(Stands::Trouble) => ["Nothing moves on your lock screen yet".into(), "Your lock screen stands still".into()],
        }
    }

    /// "40 %"
    pub fn much(&self) -> Option<String> {
        match self {
            Self::Soon { share: Some(share), .. } => Some(format!("{:.0} %", (share.clamp(0.0, 1.0) * 100.0).floor())),
            _ => None,
        }
    }
}

/// The same picture on several displays. Each size has a film of its own, made one after the other, so they count as one that only
/// gets further.
pub fn together(all: &[LoopState]) -> LoopState {
    let films: Vec<&LoopState> = all.iter().filter(|film| **film != LoopState::Still).collect();
    if films.iter().any(|film| matches!(film, LoopState::Waiting | LoopState::Making(_))) {
        let shares = films.iter().map(|film| match film {
            LoopState::Making(share) => *share,
            LoopState::Waiting => 0.0,
            // One that failed is over as well: it would pull the bar back.
            _ => 1.0,
        });
        let share = shares.sum::<f32>() / films.len() as f32;
        let has_begun = share > 0.0 || films.iter().any(|film| matches!(film, LoopState::Making(_)));
        return if has_begun { LoopState::Making(share) } else { LoopState::Waiting };
    }
    let failed = films.iter().find(|film| matches!(film, LoopState::Failed(_)));
    failed.or(films.first()).map_or(LoopState::Still, |film| (*film).clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_films_are_one_that_only_gets_further() {
        use LoopState::{Failed, Making, Still, Waiting};
        let ready = || LoopState::Ready("/a.mov".into());
        let steps = [
            [Waiting, Waiting],
            [Making(0.0), Waiting],
            [Making(0.9), Waiting],
            [ready(), Waiting],
            [ready(), Making(0.0)],
            [ready(), Making(0.9)],
            [ready(), ready()],
        ];
        let shares: Vec<_> = steps.iter().map(|films| together(films)).collect();
        assert_eq!(shares, [Waiting, Making(0.0), Making(0.45), Making(0.5), Making(0.5), Making(0.95), ready()]);
        assert_eq!(together(&[Failed("no".into()), Making(0.5)]), Making(0.75));
        assert_eq!(together(&[ready(), Failed("no".into())]), Failed("no".into()));
        assert_eq!((together(&[Still, Making(0.2)]), together(&[Still]), together(&[])), (Making(0.2), Still, Still));
    }

    #[test]
    fn a_film_that_gets_further_is_the_same_thing() {
        let soon = |name: &str, share| Moving::Soon { name: name.into(), share };
        assert!(soon("Jade", None).is_same(&soon("Jade", Some(0.4))) && !soon("Jade", None).is_same(&soon("Petrol", None)));
        assert!(!soon("Jade", None).is_same(&Moving::Now { name: "Jade".into() }));
        assert_eq!((soon("Jade", Some(0.409)).much(), soon("Jade", None).much()), (Some("40 %".into()), None));
    }
}
