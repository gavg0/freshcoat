use gpui::{App, IntoElement, ParentElement, RenderOnce, Styled, Window, div, prelude::FluentBuilder};

use super::r;
use crate::{
    icons::{Icon, icon},
    theme::{MONO, fg, ground},
};

/// Lies in a corner of a picture that came from a video: it moves, and this long.
#[derive(IntoElement)]
pub struct PlaySign {
    seconds: f32,
    is_bare: bool,
}

/// How far it stays from the corner of its picture.
pub const PLAY_SIGN_INSET: f32 = 8.0;

pub fn play_sign(seconds: f32) -> PlaySign {
    PlaySign { seconds, is_bare: false }
}

impl PlaySign {
    /// Without the length, where a picture is too narrow for it.
    pub fn bare(mut self, is_bare: bool) -> Self {
        self.is_bare = is_bare;
        self
    }
}

impl RenderOnce for PlaySign {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(r(4.0))
            .h(r(20.0))
            .map(|el| if self.is_bare { el.w(r(20.0)) } else { el.pl(r(6.0)).pr(r(7.0)) })
            .rounded(r(10.0))
            .bg(ground().opacity(0.66))
            .child(icon(Icon::PlayFill, 10.0).text_color(fg()))
            .when(!self.is_bare, |el| {
                let words = div().font_family(MONO).text_size(r(11.0)).line_height(r(20.0)).whitespace_nowrap().text_color(fg());
                el.child(words.child(length(self.seconds)))
            })
    }
}

/// "0:12". A video shorter than a second still has one.
fn length(seconds: f32) -> String {
    let seconds = seconds.round().max(1.0) as u32;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_reads_like_a_clock() {
        let said = [0.0, 0.4, 7.5, 12.3, 59.7, 60.0, 754.0].map(length);
        assert_eq!(said, ["0:01", "0:01", "0:08", "0:12", "1:00", "1:00", "12:34"]);
        assert_eq!(length(f32::NAN), "0:01");
    }
}
