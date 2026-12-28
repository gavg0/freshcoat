//! Small things several parts of the page are made of.

use freshcoat_kit::Recipe;
use freshcoat_model::WallpaperModel;
use freshcoat_ui::{FADE, Follow, PLAY_SIGN_INSET, SNAPPY, play_sign};
use gpui::{App, Div, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, prelude::FluentBuilder, px};

/// The length of the video a picture shows. With something on top of it it is a drawing of the first frame and has none.
pub(crate) fn video_seconds(model: &WallpaperModel, recipe: &Recipe) -> Option<f32> {
    model.video_seconds(recipe).filter(|_| recipe.is_plain_photo())
}

/// In the corner of a picture that wide. A sliver has no room for it.
pub(crate) fn video_sign(seconds: Option<f32>, wide: f32) -> Option<Div> {
    let seconds = seconds.filter(|_| wide >= 20.0 + 2.0 * PLAY_SIGN_INSET)?;
    let sign = play_sign(seconds).bare(wide < 72.0);
    Some(div().absolute().top(px(PLAY_SIGN_INSET)).left(px(PLAY_SIGN_INSET)).child(sign))
}

/// One line that fades over into another one when `key` changes, while its room glides to the width of the new one. While
/// the key stays the same the words change at once: a clock that runs would flicker otherwise.
#[derive(IntoElement)]
pub struct Swap {
    id: ElementId,
    key: SharedString,
    text: SharedString,
}

pub fn swap(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Swap {
    let text = text.into();
    Swap { id: id.into(), key: text.clone(), text }
}

impl Swap {
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = key.into();
        self
    }
}

struct Said {
    key: SharedString,
    now: SharedString,
    before: SharedString,
    fade: Follow,
    room: Follow,
}

impl Said {
    fn new(key: SharedString, text: SharedString, wide: f32) -> Self {
        Self { key, now: text, before: SharedString::default(), fade: Follow::new(1.0, FADE), room: Follow::new(wide, SNAPPY) }
    }

    fn say(&mut self, key: SharedString, text: SharedString, wide: f32) {
        let last = std::mem::replace(&mut self.now, text);
        if self.key != key {
            (self.key, self.before) = (key, last);
            self.fade.snap(0.0);
            self.fade.to(1.0);
            self.room.to(wide);
        } else if self.room.is_moving() {
            self.room.to(wide);
        } else {
            self.room.snap(wide);
        }
    }
}

/// In the type of what it lies in, which is known while that is laid out.
fn width(words: &SharedString, window: &Window) -> f32 {
    let style = window.text_style();
    let size = style.font_size.to_pixels(window.rem_size());
    let line = window.text_system().layout_line(words, size, &[style.to_run(words.len())], None);
    f32::from(line.width).ceil() + 1.0
}

impl RenderOnce for Swap {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, key, text } = self;
        let wide = width(&text, window);
        let said = window.use_keyed_state(id, cx, |_, _| Said::new(key.clone(), text.clone(), wide));
        let (before, shown, room) = said.update(cx, |said, _| {
            said.say(key, text.clone(), wide);
            (said.before.clone(), said.fade.now(window), said.room.now(window))
        });
        div()
            .relative()
            .flex_none()
            .w(px(room.max(0.0)))
            .overflow_hidden()
            .whitespace_nowrap()
            .child(div().opacity(shown).child(text))
            .when(shown < 1.0, |el| el.child(div().absolute().top_0().left_0().opacity(1.0 - shown).child(before)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_sentence_begins_with_the_room_of_the_last_one() {
        let mut said = Said::new("a".into(), "add another to change every".into(), 200.0);
        said.say("b".into(), "a new picture every".into(), 140.0);
        assert_eq!((said.room.at(), said.room.target()), (200.0, 140.0));
        assert_eq!((said.before.as_ref(), said.fade.at()), ("add another to change every", 0.0));
    }

    #[test]
    fn a_clock_that_runs_neither_fades_nor_glides() {
        let mut said = Said::new("at".into(), "Noon, 11:11".into(), 80.0);
        said.say("at".into(), "Noon, 11:48".into(), 84.0);
        assert_eq!((said.room.at(), said.fade.at()), (84.0, 1.0));
    }
}
