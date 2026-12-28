//! The keys of the page: arrows walk through the timeline, return puts up what is looked at, backspace takes out, space lets
//! the picture move, escape goes one step back.

use freshcoat_kit::{PictureID, SunLight};
use freshcoat_model::is_swapped;
use gpui::{Context, KeyDownEvent, Window};

use crate::{
    page::{Scene, StagePage},
    pointing::Look,
};

impl StagePage {
    pub(crate) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // While a name or a city is typed the keys are the field's.
        if !self.focus.is_focused(window) || event.keystroke.modifiers.modified() {
            return;
        }
        let Some(scene) = self.scene() else { return };
        let is_heard = match event.keystroke.key.as_str() {
            "left" => self.walk(-1, &scene, cx),
            "right" => self.walk(1, &scene, cx),
            "up" => self.walk_rows(-1, &scene, cx),
            "down" => self.walk_rows(1, &scene, cx),
            "enter" => self.show_looked_at(&scene, cx),
            "backspace" | "delete" => self.take_looked_at(&scene, cx),
            "escape" => self.step_back(window, cx),
            // Held down it would flicker between the two.
            "space" => event.is_held || self.see_it_move(cx),
            _ => return,
        };
        if is_heard {
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn walk(&mut self, by: i32, scene: &Scene, cx: &mut Context<Self>) -> bool {
        if scene.is_empty() || self.is_dragging() {
            return false;
        }
        if scene.is_sun() {
            let from = self.light.unwrap_or_else(|| crate::turn::turn(&scene.all, self.model.read(cx)).light) as i32;
            self.light = Some(SunLight::ALL[(from + by).rem_euclid(6) as usize]);
            (self.track.pointer, self.track.mouse, self.place) = (None, None, None);
            self.pointing.stop();
            self.point(None);
            return true;
        }
        let ids = &scene.all.pictures;
        let from = self.looked_at().cloned().or_else(|| self.on_stage(scene, cx).map(|slot| slot.picture));
        let from = from.and_then(|id| ids.iter().position(|other| *other == id)).unwrap_or(0) as i32;
        let id = ids[(from + by).clamp(0, ids.len() as i32 - 1) as usize].clone();
        self.tiles.reveal(&id);
        self.tiles.leave_mouse();
        self.pointing.stop();
        self.point(None);
        self.pinned = Some(id);
        true
    }

    /// A row up or down in the sheet.
    fn walk_rows(&mut self, by: i32, scene: &Scene, cx: &mut Context<Self>) -> bool {
        self.tiles.sheet.is_shown() && self.walk(by * scene.sheet.columns as i32, scene, cx)
    }

    /// The picture the keys are about: never one the mouse only passes.
    fn walked_to(&self) -> Option<&PictureID> {
        self.pinned.as_ref().or(self.pointed.as_ref())
    }

    /// Puts what the window shows on the desktop, and the collection goes on from there.
    fn show_looked_at(&mut self, scene: &Scene, cx: &mut Context<Self>) -> bool {
        if scene.is_empty() {
            return false;
        }
        let look =
            if scene.is_sun() { self.light.or(self.pointed_light).map(Look::Light) } else { self.walked_to().cloned().map(Look::Picture) };
        if let Some(look) = look {
            self.show_it(&look, cx);
        } else if !scene.is_running {
            let id = self.id.clone();
            self.model.update(cx, |model, cx| {
                let slot = model.slot_now(&scene.all);
                slot.is_some_and(|slot| model.show_now(&slot.picture, None, &id, None, cx))
            });
        }
        true
    }

    fn take_looked_at(&mut self, scene: &Scene, cx: &mut Context<Self>) -> bool {
        let collection = self.id.clone();
        if !self.chosen.is_empty() {
            self.take_chosen(cx);
            return true;
        }
        if let Some(light) = self.light.or(self.pointed_light) {
            if is_swapped(&scene.all, light) {
                self.model.update(cx, |model, cx| model.put_back(light, &collection, cx));
            }
            return true;
        }
        let Some(id) = self.walked_to().cloned() else { return false };
        // The one after it takes over, so several can go one after the other.
        let ids = &scene.all.pictures;
        let at = ids.iter().position(|other| *other == id).unwrap_or(0);
        self.pinned = ids.get(at + 1).or(at.checked_sub(1).and_then(|before| ids.get(before))).cloned();
        self.point(None);
        self.model.update(cx, |model, cx| model.take_out(&id, &collection, cx));
        true
    }

    /// What is held, what is open, what is chosen, what is looked at, the unfolded row, the library.
    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.cancel_hold(cx) || self.close_place(window, cx) || self.return_pointer() {
            return true;
        }
        if self.chosen.clear() || self.pinned.take().is_some() | self.light.take().is_some() {
            return true;
        }
        if self.tiles.sheet.is_shown() {
            self.unfold(false, cx);
            return true;
        }
        let is_open = self.library.open.is_shown();
        if is_open {
            self.open_library(false, cx);
        }
        is_open
    }
}
