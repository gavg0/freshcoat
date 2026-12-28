//! What a display still shows although nothing is set there: Freshcoat was told to leave it alone, or it was deleted.

use std::rc::Rc;

use freshcoat_kit::{Date, DesktopState, Left, PictureSlot, Recipe, Running, Showing, WallpaperCollection};
use gpui::{Context, SharedString};

use super::{WallpaperModel, notices::Perform};
use crate::HomeText;

#[derive(Clone, Debug, PartialEq)]
pub struct LeftOver {
    /// "Glass Works", also when that is deleted.
    pub name: String,
    /// None: nobody knows any more what it looks like.
    pub look: Option<(PictureSlot, Recipe)>,
    /// Since when Freshcoat leaves it alone. None: what was set is deleted.
    pub alone: Option<Date>,
    /// One picture, not a collection.
    pub is_picture: bool,
}

impl LeftOver {
    /// "Its last picture"
    pub fn whose(&self) -> &'static str {
        if self.is_picture { "It" } else { "Its last picture" }
    }
}

impl WallpaperModel {
    /// None while something that exists is set there, while nothing ever was, and while your own wallpaper is back.
    pub fn left_over(&self, on: Option<&str>) -> Option<LeftOver> {
        let main = self.main_display().id;
        let display = on.unwrap_or(&main);
        if let Some(running) = self.state.running(display) {
            return self.title_of(&running.showing).is_none().then(|| self.last_of(running, None))?;
        }
        let left = self.state.left.as_ref().filter(|left| !left.is_own_back)?;
        self.last_of(left.running(display)?, Some(left.at))
    }

    fn last_of(&self, running: &Running, alone: Option<Date>) -> Option<LeftOver> {
        let gone = |id: &String| self.deleted.collections.get(id);
        let (name, slot) = match &running.showing {
            Showing::Picture(id) => {
                let name = self.pictures.get(id).or_else(|| self.deleted.pictures.get(id)).map(|picture| picture.name.clone())?;
                (name, Some(PictureSlot::new(id.clone())))
            }
            Showing::Collection(id) => {
                let own = self.collection(id).or_else(|| gone(id))?;
                let at = alone.or(own.deleted_at).map_or(self.now, |at| at.min(self.now));
                let shown = self.schedule().now(running, Some(&self.with_deleted(own)), at, None);
                (own.name.clone(), shown.map(|now| now.slot))
            }
        };
        let look = slot.and_then(|slot| {
            let picture = self.pictures.get(&slot.picture).or_else(|| self.deleted.pictures.get(&slot.picture))?;
            let recipe = if slot.light.is_some() { picture.recipe.lit(slot.light) } else { picture.recipe.clone() };
            Some((slot, recipe))
        });
        Some(LeftOver { name, look, alone, is_picture: matches!(running.showing, Showing::Picture(_)) })
    }

    /// `on_desktop`, with the pictures that were deleted along with it.
    fn with_deleted(&self, own: &WallpaperCollection) -> WallpaperCollection {
        let has_some = own.pictures.iter().any(|id| self.pictures.contains_key(id));
        if has_some { self.on_desktop(own) } else { own.clone() }
    }

    // Leave it alone ---------------------------------------------------------------------------------------------------

    /// Since when Freshcoat leaves the desktop alone, because somebody said so.
    pub fn left_alone_at(&self) -> Option<Date> {
        self.state.left.as_ref().map(|left| left.at)
    }

    /// For the state after it: what is on now.
    pub(super) fn leaving(&self) -> Option<Left> {
        let state = &self.state;
        if !state.has_something_set() {
            return state.left.clone();
        }
        let each = state.displays.iter().filter_map(|(id, memory)| Some((id.clone(), memory.running.clone()?)));
        let displays = if state.separate { each.collect() } else { Default::default() };
        Some(Left { at: self.now, shared: state.shared.clone(), separate: state.separate, displays, is_own_back: false })
    }

    /// The state with everything on again that was. None when nothing of it is there any more.
    fn on_again(&self) -> Option<DesktopState> {
        let left = self.state.left.as_ref()?;
        let is_there = |running: &&Running| self.title_of(&running.showing).is_some();
        let mut next =
            DesktopState { separate: left.separate, shared: left.shared.as_ref().filter(is_there).cloned(), ..self.state.clone() };
        for (id, memory) in &mut next.displays {
            memory.running = left.displays.get(id).filter(is_there).cloned();
        }
        next.has_something_set().then_some(next)
    }

    /// "Slow Halo": what "Go on with …" would put on again.
    pub fn left_name(&self) -> Option<&str> {
        let next = self.on_again()?;
        let main = next.running(&self.main_display().id);
        let any = next.shared.iter().chain(next.displays.values().filter_map(|memory| memory.running.as_ref())).next();
        self.title_of(&main.or(any)?.showing)
    }

    pub fn go_on_again(&mut self, cx: &mut Context<Self>) {
        let (Some(next), Some(name)) = (self.on_again(), self.left_name().map(str::to_owned)) else { return };
        if self.write(next, true, cx) {
            self.show_desktop_step(format!("{name} is on again"), cx);
        }
    }

    // Deleted ----------------------------------------------------------------------------------------------------------

    /// The displays whose picture is still up although what was set there is gone.
    pub(super) fn orphans(&self) -> Vec<String> {
        let is_gone = |running: &Running| self.title_of(&running.showing).is_none();
        let all = self.displays.iter().map(|display| &display.id);
        all.filter(|id| self.running(Some(id)).is_some_and(is_gone)).cloned().collect()
    }

    /// After "Deleted Glass Works": "Its last picture stays on 2 displays." None when it was on none that had something before.
    pub(super) fn still_up(&self, before: &[String], what: &str) -> Option<String> {
        let new: Vec<_> = self.orphans().into_iter().filter(|id| !before.contains(id)).collect();
        let place = match &new[..] {
            [] => return None,
            _ if self.displays.len() == 1 => "your desktop".to_owned(),
            [one] => self.displays.iter().find(|display| display.id == *one).map(|display| display.name.clone())?,
            many if many.len() == self.displays.len() => "every display".to_owned(),
            many => format!("{} displays", many.len()),
        };
        Some(format!("{what} stays on {place}."))
    }

    /// Says what was deleted. While its picture is still up, a button beside Undo puts on what was there before.
    pub(super) fn say_deleted(&mut self, text: String, up: Option<String>, undo: Perform, cx: &mut Context<Self>) {
        let Some(up) = up else { return self.present(text.into(), false, [("Undo".into(), undo)], 7, cx) };
        let other = self.before_the_deleted().map(|to| {
            let name = SharedString::from(format!("Back to {}", HomeText::short(&self.back_name(&to), 22)));
            let back: Perform = Rc::new(move |model, cx| _ = model.go_back(&to, cx));
            (name, back)
        });
        self.present(format!("{text}. {up}").into(), false, std::iter::once(("Undo".into(), undo)).chain(other), 10, cx);
    }
}
