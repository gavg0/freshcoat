//! Pictures that move on the lock screen.

use std::time::Duration;

use freshcoat_kit::{PictureSlot, Recipe};
use gpui::{Context, Task};

use super::{WallpaperModel, history::Part};
use crate::{FilmSetup, LockScreenNow, LockScreenPicture, LockScreenRefusal, LockScreenState, LoopState, Moving, Stands, together};

/// What was already said about pictures that move.
#[derive(Default)]
pub(super) struct SaidMoving {
    /// You don't want to hear it again, until there is something else to say.
    hushed: Option<Moving>,
    /// The film that was just finished, for a moment.
    done: Option<(String, Task<()>)>,
    /// The notice about a picture you have just set. It goes on with how that one gets to move.
    pub notice: Option<u64>,
}

const DONE: Duration = Duration::from_secs(10);

impl WallpaperModel {
    /// The switch in Settings. Off until you switch it on.
    pub fn moves_on_lock_screen(&self) -> bool {
        self.settings.moves_on_lock_screen
    }

    pub fn set_moves_on_lock_screen(&mut self, moves: bool, cx: &mut Context<Self>) {
        if moves == self.settings.moves_on_lock_screen {
            return;
        }
        if self.change_settings(|settings| settings.moves_on_lock_screen = moves, cx) {
            self.driver.move_on_lock_screen(moves);
            self.read_lock_screen(cx);
            self.note(Part::Moves(!moves), cx);
        }
    }

    /// Which videos are made for it, when, and what they may take.
    pub fn films(&self) -> FilmSetup {
        self.settings.films()
    }

    pub fn set_films(&mut self, setup: FilmSetup, cx: &mut Context<Self>) {
        if setup != self.films() && self.change_settings(|settings| settings.set_films(setup), cx) {
            self.driver.set_films(setup);
            self.read_lock_screen(cx);
        }
    }

    /// After `NotStarted` or `Refused`.
    pub fn try_lock_screen_again(&mut self, cx: &mut Context<Self>) {
        self.driver.try_lock_screen_again();
        self.read_lock_screen(cx);
    }

    /// After `LoopState::Failed`.
    pub fn film_lock_screen_again(&mut self, cx: &mut Context<Self>) {
        self.driver.film_lock_screen_again();
        self.read_lock_screen(cx);
    }

    /// Where another wallpaper was picked: on this display, or on all of them.
    pub fn use_lock_screen_again(&mut self, display: Option<&str>, cx: &mut Context<Self>) {
        self.driver.use_lock_screen_again(display);
        self.read_lock_screen(cx);
    }

    /// What the lock screen does and how far the films are. Pages that observe the model hear about every change.
    pub fn lock_screen(&self) -> &LockScreenNow {
        &self.lock_screen
    }

    pub(super) fn read_lock_screen(&mut self, cx: &mut Context<Self>) {
        let now = self.driver.lock_screen();
        if now == self.lock_screen {
            return;
        }
        let before = self.moving();
        self.lock_screen = now;
        let after = self.moving();
        let is_same =
            |one: &Option<Moving>, other: &Option<Moving>| one.as_ref().zip(other.as_ref()).is_some_and(|(one, other)| one.is_same(other));
        if !is_same(&before, &after) {
            let is_hushed = is_same(&self.said_moving.hushed, &before);
            if !is_same(&self.said_moving.hushed, &after) {
                self.said_moving.hushed = None;
            }
            match (before, &after) {
                (Some(Moving::Soon { name, .. } | Moving::Waits { name, .. }), _) if !is_hushed && self.is_filmed(&name) => {
                    self.say_done(name, cx)
                }
                (_, Some(Moving::Soon { .. })) => self.go_on_with_notice(cx),
                _ => {}
            }
        }
        cx.notify();
    }

    fn is_filmed(&self, name: &str) -> bool {
        self.lock_screen.pictures.iter().any(|up| matches!(up.movement, LoopState::Ready(_)) && self.name_up(up) == name)
    }

    fn say_done(&mut self, name: String, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DONE).await;
            this.update(cx, |model, cx| {
                model.said_moving.done = None;
                cx.notify();
            })
            .ok();
        });
        self.said_moving.done = Some((name, timer));
    }

    /// What there is to say about pictures that move. None while all is as it should be, or the switch is off.
    pub fn moving(&self) -> Option<Moving> {
        if !self.settings.moves_on_lock_screen || !self.state.has_something_set() {
            return None;
        }
        let stands = |why| Some(Moving::Stands(why));
        match &self.lock_screen.state {
            // Without the extension the switch in Settings can't be used either, and says why.
            LockScreenState::Off | LockScreenState::NotInstalled => return None,
            LockScreenState::Refused(LockScreenRefusal::Picked(app)) => return stands(Stands::OtherApp(app.clone())),
            LockScreenState::NotStarted | LockScreenState::Refused(_) => return stands(Stands::Trouble),
            LockScreenState::Starting | LockScreenState::On { .. } => {}
        }
        let all = &self.lock_screen.pictures;
        let ours = || all.iter().filter(|up| !up.is_declined);
        if ours().next().is_none() {
            return all.first().and_then(|up| stands(Stands::OtherApp(up.other_app.clone())));
        }
        let is_busy = |up: &&LockScreenPicture| matches!(up.movement, LoopState::Waiting | LoopState::Making(_));
        let up = ours().find(is_busy).or_else(|| ours().find(|up| matches!(up.movement, LoopState::Failed(_))))?;
        let films: Vec<LoopState> = ours().filter(|other| other.recipe == up.recipe).map(|other| other.movement.clone()).collect();
        let name = self.name_up(up);
        match together(&films) {
            LoopState::Waiting | LoopState::Making(_) if self.lock_screen.rest.is_some() => {
                Some(Moving::Waits { name, rest: self.lock_screen.rest? })
            }
            LoopState::Waiting => Some(Moving::Soon { name, share: None }),
            LoopState::Making(share) => Some(Moving::Soon { name, share: Some(share) }),
            LoopState::Failed(_) => stands(Stands::Film(name)),
            LoopState::Still | LoopState::Ready(_) => None,
        }
    }

    /// The same for a line on the main page: with the moment a film is finished, and without what you have closed.
    pub fn moving_note(&self) -> Option<Moving> {
        let done = || self.said_moving.done.as_ref().map(|(name, _)| Moving::Now { name: name.clone() });
        let is_hushed = |moving: &Moving| self.said_moving.hushed.as_ref().is_some_and(|hushed| hushed.is_same(moving));
        self.moving().or_else(done).filter(|moving| !is_hushed(moving))
    }

    pub fn dismiss_moving(&mut self, cx: &mut Context<Self>) {
        self.said_moving.hushed = self.moving();
        self.said_moving.done = None;
        cx.notify();
    }

    fn name_up(&self, up: &LockScreenPicture) -> String {
        let next = || self.on_now().now.map(|now| now.slot);
        let slot = up.recipe.as_ref().and_then(|recipe| self.slot_of(recipe, next()));
        slot.and_then(|slot| Some(self.picture(&slot.picture)?.name.clone())).unwrap_or_else(|| "Your wallpaper".into())
    }

    /// Which picture of the library this is: the one that should be up now, or one from before.
    pub fn slot_of(&self, recipe: &Recipe, next: Option<PictureSlot>) -> Option<PictureSlot> {
        let is_it = |slot: &PictureSlot| self.recipe(slot).is_some_and(|own| looks_same((&own, recipe)));
        next.filter(is_it).or_else(|| {
            let slots = self.newest().into_iter().flat_map(|picture| {
                let lit = recipe.light.map(|light| PictureSlot::lit(picture.id.clone(), light));
                [Some(PictureSlot::new(picture.id.clone())), lit]
            });
            slots.flatten().find(is_it)
        })
    }
}

/// Also when only one of them comes from a file: there colours are rounded.
pub fn looks_same((a, b): (&Recipe, &Recipe)) -> bool {
    let is_near = || a.seed == b.seed && a.light == b.light && a.base == b.base;
    let written = |recipe: &Recipe| serde_json::to_string(recipe).ok();
    a == b || is_near() && written(a) == written(b)
}
