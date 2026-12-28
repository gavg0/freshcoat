//! What the picture that is on can do besides being changed: stay, or go on again.

use freshcoat_model::WallpaperModel;
use freshcoat_ui::{Button, button};
use gpui::Context;

use crate::page::LibraryPage;

/// Only one of them: they stand in a line of text. The same words as on Home.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hold {
    #[default]
    Nothing,
    Stay,
    GoOn,
    BackToNow,
}

impl Hold {
    pub fn of(model: &WallpaperModel, on: Option<&str>) -> Self {
        if model.stays(on) {
            Self::GoOn
        } else if model.light_of_day(on).is_some() {
            Self::BackToNow
        } else if model.can_stay(on) {
            Self::Stay
        } else {
            Self::Nothing
        }
    }

    pub fn title(self) -> Option<&'static str> {
        [None, Some("Stay with this one"), Some("Go on"), Some("Back to now")][self as usize]
    }
}

impl LibraryPage {
    pub fn hold(&mut self, hold: Hold, cx: &mut Context<Self>) {
        let display = self.shown.display.clone();
        let on = display.as_deref();
        self.change(cx, |model, cx| match hold {
            Hold::Nothing => {}
            Hold::Stay => model.stay(on, cx),
            Hold::GoOn => model.go_on(on, cx),
            Hold::BackToNow => model.back_to_day(on, cx),
        });
    }

    /// `is_live`: false for one that fades out.
    pub(super) fn hold_button(&self, hold: Hold, is_live: bool, cx: &Context<Self>) -> Option<Button> {
        let own = button(hold.title()?, hold.title()?).small();
        Some(if is_live { own.on_click(cx.listener(move |own, _, _, cx| own.hold(hold, cx))) } else { own })
    }
}
