//! The keys: first for what is chosen or large, then for the tools while they are on screen, then for the page.

use freshcoat_wall::Key;
use gpui::{Context, KeyDownEvent, Keystroke, Window};

use crate::HomePage;

/// An arrow scrolls so far.
const LINE: f64 = 90.0;

impl HomePage {
    pub(crate) fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A text field has them otherwise.
        if !self.focus.is_focused(window) {
            return;
        }
        if self.press(&event.keystroke, event.is_held, window, cx) {
            cx.stop_propagation();
        }
    }

    /// False: it means nothing here.
    fn press(&mut self, stroke: &Keystroke, is_held: bool, window: &Window, cx: &mut Context<Self>) -> bool {
        if let Some(key) = Key::of(stroke)
            && self.wall.update(cx, |wall, cx| wall.press(key, is_held, cx))
        {
            return true;
        }
        let with = stroke.modifiers;
        let (key, is_open) = (stroke.key.as_str(), self.has_tools());
        if key == "z" && with.platform && !with.shift && !with.alt && !with.control {
            let is_dice = is_open && self.tools.open == crate::Tool::Shuffle;
            let takes_back = is_dice && self.dice.read(cx).goes_back_first(self.model.read(cx));
            if takes_back && !is_held {
                self.take_back(cx);
            }
            return takes_back;
        }
        if with.modified() || self.wall.read(cx).is_look_open() {
            return false;
        }
        let page = f64::from(f32::from(window.viewport_size().height)) - 120.0;
        match key {
            "left" | "right" if is_open => {
                let next = self.tools.open.beside(if key == "left" { -1 } else { 1 });
                self.tools.aim.sleep();
                self.open_tool(next, cx);
            }
            "enter" if is_open => {
                if !is_held {
                    self.go_to(self.tools.open, cx);
                }
            }
            // Held down it goes on as soon as the last one is there.
            "space" if is_open => {
                if !(is_held && self.tools.shuffle.is_turning()) {
                    self.tools.aim.sleep();
                    self.another(cx);
                }
            }
            "down" => self.glide_by(LINE, cx),
            "up" => self.glide_by(-LINE, cx),
            "space" | "pagedown" => self.glide_by(page, cx),
            "pageup" => self.glide_by(-page, cx),
            "home" => self.glide_to(0.0, cx),
            "end" => self.glide_to(f64::MAX, cx),
            _ => return false,
        }
        true
    }

    fn glide_by(&mut self, by: f64, cx: &mut Context<Self>) {
        let from = self.goal.filter(|_| self.is_gliding).unwrap_or(self.scroll.y());
        self.glide_to(from + by, cx);
    }

    pub(crate) fn glide_to(&mut self, to: f64, cx: &mut Context<Self>) {
        let to = to.clamp(0.0, self.end.max(0.0));
        (self.goal, self.is_gliding) = (Some(to), true);
        self.scroll.go(to);
        cx.notify();
    }
}
