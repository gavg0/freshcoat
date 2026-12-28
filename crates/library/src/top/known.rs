//! Which settings what is on top has, what they say and where they stand.

use freshcoat_kit::{IntervalSetup, Mode, PictureSlot, Rect, SunLight};
use freshcoat_model::{DarkText, LockScreenState, Movement, Moving, WallpaperModel};
use freshcoat_render::MacAccent;

use crate::{
    layout::Layout,
    shown::{Shown, What},
    top::stands::Still,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    Changes,
    Every,
    Random,
    Screens,
    /// The displays themselves, while each has its own.
    Displays,
    LockScreen,
    Dark,
    Accent,
}

/// What an accent row is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fits {
    /// It would fit the picture.
    Could,
    /// You took it from here.
    Does,
    /// It changes by itself, as Settings has it.
    Follows,
}

/// Everything the rows say.
#[derive(Clone, Debug)]
pub struct Known {
    pub is_collection: bool,
    pub mode: Mode,
    pub interval: IntervalSetup,
    pub pictures: usize,
    pub dark_only: bool,
    /// How many are dark, of how many. None: not measured yet.
    pub dark: Option<(usize, usize)>,
    pub is_night_dark: bool,
    /// Connected ones, and those whose wallpaper is kept until they are back.
    pub displays: usize,
    pub unplugged: usize,
    pub is_each: bool,
    pub moves: bool,
    pub can_move: bool,
    pub moving: Option<Moving>,
    /// It stands still although it should move.
    pub stands: Option<Still>,
    /// "Use Freshcoat again" did it, a moment ago.
    pub has_helped: bool,
    pub is_video: bool,
    pub accent: Option<(MacAccent, Fits)>,
}

impl Default for Known {
    fn default() -> Self {
        Self {
            is_collection: false,
            mode: Mode::Single,
            interval: IntervalSetup::default(),
            pictures: 0,
            dark_only: false,
            dark: None,
            is_night_dark: false,
            displays: 1,
            unplugged: 0,
            is_each: false,
            moves: false,
            can_move: true,
            moving: None,
            stands: None,
            has_helped: false,
            is_video: false,
            accent: None,
        }
    }
}

impl Known {
    /// `before`: what a row that leaves goes on saying. `taken`: the picture whose accent you took here.
    pub fn of(model: &WallpaperModel, shown: &Shown, before: &Self, taken: Option<&PictureSlot>) -> Self {
        let is_connected = |id: &String| model.displays().iter().any(|display| display.id == *id);
        let is_on = shown.what == What::On;
        let is_main = shown.display.as_ref().is_none_or(|display| *display == model.main_display().id);
        let mut own = Self {
            is_collection: false,
            mode: Mode::Single,
            displays: model.displays().len(),
            unplugged: model.state().displays.iter().filter(|(id, memory)| memory.running.is_some() && !is_connected(id)).count(),
            is_each: model.state().separate,
            moves: model.moves_on_lock_screen(),
            can_move: model.lock_screen().state != LockScreenState::NotInstalled,
            moving: model.moving_note().filter(|note| is_on && !matches!(note, Moving::Stands(_))),
            stands: Still::of(model, shown.display.as_deref()).filter(|_| matches!(shown.what, What::On | What::Picked)),
            is_video: shown
                .recipe
                .as_ref()
                .is_some_and(|recipe| matches!(model.movement(recipe), Movement::Video(_)) || model.is_preparing(recipe)),
            accent: accent(model, shown, taken).filter(|_| is_on && is_main),
            ..before.clone()
        };
        if let Some(stored) = shown.collection().and_then(|id| model.collection(id)) {
            let usable = model.usable(stored);
            own.is_collection = true;
            own.mode = stored.mode;
            own.interval = stored.interval;
            own.pictures = usable.pictures.len();
            own.dark_only = stored.dark_only;
            own.dark = model.dark_count(stored).map(|dark| (dark, usable.shows().len()));
            own.is_night_dark = usable.sun_slot(SunLight::Night).and_then(|night| model.slot_is_dark(&night)) == Some(true);
        }
        own
    }

    /// Those that mean something for it, in their order.
    pub fn rows(&self, what: What) -> Vec<Row> {
        let has = matches!(what, What::On | What::Picked);
        let runs = has && self.is_collection && self.mode == Mode::Interval;
        let has_each = self.is_each && self.displays + self.unplugged > 1;
        let rows = [
            (Row::Changes, has),
            (Row::Every, runs),
            (Row::Random, runs),
            (Row::Screens, self.displays > 1 || has_each),
            (Row::Displays, has_each && self.displays > 0),
            (Row::LockScreen, has),
            (Row::Dark, has && self.is_collection),
            (Row::Accent, self.accent.is_some()),
        ];
        rows.into_iter().filter(|(_, is_there)| *is_there).map(|(row, _)| row).collect()
    }

    /// That it stands still, unless you don't want to read that any more.
    pub(super) fn said_still(&self) -> Option<&Still> {
        self.stands.as_ref().filter(|still| !still.is_hushed)
    }

    /// Dark mode only makes a difference with both kinds. What is on already can always be switched off.
    pub(super) fn can_be_dark(&self) -> bool {
        self.dark_only || self.dark.is_some_and(|(dark, all)| dark > 0 && dark < all)
    }

    pub(super) fn dark_text(&self) -> Option<String> {
        self.dark.map(|(dark, all)| DarkText::row(self.mode, self.dark_only, dark, all, self.is_night_dark))
    }

    /// The quiet line under a row's label.
    pub(super) fn note(&self, row: Row, is_short: bool) -> Option<String> {
        match row {
            Row::Every if self.pictures == 1 => Some("Add another picture, then they take turns".into()),
            Row::Every if self.interval.minutes >= 1440 => {
                let at = self.interval.in_range().day_start;
                Some(format!("at {:02}:{:02}", at / 60, at % 60))
            }
            Row::LockScreen => {
                let words = self.said_still().map(Still::words).or_else(|| self.moving.as_ref().map(Moving::words));
                let said = words.map(|[long, short]| if is_short { short } else { long });
                let video = || match (self.is_video, self.moves && self.can_move) {
                    (false, _) => None,
                    (true, true) => Some("Still on the desktop, moves on the lock screen".into()),
                    (true, false) => Some("Still on the desktop".into()),
                };
                said.or_else(|| self.has_helped.then(|| "It moves now".into())).or_else(video)
            }
            Row::Dark if self.dark_only => self.dark_text(),
            Row::Accent => match self.accent?.1 {
                Fits::Could => None,
                Fits::Does => Some("Fits the picture".into()),
                Fits::Follows => Some("Follows the picture".into()),
            },
            _ => None,
        }
    }
}

fn accent(model: &WallpaperModel, shown: &Shown, taken: Option<&PictureSlot>) -> Option<(MacAccent, Fits)> {
    if model.accent_follows() {
        return model.accent().map(|accent| (accent, Fits::Follows));
    }
    let used = || {
        let slot = taken.filter(|taken| shown.slot.as_ref() == Some(*taken))?;
        model.accent_fitting(slot).filter(|fitting| model.accent() == Some(*fitting)).map(|accent| (accent, Fits::Does))
    };
    model.accent_suggestion().map(|accent| (accent, Fits::Could)).or_else(used)
}

/// Where the rows stand from the settings' corner, and how high they are together.
pub fn places(rows: &[Row], layout: &Layout) -> (Vec<(Row, Rect)>, f64) {
    let width = (layout.settings.width - (layout.columns - 1) as f64 * Layout::BETWEEN) / layout.columns as f64;
    let mut down = [0.0; 2];
    let places = rows.iter().map(|row| {
        // With two columns a row always stands in the same one, so none changes sides when another one comes.
        let at = usize::from(layout.columns > 1 && matches!(row, Row::Screens | Row::Displays | Row::LockScreen | Row::Accent));
        let high = if *row == Row::Displays { layout.row * 2.0 } else { layout.row };
        let place = Rect::new(at as f64 * (width + Layout::BETWEEN), down[at], width, high);
        down[at] += high;
        (*row, place)
    });
    (places.collect(), down[0].max(down[1]))
}

#[cfg(test)]
mod tests {
    use freshcoat_kit::Size;

    use super::*;

    fn collection(mode: Mode) -> Known {
        Known { is_collection: true, mode, pictures: 5, dark: Some((2, 5)), ..Known::default() }
    }

    #[test]
    fn only_what_means_something_is_there() {
        use Row::*;
        let one = Known::default();
        assert_eq!(one.rows(What::On), [Changes, LockScreen]);
        assert_eq!(one.rows(What::Nothing), []);
        assert_eq!(one.rows(What::Left), []);
        assert_eq!(collection(Mode::Interval).rows(What::Picked), [Changes, Every, Random, LockScreen, Dark]);
        assert_eq!(collection(Mode::Sun).rows(What::On), [Changes, LockScreen, Dark]);
        let two = Known { displays: 2, ..one.clone() };
        assert_eq!(two.rows(What::Nothing), [Screens]);
        assert_eq!(Known { is_each: true, ..two }.rows(What::On), [Changes, Screens, Displays, LockScreen]);
        // Each has its own, but the other one isn't connected now.
        assert_eq!(Known { is_each: true, unplugged: 1, ..one.clone() }.rows(What::On), [Changes, Screens, Displays, LockScreen]);
        assert_eq!(Known { is_each: true, ..one.clone() }.rows(What::On), [Changes, LockScreen]);
        assert_eq!(Known { displays: 0, ..one }.rows(What::On), [Changes, LockScreen]);
    }

    #[test]
    fn dark_mode_is_a_choice_only_with_both_kinds() {
        let with = |dark, dark_only| Known { dark, dark_only, ..collection(Mode::Interval) };
        assert!(with(Some((2, 5)), false).can_be_dark());
        assert!(!with(Some((0, 5)), false).can_be_dark() && !with(Some((5, 5)), false).can_be_dark());
        assert!(!with(None, false).can_be_dark(), "not measured yet");
        assert!(with(Some((0, 5)), true).can_be_dark(), "it can be switched off again");
    }

    #[test]
    fn rows_stand_under_each_other_and_keep_their_column() {
        let wide = Layout::new(Size::new(1728.0, 1080.0));
        let known = Known { displays: 3, is_each: true, ..collection(Mode::Interval) };
        let (row, high) = places(&known.rows(What::On), &wide);
        assert!(row.windows(2).all(|pair| pair[1].1.y == pair[0].1.max_y()));
        assert_eq!(high, 66.0 * 8.0);

        let narrow = Layout::new(Size::new(900.0, 600.0));
        let of = |known: &Known| places(&known.rows(What::On), &narrow).0;
        let (many, few) = (of(&known), of(&Known { mode: Mode::Single, is_each: false, ..known.clone() }));
        for (row, place) in &few {
            let other = many.iter().find(|(other, _)| other == row).unwrap().1;
            assert_eq!(place.x, other.x, "{row:?} changes sides");
        }
        assert!(many.iter().all(|(_, place)| place.max_x() <= narrow.settings.width));
    }

    #[test]
    fn a_line_says_what_the_label_cannot() {
        let one = Known { pictures: 1, ..collection(Mode::Interval) };
        assert_eq!(one.note(Row::Every, false).as_deref(), Some("Add another picture, then they take turns"));
        let daily = Known { interval: IntervalSetup::new(1440), ..collection(Mode::Interval) };
        assert_eq!(daily.note(Row::Every, false).as_deref(), Some("at 09:00"));
        assert_eq!(collection(Mode::Interval).note(Row::Every, false), None);
        assert_eq!(collection(Mode::Interval).note(Row::Dark, false), None);
        let dark = Known { dark_only: true, ..collection(Mode::Interval) };
        assert_eq!(dark.note(Row::Dark, false).as_deref(), Some("2 of 5 are dark"));
    }

    #[test]
    fn a_video_says_where_it_moves() {
        let video = Known { is_video: true, can_move: true, ..collection(Mode::Single) };
        assert_eq!(video.note(Row::LockScreen, false).as_deref(), Some("Still on the desktop"));
        let moves = Known { moves: true, ..video };
        assert_eq!(moves.note(Row::LockScreen, false).as_deref(), Some("Still on the desktop, moves on the lock screen"));
    }
}
