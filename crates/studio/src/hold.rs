//! Escape while the mouse holds something: it goes back to where it was, as if it had never been taken.

use freshcoat_kit::{PhotoBase, Rect, TextBlock};
use freshcoat_ui::{FADE, Follow};
use gpui::{
    App, Context, IntoElement, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, Styled,
    WeakEntity, Window, canvas, point, px,
};

use crate::{
    editor::{Hand, StudioEditor},
    hand::{Held, What},
    page::StudioPage,
    text_geometry::Guides,
};

/// Where the words' box and the photo's frame were let go, while they glide home.
pub struct Back {
    words: Option<TextBlock>,
    photo: Option<PhotoBase>,
    left: Follow,
}

impl StudioPage {
    /// Knows whether the mouse is down anywhere on the page, also on a slider that keeps that to itself.
    pub(crate) fn watch_press(page: WeakEntity<Self>) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let set = move |is_down: bool, cx: &mut App| {
                    page.update(cx, |own, cx| own.pressed = is_down.then(|| own.pressed.unwrap_or_else(|| own.editor.read(cx).runs())))
                        .ok();
                };
                let (down, moved) = (set.clone(), set.clone());
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        down(true, cx);
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        set(false, cx);
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() && event.pressed_button.is_none() {
                        moved(false, cx);
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// Before anybody else on the page hears the key.
    pub(crate) fn hear_escape(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.key == "escape" && !key.modifiers.modified() && self.take_back(window, cx) {
            cx.stop_propagation();
        }
    }

    /// False when the mouse holds nothing.
    fn take_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(since) = self.pressed.take() else { return false };
        let held = self.held.take();
        let editor = self.editor.read(cx);
        let (words, photo) = (editor.text().cloned(), editor.recipe().photo().cloned());
        if self.editor.act(cx, |editor| editor.let_go(since)) {
            let mut left = Follow::new(1.0, FADE);
            left.to(0.0);
            self.back = Some(Back { words, photo, left });
        }
        if let Some(Held { what: What::Row { .. }, was: (selection, tray), is_on: true, .. }) = held {
            self.back = None;
            self.select(selection, cx);
            self.show_tray(tray, cx);
        }
        self.stage.guides = Guides::default();
        cx.notify();
        let editor = self.editor.clone();
        window.defer(cx, move |window, cx| {
            // Whatever holds on to the mouse hears that it is up, away from everything, so nothing takes it for a click.
            let (at, modifiers) = (window.mouse_position(), Modifiers::default());
            let away = point(px(-9999.0), px(-9999.0));
            let up = MouseUpEvent { button: MouseButton::Left, position: away, modifiers, click_count: 1 };
            window.dispatch_event(PlatformInput::MouseUp(up), cx);
            window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: None, modifiers }), cx);
            editor.act(cx, StudioEditor::hear);
        });
        true
    }

    /// Once a frame.
    pub(crate) fn glide_back(&mut self, window: &Window) {
        if self.back.as_mut().is_some_and(|back| back.left.now(window) == 0.0) {
            self.back = None;
        }
    }

    /// Where the words' box is drawn when it belongs at `frame`.
    pub(crate) fn words_on_the_way(&self, frame: Rect, of: impl Fn(&TextBlock) -> Rect) -> Rect {
        let Some((back, from)) = self.back.as_ref().and_then(|back| Some((back, of(back.words.as_ref()?)))) else { return frame };
        let left = f64::from(back.left.at());
        let part = |to: f64, from: f64| to + (from - to) * left;
        Rect::new(part(frame.x, from.x), part(frame.y, from.y), part(frame.width, from.width), part(frame.height, from.height))
    }

    /// The same for the part of the photo that every display shows.
    pub(crate) fn photo_on_the_way(&self, photo: &PhotoBase) -> PhotoBase {
        let Some((back, from)) = self.back.as_ref().and_then(|back| Some((back, back.photo.as_ref()?))) else { return photo.clone() };
        let part = |to: f32, from: f32| to + (from - to) * back.left.at();
        PhotoBase {
            focus_x: part(photo.focus_x, from.focus_x),
            focus_y: part(photo.focus_y, from.focus_y),
            zoom: part(photo.zoom, from.zoom),
            ..photo.clone()
        }
    }
}

#[cfg(test)]
mod tests;
