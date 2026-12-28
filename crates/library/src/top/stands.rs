//! Lock screens that stand still although they should move, as far as the model knows by now.

use std::time::Duration;

use freshcoat_model::{LoopState, Moving, Stands, WallpaperModel};
use gpui::{Context, Task};

use crate::page::LibraryPage;

#[derive(Clone, Debug, PartialEq)]
pub struct Still {
    pub why: Stands,
    /// Only this one of several displays: its id and its name.
    pub only: Option<(String, String)>,
    /// You have closed what is said about it.
    pub is_hushed: bool,
}

impl Still {
    /// `display`: None for all of them.
    pub fn of(model: &WallpaperModel, display: Option<&str>) -> Option<Self> {
        if !model.moves_on_lock_screen() || !model.state().has_something_set() {
            return None;
        }
        let everywhere = match model.moving() {
            // A film that failed is up on one display and maybe not on another.
            Some(Moving::Stands(Stands::Film(_))) if display.is_some() => None,
            Some(Moving::Stands(why)) => Some(why),
            _ => None,
        };
        if let Some(why) = everywhere {
            let is_hushed = !matches!(model.moving_note(), Some(Moving::Stands(_)));
            return Some(Self { why, only: None, is_hushed });
        }
        let pictures = &model.lock_screen().pictures;
        let name = |id: &str| model.displays().iter().find(|display| display.id == id).map(|display| display.name.clone());
        let is_it = |id: &str| display.is_none_or(|display| display == id);
        pictures.iter().filter(|up| is_it(&up.display)).find_map(|up| {
            let name = name(&up.display)?;
            let why = match &up.movement {
                _ if up.is_declined => Stands::OtherApp(up.other_app.clone()),
                LoopState::Failed(_) if display.is_some() => Stands::Film(model.title_up_on(&up.display)),
                _ => return None,
            };
            Some(Self { why, only: Some((up.display.clone(), name)), is_hushed: false })
        })
    }

    /// The longest way to say it first.
    pub fn words(&self) -> [String; 2] {
        let words = Moving::Stands(self.why.clone()).words();
        match (&self.why, &self.only) {
            (Stands::OtherApp(app), Some((_, name))) => {
                let app = app.as_deref().unwrap_or("Another app");
                [format!("{app} took over the lock screen of {name}"), words[1].clone()]
            }
            _ => words,
        }
    }

    /// Freshcoat can take it back: no app that is known would set its own again.
    pub fn can_use_again(&self) -> bool {
        self.why == Stands::OtherApp(None)
    }
}

trait UpOn {
    fn title_up_on(&self, display: &str) -> String;
}

impl UpOn for WallpaperModel {
    fn title_up_on(&self, display: &str) -> String {
        let picture = self.showing(Some(display)).and_then(|now| self.picture(&now.slot.picture));
        picture.map_or_else(|| "Your wallpaper".into(), |picture| picture.name.clone())
    }
}

/// What came of "Use Freshcoat again".
#[derive(Default)]
pub(crate) enum Tried {
    #[default]
    No,
    Waits,
    /// It moves, and that is said for a moment.
    Helped(#[allow(dead_code)] Task<()>),
}

const SAID: Duration = Duration::from_secs(6);

impl LibraryPage {
    pub(super) fn use_lock_screen_again(&mut self, display: Option<&str>, cx: &mut Context<Self>) {
        self.top.tried = Tried::Waits;
        self.change(cx, |model, cx| model.use_lock_screen_again(display, cx));
    }

    /// Whether to say that it helped.
    pub(super) fn has_helped(&mut self, stands: bool, cx: &mut Context<Self>) -> bool {
        if matches!(self.top.tried, Tried::Waits) && !stands {
            let moves = self.model.read(cx).moves_on_lock_screen();
            self.top.tried = if moves {
                Tried::Helped(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SAID).await;
                    this.update(cx, |own, cx| {
                        if matches!(own.top.tried, Tried::Helped(_)) {
                            own.top.tried = Tried::No;
                            cx.notify();
                        }
                    })
                    .ok();
                }))
            } else {
                Tried::No
            };
        }
        if stands && matches!(self.top.tried, Tried::Helped(_)) {
            self.top.tried = Tried::No;
        }
        matches!(self.top.tried, Tried::Helped(_))
    }
}
