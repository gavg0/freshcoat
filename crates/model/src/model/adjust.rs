//! What is changed right beside a picture works at once, so each change says what it did and offers the way back.

use freshcoat_kit::{DesktopState, Mode, Showing, WallpaperCollection};
use gpui::{Context, SharedString};

use super::{Before, WallpaperModel, pictures::with};
use crate::words::every;

/// A setting of a collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Mode,
    Interval,
    /// From another mode to an interval, in one go.
    Rhythm,
    Random,
    DarkOnly,
}

impl Setting {
    /// Only this one, so what else was changed since then stays.
    fn take(self, from: &WallpaperCollection, to: &mut WallpaperCollection) {
        match self {
            Self::Mode => {
                to.mode = from.mode;
                to.single.clone_from(&from.single);
                to.sun.picture.clone_from(&from.sun.picture);
                to.sun.swaps.clone_from(&from.sun.swaps);
            }
            Self::Interval => to.interval.minutes = from.interval.minutes,
            Self::Rhythm => {
                Self::Mode.take(from, to);
                Self::Interval.take(from, to);
            }
            Self::Random => to.interval.random = from.interval.random,
            Self::DarkOnly => to.dark_only = from.dark_only,
        }
    }

    fn is_same(self, one: &WallpaperCollection, other: &WallpaperCollection) -> bool {
        let mut copy = other.clone();
        self.take(one, &mut copy);
        copy == *other
    }

    fn said(self, of: &WallpaperCollection) -> String {
        let name = &of.name;
        match (self, of.mode) {
            (Self::Mode, Mode::Single) => format!("{name} stays on one picture"),
            (Self::Mode, Mode::Sun) => format!("{name} follows the sun"),
            (Self::Mode | Self::Interval | Self::Rhythm, _) => format!("{name} changes {}", every(&of.interval)),
            (Self::Random, _) if of.interval.random => format!("{name} comes in random order"),
            (Self::Random, _) => format!("{name} keeps its order"),
            (Self::DarkOnly, _) if of.dark_only => format!("{name} shows only its dark pictures in dark mode"),
            (Self::DarkOnly, _) => format!("{name} shows all its pictures in dark mode"),
        }
    }
}

/// The last change, while its notice is up: another one of the same setting goes on from there.
pub(super) struct Adjusted {
    notice: u64,
    setting: Setting,
    before: WallpaperCollection,
    after: WallpaperCollection,
}

impl WallpaperModel {
    /// Changes a setting of a collection. Several changes of it in a row go back to how it was before the first.
    pub fn adjust(&mut self, id: &str, setting: Setting, change: impl FnOnce(&mut WallpaperCollection), cx: &mut Context<Self>) {
        let Some(now) = self.collection(id).cloned() else { return };
        let mut next = now.clone();
        change(&mut next);
        if next == now {
            return;
        }
        let is_up = |last: &Adjusted| self.notice.as_ref().is_some_and(|notice| notice.id == last.notice);
        let last = self.adjusted.take().filter(|last| is_up(last) && last.setting == setting && last.before.id == id);
        if !self.save_collection(&next, cx) {
            return;
        }
        let before = last.map_or(now, |last| last.before);
        if setting.is_same(&before, &next) {
            return self.dismiss_notice(cx);
        }
        let old = before.clone();
        self.show_with(setting.said(&next), "Undo", cx, move |model, cx| {
            let Some(mut copy) = model.collection(&old.id).cloned() else { return };
            setting.take(&old, &mut copy);
            model.save_collection(&copy, cx);
        });
        self.adjusted = self.notice.as_ref().map(|notice| Adjusted { notice: notice.id, setting, before, after: next });
    }

    /// So often from now on, whatever it did before.
    pub fn adjust_rhythm(&mut self, id: &str, minutes: i64, cx: &mut Context<Self>) {
        let is_same_mode = self.collection(id).is_some_and(|own| own.mode == Mode::Interval);
        let setting = if is_same_mode { Setting::Interval } else { Setting::Rhythm };
        self.adjust(id, setting, |own| (own.mode, own.interval.minutes) = (Mode::Interval, minutes), cx);
    }

    /// The same setting was changed somewhere else: going back would take that away.
    pub(super) fn follow_adjusted(&mut self, now: &WallpaperCollection, cx: &mut Context<Self>) {
        if let Some(last) = self.adjusted.take_if(|last| last.after.id == now.id && !last.setting.is_same(&last.after, now)) {
            self.end_way_back(last.notice, cx);
        }
    }

    /// Says what was put on, with what was there before to go back to.
    pub fn show_way_back(&mut self, text: impl Into<SharedString>, before: Before, cx: &mut Context<Self>) {
        self.show_with(text, "Undo", cx, move |model, cx| _ = model.bring_back(&before, cx));
        self.way_back = self.notice.as_ref().map(|notice| notice.id);
    }

    /// Single, Interval or Sun for something in the library, whether it is on or not. A lone picture becomes a collection of its
    /// own. Returns what it is afterwards.
    pub fn adjust_mode(&mut self, showing: &Showing, mode: Mode, cx: &mut Context<Self>) -> Showing {
        let id = match showing {
            Showing::Collection(id) => {
                let Some(stored) = self.collection(id).cloned() else { return showing.clone() };
                let slot = self.shown(&stored).map(|now| now.slot.picture);
                let mut ready = stored;
                self.ready_for_sun(&mut ready);
                self.adjust(
                    id,
                    Setting::Mode,
                    |collection| {
                        if mode == Mode::Single && collection.mode != mode && slot.is_some() {
                            collection.single = slot;
                        }
                        if mode == Mode::Sun {
                            collection.sun = ready.sun;
                        }
                        collection.mode = mode;
                    },
                    cx,
                );
                return showing.clone();
            }
            Showing::Picture(id) if mode != Mode::Single => id,
            Showing::Picture(_) => return showing.clone(),
        };
        let Some(name) = self.picture(id).map(|picture| picture.name.clone()) else { return showing.clone() };
        let before = self.before();
        let made = self.new_collection(&name, vec![id.clone()], mode, cx);
        if self.collection(&made.id).is_none() {
            return showing.clone();
        }
        let next = Showing::Collection(made.id.clone());
        let mut state = self.state.clone();
        let all = state.shared.iter_mut().chain(state.displays.values_mut().filter_map(|memory| memory.running.as_mut()));
        for running in all.filter(|running| running.showing == *showing) {
            *running = freshcoat_kit::Running::new(next.clone(), self.now);
        }
        let was_on = state != self.state;
        if was_on && !self.write(state, true, cx) {
            self.throw_out(&made, cx);
            return showing.clone();
        }
        let text = format!("{} is a collection now, so more pictures can join it", made.name);
        self.show_with(text, "Undo", cx, move |model, cx| {
            if !was_on || model.bring_back(&before, cx) {
                model.throw_out(&made, cx);
            }
        });
        self.way_back = self.notice.as_ref().filter(|_| was_on).map(|notice| notice.id);
        next
    }

    /// A collection that was only made on the way, unless something was done with it since.
    fn throw_out(&mut self, made: &WallpaperCollection, cx: &mut Context<Self>) {
        let is_as_made = |now: &&WallpaperCollection| now.pictures == made.pictures && now.name == made.name;
        if let Some(now) = self.collection(&made.id).filter(is_as_made).cloned() {
            self.save_collection(&WallpaperCollection { deleted_at: Some(now.created_at), ..now }, cx);
        }
    }

    /// `set_separate`, with a way back.
    pub fn adjust_separate(&mut self, separate: bool, cx: &mut Context<Self>) {
        let before = self.before();
        self.set_separate(separate, cx);
        if self.state.separate == separate && before.is_separate() != separate {
            let text = if separate { "Each display can have its own now" } else { "Every display shows the same now" };
            self.show_way_back(text, before, cx);
        }
    }

    /// `set_moves_on_lock_screen`, with a way back.
    pub fn adjust_lock_screen(&mut self, moves: bool, cx: &mut Context<Self>) {
        let before = self.moves_on_lock_screen();
        self.set_moves_on_lock_screen(moves, cx);
        if self.moves_on_lock_screen() != before {
            let text = if moves { "Pictures move on the lock screen" } else { "Pictures stand still on the lock screen" };
            self.show_with(text, "Undo", cx, move |model, cx| model.set_moves_on_lock_screen(before, cx));
        }
    }

    /// Puts a picture or a collection on, says so and offers what was on before. `on` as for `set`. False when it couldn't.
    pub fn put_on(&mut self, showing: Showing, on: Option<&str>, cx: &mut Context<Self>) -> bool {
        // With only one here, everything means that one: what is set on a display that is away waits for it.
        let home = self.home_display().filter(|_| self.displays.len() == 1);
        let on = on.or(home.as_deref());
        let before = self.before();
        if !self.set_it(showing.clone(), on, cx) {
            return false;
        }
        self.say_it_was_put_on(&showing, on, before, cx);
        true
    }

    /// "IMG 4413 is on your desktop. My autumn stopped."
    pub(super) fn say_it_was_put_on(&mut self, showing: &Showing, on: Option<&str>, before: Before, cx: &mut Context<Self>) {
        let Some(name) = self.title_of(showing) else { return };
        let display = on.and_then(|on| self.displays.iter().find(|display| display.id == on));
        let place = match display.filter(|_| self.displays.len() > 1) {
            Some(display) => &display.name,
            None if self.displays.len() > 1 => "every display",
            None => "your desktop",
        };
        let stopped = self.stopped(before.state()).map(|names| format!("{names} stopped."));
        let text = with(format!("{name} is on {place}"), stopped);
        self.show_way_back(text, before, cx);
        self.said_moving.notice = self.notice.as_ref().map(|notice| notice.id);
    }

    /// The collections that changed by themselves at `before` and run nowhere any more.
    fn stopped(&self, before: &DesktopState) -> Option<String> {
        let mut names: Vec<&str> = Vec::new();
        for display in &self.displays {
            let Some(running) = before.running(&display.id) else { continue };
            let Some(name) = self.title_of(&running.showing).filter(|name| !names.contains(name)) else { continue };
            if self.now_of(running).is_some_and(|now| now.until.is_some()) && !self.is_showing(&running.showing) {
                names.push(name);
            }
        }
        (!names.is_empty()).then(|| names.join(" and "))
    }
}
