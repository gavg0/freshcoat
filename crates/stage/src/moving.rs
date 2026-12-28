//! "See it move": the picture plays in the window as it does on the lock screen.

use freshcoat_model::{Route, tip_on};
use freshcoat_ui::{FADE, Follow, Icon, Presence, fg, icon, key_cap, motion::smoothstep, panel, sans, tipped, touch, wire};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{
    page::{Scene, StagePage},
    parts::swap,
};

const HEIGHT: f32 = 36.0;
/// Under the line that names the picture.
const OVER: f32 = 16.0;
/// The name is dark enough behind it for a picture that rests. While it moves something bright may come by.
const DEEPER: f32 = 0.5;

pub(crate) struct Moving {
    /// The picture in the window can move.
    can: Presence,
    plays: Follow,
}

impl Default for Moving {
    fn default() -> Self {
        Self { can: Presence::new(false, FADE), plays: Follow::new(0.0, FADE) }
    }
}

impl StagePage {
    pub(crate) fn can_move(&self, cx: &gpui::App) -> bool {
        let live = self.live.read(cx);
        live.problem().is_none() && live.recipe().is_some_and(|recipe| self.model.read(cx).movement(recipe).moves())
    }

    pub(crate) fn is_moving(&self, cx: &gpui::App) -> bool {
        self.live.read(cx).is_playing()
    }

    /// Starts it, or stops it. False when there is nothing to start.
    pub(crate) fn see_it_move(&mut self, cx: &mut Context<Self>) -> bool {
        if self.is_moving(cx) {
            self.stand_still(cx);
            return true;
        }
        if self.is_dragging() || self.scene().is_none_or(|scene| scene.is_empty()) || !self.can_move(cx) {
            return false;
        }
        self.live.update(cx, |live, cx| live.play(true, cx));
        self.model.update(cx, |model, cx| model.know_tip("stage/move", cx));
        true
    }

    pub(crate) fn stand_still(&mut self, cx: &mut Context<Self>) {
        if self.is_moving(cx) {
            self.live.update(cx, |live, cx| live.play(false, cx));
        }
    }

    /// It doesn't go on under another page.
    pub(crate) fn page_turned(&mut self, cx: &mut Context<Self>) {
        let is_here = matches!(self.navigator.read(cx).current(), Route::Collection(id) if *id == self.id);
        if !is_here {
            self.stand_still(cx);
        }
    }

    /// How dark it has to be behind the name.
    pub(crate) fn needs_scrim(&self, is_dark: bool, cx: &gpui::App) -> f32 {
        let rests = if is_dark { 0.0 } else { 1.0 };
        if self.is_moving(cx) { f32::max(rests, DEEPER) } else { rests }
    }

    /// Under the name's line, which ends at `line`. The library takes its place while it is open in a low window.
    pub(crate) fn move_button(&mut self, scene: &Scene, line: f32, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (can, plays) = (!scene.is_empty() && self.can_move(cx), self.is_moving(cx));
        self.moving.can.show(can);
        self.moving.plays.to(f32::from(plays));
        let (there, plays_now) = (self.moving.can.now(window).min(1.0), self.moving.plays.now(window));
        let room = scene.frame.top() - (line + OVER + HEIGHT);
        let there = there * smoothstep(4.0, 28.0, room);
        if there <= 0.0 {
            return None;
        }
        let (own, now) = touch("see-it-move", plays, false, window, cx);
        let ink = fg();
        let sign = div()
            .relative()
            .flex_none()
            .size(px(14.0))
            .child(div().absolute().inset_0().opacity(1.0 - plays_now).child(icon(Icon::PlayFill, 14.0).text_color(ink)))
            .child(div().absolute().inset(px(2.0)).rounded(px(2.5)).bg(ink).opacity(plays_now));
        let words = sans(14.0).line_height(px(18.0)).font_weight(FontWeight::MEDIUM).whitespace_nowrap();
        let inside = div()
            .h(px(HEIGHT))
            .pl(px(13.0))
            .pr(px(8.0))
            .flex()
            .items_center()
            .gap(px(9.0))
            .rounded(px(HEIGHT / 2.0))
            .bg(fg().opacity(0.09 * now.hover + 0.08 * now.press))
            .child(sign)
            .child(words.child(swap("move-words", if plays { "Stop" } else { "See it move" })))
            .child(key_cap("space"));
        let about = if self.model.read(cx).moves_on_lock_screen() {
            "This is how it moves on your lock screen"
        } else {
            "Your lock screen can do this: see Settings"
        };
        let el = div()
            .id("see-it-move")
            .flex_none()
            .occlude()
            .rounded(px(HEIGHT / 2.0))
            .child(panel().radius(HEIGHT / 2.0).child(inside))
            .on_click(cx.listener(|own, _, _, cx| {
                own.see_it_move(cx);
                cx.notify();
            }));
        let el = tipped(wire(el, &own, false), about);
        let is_told = can && there > 0.9 && self.is_calm(scene);
        let el = tip_on("stage/move", (&self.model, &self.navigator), el).shown(is_told);
        Some(div().absolute().left(px(scene.frame.left())).top(px(line + OVER)).opacity(there).child(el).into_any_element())
    }
}

#[cfg(test)]
#[path = "tests/moving.rs"]
mod tests;
