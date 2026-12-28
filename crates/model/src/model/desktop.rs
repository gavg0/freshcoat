//! What is on the desktop.

use std::{collections::BTreeMap, rc::Rc};

use freshcoat_desktop::{DesktopImage, DesktopProblem};
use freshcoat_kit::{
    DesktopState, DisplayMemory, Left, Mode, PictureSlot, Place, Recipe, Running, Showing, TryOn, WallpaperCollection, adding,
};
use freshcoat_render::{AccentSetup, MacAccent};
use gpui::{Context, SharedString};

use super::{
    WallpaperModel,
    history::{Part, is_same_desktop},
    notices::Perform,
};
use crate::{DesktopLook, HomeText, Settings};

/// Seconds a try-on lasts unless it is renewed.
const TRY_ON: f64 = 180.0;

/// Whether a display's own wallpaper came back.
type Back = (String, Result<(), DesktopProblem>);

/// What was set, and what the desktop was then: more than the state says, because what is set can be gone from the library.
#[derive(Clone)]
pub struct Before {
    state: DesktopState,
    look: DesktopLook,
    /// How many displays had been unplugged by then.
    unplugged: usize,
}

/// What is set where, without how far it is.
pub(super) fn what_is_on(state: &DesktopState) -> (bool, Option<&Showing>, Vec<(&String, &Showing)>) {
    let each = state.displays.iter().filter_map(|(id, memory)| Some((id, &memory.running.as_ref()?.showing))).collect();
    (state.separate, state.shared.as_ref().map(|running| &running.showing), each)
}

impl Before {
    pub(super) fn state(&self) -> &DesktopState {
        &self.state
    }

    pub fn is_separate(&self) -> bool {
        self.state.separate
    }
}

impl WallpaperModel {
    /// Sets a picture or a collection. `on` None sets every display and ends "one for each".
    pub fn set(&mut self, showing: Showing, on: Option<&str>, cx: &mut Context<Self>) {
        self.set_it(showing, on, cx);
    }

    /// `set`, for a caller with something to say about it. False when it couldn't be saved, or when it isn't in the library
    /// because it couldn't be saved itself.
    pub fn set_it(&mut self, showing: Showing, on: Option<&str>, cx: &mut Context<Self>) -> bool {
        self.title_of(&showing).is_some() && self.set_running(Running::new(showing, self.now), on, cx)
    }

    pub(super) fn set_running(&mut self, running: Running, on: Option<&str>, cx: &mut Context<Self>) -> bool {
        let mut next = self.state.clone();
        next.try_on = None;
        match on.filter(|_| self.displays.len() > 1 || self.state.separate) {
            Some(display) => {
                if !next.separate {
                    next.separate = true;
                    // The others keep showing what they show now.
                    for other in self.displays.iter().filter(|other| other.id != display) {
                        if let Some(memory) = next.displays.get_mut(&other.id) {
                            memory.running = next.shared.clone();
                        }
                    }
                }
                let size = self.main_display().size;
                let unknown = || DisplayMemory { name: "Display".into(), size, running: None };
                next.displays.entry(display.to_owned()).or_insert_with(unknown).running = Some(running);
            }
            None => {
                next.separate = false;
                next.shared = Some(running);
            }
        }
        self.write(next, true, cx)
    }

    /// Changes how a display runs on, or every one while they all show the same.
    pub(super) fn put_running(&mut self, running: Running, on: Option<&str>, cx: &mut Context<Self>) -> bool {
        let mut next = self.state.clone();
        next.try_on = None;
        self.put(running, on, &mut next);
        self.write(next, true, cx)
    }

    pub(super) fn put(&self, running: Running, on: Option<&str>, next: &mut DesktopState) {
        if !next.separate {
            next.shared = Some(running);
        } else if let Some(memory) = next.displays.get_mut(on.unwrap_or(&self.main_display().id)) {
            memory.running = Some(running);
        }
    }

    /// Freshcoat leaves the desktop alone from now on. The last picture stays, unless you want back what was there before.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let before = self.before();
        if !self.leave_alone(cx) {
            return;
        }
        let own = self.driver.own_wallpaper_problems();
        let undo = Self::set_again(before.clone());
        let text = HomeText::left_alone(&own);
        if own.iter().any(|(_, problem)| problem.is_none()) {
            let back: Perform = Rc::new(move |model, cx| model.bring_own_back(before.clone(), cx));
            self.present(text.into(), false, [undo, ("Put my wallpaper back".into(), back)], 10, cx);
        } else {
            self.present(text.into(), false, [undo], 7, cx);
        }
        self.way_back = self.notice.as_ref().map(|notice| notice.id);
    }

    /// Puts your own wallpaper from before Freshcoat back, where it is known, and leaves the desktop alone from now on.
    pub fn put_own_back(&mut self, cx: &mut Context<Self>) {
        self.bring_own_back(self.before(), cx);
    }

    fn bring_own_back(&mut self, before: Before, cx: &mut Context<Self>) {
        if !self.leave_alone(cx) {
            return;
        }
        let done = self.driver.put_back_own_wallpapers();
        if done.iter().any(|(_, done)| done.is_ok())
            && let Some(left) = &self.state.left
        {
            let left = Left { is_own_back: true, ..left.clone() };
            self.write(DesktopState { left: Some(left), ..self.state.clone() }, false, cx);
        }
        self.read_desktop();
        self.accent = (self.mac_accent)();
        self.owed.extend(Self::behind_full_screen(&done).into_iter().map(|display| (display, None)));
        let text = HomeText::own_back(&done, &self.displays);
        let undo = before.state.has_something_set().then(|| Self::set_again(before));
        self.present(text.into(), Self::has_failed(&done), undo, 7, cx);
    }

    /// False when that couldn't be saved. Then it was said, and everything is as it was.
    fn leave_alone(&mut self, cx: &mut Context<Self>) -> bool {
        let mut next = self.state.clone();
        next.try_on = None;
        next.shared = None;
        next.displays.values_mut().for_each(|memory| memory.running = None);
        next.left = self.leaving();
        if next != self.state {
            self.write(next, true, cx);
        }
        !self.state.has_something_set()
    }

    fn set_again(before: Before) -> (SharedString, Perform) {
        ("Undo".into(), Rc::new(move |model, cx| _ = model.bring_back(&before, cx)))
    }

    /// For `bring_back`.
    pub fn before(&self) -> Before {
        let state = DesktopState { try_on: None, ..self.state.clone() };
        Before { state, look: self.driver.look(), unplugged: self.unplugged.len() }
    }

    /// What was on then, with what is known of this Mac since.
    pub(super) fn as_at(&self, then: &DesktopState) -> DesktopState {
        let mut next = DesktopState { place: self.state.place.clone(), try_on: None, ..then.clone() };
        for (id, memory) in &self.state.displays {
            let running = then.displays.get(id).map_or(&memory.running, |then| &then.running).clone();
            next.displays.insert(id.clone(), DisplayMemory { running, ..memory.clone() });
        }
        next
    }

    /// Every display shows again what it did at `before`, also when what was set then is gone or empty by now, and the accent is
    /// the one from then. What is new since stays known: where you are, and displays that came or changed.
    /// False when that couldn't be saved. Then it was said, and everything is as it was.
    pub fn bring_back(&mut self, Before { state: before, look, unplugged }: &Before, cx: &mut Context<Self>) -> bool {
        let next = self.as_at(before);
        let is_freed = |display: &&String| self.state.running(display) != next.running(display) && !self.has_picture(&next, display);
        let is_here = |display: &String| self.displays.iter().any(|connected| connected.id == *display);
        let (freed, mut away): (Vec<String>, Vec<String>) = self.state.displays.keys().filter(is_freed).cloned().partition(is_here);
        // One that was away all the time still shows what it did.
        away.retain(|display| self.unplugged[*unplugged..].contains(display));
        // From before the desktop follows, which changes it.
        let status = self.folder.read_status();
        if !self.write(next, true, cx) {
            return false;
        }
        self.owed.extend(away.into_iter().map(|display| (display.clone(), look.images.get(&display).cloned())));
        self.driver.match_again(look);
        if !freed.is_empty() {
            let last = |display: &String| status.as_ref()?.displays.get(display)?.file.clone();
            self.show_again(&freed, &look.images, |display| last(display).is_some(), true, cx);
        }
        self.accent = (self.mac_accent)();
        true
    }

    /// Whether the desktop follows `state` on a display. Not when what is set there is gone or empty.
    fn has_picture(&self, state: &DesktopState, display: &str) -> bool {
        state.running(display).is_some_and(|running| self.now_of(running).is_some())
    }

    /// A display that was away or behind a full-screen app when its picture from before went back gets it once it can.
    pub(super) fn settle_debts(&mut self, cx: &mut Context<Self>) {
        let is_here = |display: &String| self.displays.iter().any(|connected| connected.id == *display);
        let (mut back, owed): (BTreeMap<_, _>, _) = std::mem::take(&mut self.owed).into_iter().partition(|(display, _)| is_here(display));
        self.owed = owed;
        back.retain(|display, _| !self.has_picture(&self.state, display));
        if !back.is_empty() {
            let displays: Vec<String> = back.keys().cloned().collect();
            let images = back.into_iter().filter_map(|(display, image)| Some((display, image?))).collect();
            self.show_again(&displays, &images, |_| false, false, cx);
        }
    }

    fn behind_full_screen(done: &[Back]) -> Vec<String> {
        done.iter().filter(|(_, done)| *done == Err(DesktopProblem::FullScreen)).map(|(display, _)| display.clone()).collect()
    }

    /// Behind a full-screen app it only comes later.
    fn has_failed(done: &[Back]) -> bool {
        done.iter().any(|(_, done)| done.as_ref().is_err_and(|problem| *problem != DesktopProblem::FullScreen))
    }

    /// These displays show what was there before Freshcoat's picture. One sees that, so only what stands in the way is said.
    fn show_again(
        &mut self,
        displays: &[String],
        images: &BTreeMap<String, DesktopImage>,
        has_changed: impl Fn(&String) -> bool,
        says_later: bool,
        cx: &mut Context<Self>,
    ) {
        let mut done = self.driver.show_again(displays, images);
        self.read_desktop();
        let later = Self::behind_full_screen(&done);
        if !says_later {
            done.retain(|(display, _)| !later.contains(display));
        }
        self.owed.extend(later.into_iter().map(|display| (display.clone(), images.get(&display).cloned())));
        // Undone before the picture was up, there is nothing to put back.
        let is_unknown = |display: &String| has_changed(display) && !done.iter().any(|(known, _)| known == display);
        if done.iter().all(|(_, done)| done.is_ok()) {
            if !displays.iter().any(is_unknown) {
                return;
            }
            done.clear();
        }
        self.present(HomeText::own_back(&done, &self.displays).into(), Self::has_failed(&done), [], 7, cx);
    }

    /// Same on every display, or one each. Going back to the same keeps the main display's.
    pub fn set_separate(&mut self, separate: bool, cx: &mut Context<Self>) {
        if separate == self.state.separate {
            return;
        }
        let mut next = self.state.clone();
        next.separate = separate;
        if separate {
            for display in &self.displays {
                if let Some(memory) = next.displays.get_mut(&display.id).filter(|memory| memory.running.is_none()) {
                    memory.running = next.shared.clone();
                }
            }
        } else if let Some(main) = next.displays.get(&self.main_display().id).and_then(|memory| memory.running.clone()) {
            next.shared = Some(main);
        }
        self.write(next, true, cx);
    }

    /// Single, Interval or Sun for what a display shows. A lone picture becomes a collection of its own the first time.
    pub fn set_mode(&mut self, mode: Mode, on: Option<&str>, cx: &mut Context<Self>) {
        if let Some(collection) = self.collection_showing(on).cloned() {
            let slot = self.showing(on).map(|now| now.slot);
            return self.set_mode_of(mode, &collection, slot.as_ref(), cx);
        }
        let Some(Showing::Picture(id)) = self.running(on).map(|running| running.showing.clone()) else { return };
        let Some(name) = self.picture(&id).map(|picture| picture.name.clone()).filter(|_| mode != Mode::Single) else { return };
        let made = self.new_collection(&name, vec![id], mode, cx);
        let main = self.main_display().id;
        let on = self.state.separate.then(|| on.unwrap_or(&main).to_owned());
        self.set(Showing::Collection(made.id), on.as_deref(), cx);
    }

    /// Single keeps up what is there now, `slot`. In dark mode that can be a stand-in, so the mode it is in already changes nothing.
    pub fn set_mode_of(&mut self, mode: Mode, collection: &WallpaperCollection, slot: Option<&PictureSlot>, cx: &mut Context<Self>) {
        if mode == collection.mode {
            return;
        }
        let mut copy = collection.clone();
        if let Some(slot) = slot.filter(|_| mode == Mode::Single) {
            copy.single = Some(slot.picture.clone());
        }
        copy.mode = mode;
        if mode == Mode::Sun {
            self.ready_for_sun(&mut copy);
        }
        self.save_collection(&copy, cx);
    }

    /// What Skip runs next. None when it would change nothing on the desktop.
    pub fn skipped(&self, on: Option<&str>) -> Option<Running> {
        let running = self.running(on)?;
        let collection = self.on_desktop(self.collection_showing(on)?);
        let skipped = self.schedule().skipped(running, &collection, self.now);
        (skipped != *running).then_some(skipped)
    }

    /// Shows a picture on the real desktop for a while without setting it. Call `renew_try_on` every minute while looking.
    pub fn try_on(&mut self, recipe: &Recipe, on: Option<&str>, cx: &mut Context<Self>) {
        let until = adding(freshcoat_kit::now(), TRY_ON);
        let mut next = self.state.clone();
        next.try_on = Some(TryOn { recipe: recipe.clone(), display: on.map(str::to_owned), until });
        self.write(next, true, cx);
    }

    pub fn renew_try_on(&mut self, cx: &mut Context<Self>) {
        let mut next = self.state.clone();
        if let Some(try_on) = &mut next.try_on {
            try_on.until = adding(freshcoat_kit::now(), TRY_ON);
            self.write(next, true, cx);
        }
    }

    /// Puts the old wallpaper back.
    pub fn end_try_on(&mut self, cx: &mut Context<Self>) {
        if self.state.try_on.is_some() {
            let next = DesktopState { try_on: None, ..self.state.clone() };
            self.write(next, true, cx);
        }
    }

    pub fn set_place(&mut self, place: Option<Place>, cx: &mut Context<Self>) {
        let next = DesktopState { place, ..self.state.clone() };
        self.write(next, true, cx);
    }

    /// Switched off, your own accent comes back.
    pub fn set_accent_follows(&mut self, follows: bool, cx: &mut Context<Self>) {
        let before = self.settings.accent_follows;
        if self.change_settings(|settings| settings.accent_follows = follows, cx) {
            self.driver.follow_accent(follows);
            if before != follows {
                self.note(Part::Follows(before), cx);
            }
        }
    }

    /// Without it Freshcoat goes on unseen, and opening it again brings its window.
    pub fn set_menu_bar_item(&mut self, shows: bool, cx: &mut Context<Self>) {
        self.change_settings(|settings| settings.hides_menu_bar_item = !shows, cx);
    }

    pub fn set_sounds(&mut self, has: bool, cx: &mut Context<Self>) {
        self.change_settings(|settings| settings.is_silent = !has, cx);
    }

    /// Whether GitHub is asked once a day. Asking by hand always works.
    pub fn set_looks_for_updates(&mut self, looks: bool, cx: &mut Context<Self>) {
        self.change_settings(|settings| settings.never_looks_for_updates = !looks, cx);
    }

    /// Whether agents on this Mac may ask for something.
    pub fn set_lets_agents_in(&mut self, lets: bool, cx: &mut Context<Self>) {
        self.change_settings(|settings| settings.lets_agents_in = lets, cx);
    }

    /// The version that can be had, for the sign on the gear.
    pub fn set_newer_version(&mut self, version: Option<SharedString>, cx: &mut Context<Self>) {
        if self.newer_version != version {
            self.newer_version = version;
            cx.notify();
        }
    }

    pub fn set_home_tool(&mut self, tool: &str, cx: &mut Context<Self>) {
        if self.settings.home_tool.as_deref() != Some(tool) {
            self.change_settings(|settings| settings.home_tool = Some(tool.to_owned()), cx);
        }
    }

    /// Don't suggest one for the picture that is up again.
    pub fn dismiss_accent(&mut self, cx: &mut Context<Self>) {
        if let Some(now) = self.showing(None) {
            self.change_settings(|settings| settings.dismiss_accent(&now.slot.picture), cx);
        }
    }

    pub(super) fn change_settings(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) -> bool {
        // Another part of the app keeps its own keys in the same file.
        let mut next = Settings::read(&self.folder);
        next.accent_follows = self.settings.accent_follows;
        next.hides_menu_bar_item = self.settings.hides_menu_bar_item;
        next.is_silent = self.settings.is_silent;
        next.never_looks_for_updates = self.settings.never_looks_for_updates;
        next.lets_agents_in = self.settings.lets_agents_in;
        next.moves_on_lock_screen = self.settings.moves_on_lock_screen;
        next.set_films(self.settings.films());
        next.knows_freshcoat = self.settings.knows_freshcoat;
        next.known_tips.clone_from(&self.settings.known_tips);
        next.dismissed_accents.clone_from(&self.settings.dismissed_accents);
        next.collection_order.clone_from(&self.settings.collection_order);
        next.shuffle_taste.clone_from(&self.settings.shuffle_taste);
        next.home_tool.clone_from(&self.settings.home_tool);
        change(&mut next);
        cx.notify();
        if let Err(error) = next.write(&self.folder) {
            self.show_problem(format!("That couldn't be saved: {error}"), cx);
            return false;
        }
        self.settings = next;
        true
    }

    /// Sets macOS's accent once, with a way back: the button under a suggestion.
    pub fn use_accent(&mut self, accent: MacAccent, cx: &mut Context<Self>) {
        let before = self.driver.accent_setup();
        self.driver.set_accent(accent);
        self.accent = (self.mac_accent)();
        self.note(Part::Accent(before, self.driver.accent_setup()), cx);
        self.show_step(format!("The macOS accent is {} now", accent.title()), cx);
        cx.notify();
    }

    /// The accent and the highlight as they were. Multicolour too, which is no accent.
    pub(super) fn take_accent(&mut self, setup: &AccentSetup, cx: &mut Context<Self>) {
        self.driver.set_accent_setup(setup);
        self.accent = (self.mac_accent)();
        cx.notify();
    }

    /// False when it couldn't be saved. Then that was said, and everything is as it was.
    pub(super) fn write(&mut self, mut next: DesktopState, tell: bool, cx: &mut Context<Self>) -> bool {
        cx.notify();
        if next.has_something_set() {
            next.left = None;
        }
        let before = (tell && !is_same_desktop(&self.state, &next)).then(|| self.before());
        if let Err(error) = self.folder.save_state(&next) {
            self.show_problem(format!("That couldn't be saved: {error}"), cx);
            return false;
        }
        let is_other = what_is_on(&self.state) != what_is_on(&next);
        self.state = next;
        if tell {
            if is_other && let Some(notice) = self.way_back.take() {
                self.end_way_back(notice, cx);
            }
            self.read_desktop();
            self.driver.changed();
        }
        self.note_up();
        if let Some(before) = before {
            let after = DesktopState { try_on: None, ..self.state.clone() };
            self.note(Part::Desktop(Box::new(before), Box::new(after)), cx);
        }
        true
    }
}
