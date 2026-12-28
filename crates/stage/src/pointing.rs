//! What the mouse shows in the window: by resting on a picture or a light, by a click that keeps it there, and by a second
//! one that puts it up.

use std::time::Duration;

use freshcoat_kit::{Mode, PictureID, PictureSlot, SunLight};
use gpui::{Context, Modifiers, Task};

use crate::page::{Scene, StagePage, after};

/// A first click takes back what the last one kept only when no second one follows it.
const TWICE: Duration = Duration::from_millis(300);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Look {
    Picture(PictureID),
    Light(SunLight),
}

#[derive(Default)]
pub(crate) struct Pointing {
    /// Where the mouse has gone, and the wait before that is shown.
    to: Option<(Option<Look>, Task<()>)>,
    /// What a click would let go of.
    lets_go: Option<Task<()>>,
}

impl Pointing {
    pub fn stop(&mut self) {
        self.to = None;
    }
}

impl StagePage {
    fn pointed_at(&self) -> Option<Look> {
        self.pointed.clone().map(Look::Picture).or(self.pointed_light.map(Look::Light))
    }

    pub(crate) fn point(&mut self, to: Option<Look>) {
        (self.pointed, self.pointed_light) = match to {
            Some(Look::Picture(id)) => (Some(id), None),
            Some(Look::Light(light)) => (None, Some(light)),
            None => (None, None),
        };
    }

    /// Shows it in the window after a moment, and at once from then on. Leaving goes back to what is on.
    pub(crate) fn point_at(&mut self, look: Option<Look>, cx: &mut Context<Self>) {
        let now = self.pointed_at();
        let is_known = match &self.pointing.to {
            Some((to, _)) => *to == look,
            None => now == look,
        };
        if is_known {
            return;
        }
        if now == look || self.is_dragging() {
            return self.pointing.stop();
        }
        let wait = Duration::from_millis(if now.is_some() { 60 } else { 180 });
        let to = look.clone();
        let waiting = after(wait, cx, move |own, _| {
            own.point(to);
            if let Some((_, task)) = own.pointing.to.take() {
                task.detach();
            }
        });
        self.pointing.to = Some((look, waiting));
    }

    pub(crate) fn press_tile(&mut self, id: PictureID, clicks: usize, keys: Modifiers, cx: &mut Context<Self>) {
        self.pointing.stop();
        self.pointing.lets_go = None;
        let Some(scene) = self.scene() else { return };
        if keys.platform || keys.shift || !self.chosen.is_empty() {
            let from = self.pinned.take();
            self.chosen.click(&id, keys.shift, from.as_ref(), &scene.all.pictures);
            return cx.notify();
        }
        match clicks {
            0 | 1 => self.click_tile(id, &scene, cx),
            2 => self.show_it(&Look::Picture(id), cx),
            _ => {}
        }
    }

    fn click_tile(&mut self, id: PictureID, scene: &Scene, cx: &mut Context<Self>) {
        if scene.all.mode == Mode::Single {
            self.pinned = None;
            let collection = self.id.clone();
            self.model.update(cx, |model, cx| model.keep_up(&id, &collection, cx));
        } else if self.pinned.as_ref() == Some(&id) {
            self.pointing.lets_go = Some(after(TWICE, cx, |own, _| own.pinned = None));
        } else {
            self.pinned = Some(id.clone());
        }
        self.point(Some(Look::Picture(id)));
        cx.notify();
    }

    pub(crate) fn press_light(&mut self, light: SunLight, clicks: usize, cx: &mut Context<Self>) {
        self.pointing.stop();
        self.pointing.lets_go = None;
        match clicks {
            0 | 1 => self.click_light(light, cx),
            2 => self.show_it(&Look::Light(light), cx),
            _ => {}
        }
    }

    pub(crate) fn click_light(&mut self, light: SunLight, cx: &mut Context<Self>) {
        if self.light == Some(light) {
            self.pointing.lets_go = Some(after(TWICE, cx, |own, _| own.light = None));
        } else {
            self.light = Some(light);
        }
        self.track.forget_pointer();
        cx.notify();
    }

    /// The picture of a light, or a picture as it is.
    pub(crate) fn slot_of(&self, look: &Look, scene: &Scene) -> Option<PictureSlot> {
        match look {
            Look::Picture(id) => Some(PictureSlot::new(id.clone())),
            Look::Light(light) => scene.all.sun_slot(*light),
        }
    }

    pub(crate) fn is_up(&self, look: &Look, scene: &Scene, cx: &gpui::App) -> bool {
        self.slot_of(look, scene).is_some_and(|slot| self.model.read(cx).is_up(&slot, &self.id))
    }

    /// Puts it on the desktop, and the collection goes on from there.
    pub(crate) fn show_it(&mut self, look: &Look, cx: &mut Context<Self>) {
        let Some(scene) = self.scene() else { return };
        let Some(slot) = self.slot_of(look, &scene) else { return };
        let light = if let Look::Light(light) = look { Some(*light) } else { None };
        let id = self.id.clone();
        if self.is_up(look, &scene, cx) || self.model.update(cx, |model, cx| model.show_now(&slot.picture, light, &id, None, cx)) {
            (self.pinned, self.light) = (None, None);
            self.track.forget_pointer();
        }
        cx.notify();
    }
}

#[cfg(test)]
#[path = "tests/showing.rs"]
mod tests;
