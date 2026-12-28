//! A rectangle drawn over the wall chooses what it touches. At the edges of the window the page goes on under it, and under
//! whatever is dragged.

use freshcoat_kit::Rect;
use freshcoat_ui::{FADE, Follow, fg};
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Styled, Window, canvas, div, px,
};

use crate::{
    parts::{Scroll, pt},
    selection::PictureSelection,
    wall::Wall,
};

pub struct Choosing {
    drawing: Option<Drawing>,
    /// The rectangle and how much of it there is, also when the hand has let go.
    drawn: (Rect, Follow),
    /// Something is dragged and was away from the edges since. What is picked up at an edge doesn't set the page off.
    may_pull: bool,
}

impl Default for Choosing {
    fn default() -> Self {
        Self { drawing: None, drawn: (Rect::default(), Follow::new(0.0, FADE)), may_pull: false }
    }
}

/// How far the page goes in a frame while the hand is `at` in a window this high.
pub(crate) fn pull(at: f64, height: f64) -> f64 {
    const EDGE: f64 = 48.0;
    let (above, below) = (76.0 + EDGE - at, at - (height - EDGE));
    let speed = if above > 0.0 { -above } else { below.max(0.0) } * 0.22;
    speed.clamp(-16.0, 16.0)
}

fn go_on(scroll: &mut Scroll, by: f64, end: f64, window: &Window) -> f64 {
    let y = scroll.y();
    let next = (y + by).clamp(0.0, end.max(0.0));
    if next != y {
        scroll.stop();
        scroll.set(next);
        window.request_animation_frame();
    }
    next - y
}

struct Drawing {
    /// From the wall's corner, so it stays while the page goes on under it.
    from: (f64, f64),
    /// In the window.
    at: (f64, f64),
    before: PictureSelection,
    /// Adds to what was chosen before.
    with: bool,
    has_moved: bool,
}

fn spot(at: Point<Pixels>) -> (f64, f64) {
    (f32::from(at.x).into(), f32::from(at.y).into())
}

impl Wall {
    pub fn is_drawing(&self) -> bool {
        self.choosing.drawing.as_ref().is_some_and(|drawing| drawing.has_moved)
    }

    /// The left button went down beside everything that hangs.
    pub fn begin_drawing(&mut self, event: &MouseDownEvent) {
        let at = spot(event.position);
        let from = (at.0 - self.sight.at.0, at.1 - self.sight.at.1);
        let is_on = |place: &Rect| from.0 >= place.min_x() && from.0 <= place.max_x() && from.1 >= place.min_y() && from.1 <= place.max_y();
        if from.1 < 0.0 || self.memory.order().is_empty() || self.hung.pieces.iter().any(|(_, place)| is_on(place)) {
            return;
        }
        let keys = event.modifiers;
        let before = self.memory.selection.clone();
        self.choosing.drawing = Some(Drawing { from, at, before, with: keys.platform || keys.shift, has_moved: false });
    }

    fn draw_on(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            return self.end_drawing(cx);
        }
        let corner = self.sight.at;
        let Some(drawing) = &mut self.choosing.drawing else { return };
        drawing.at = spot(event.position);
        let (x, y) = (drawing.at.0 - corner.0 - drawing.from.0, drawing.at.1 - corner.1 - drawing.from.1);
        drawing.has_moved |= x.hypot(y) > 4.0;
        cx.notify();
    }

    fn end_drawing(&mut self, cx: &mut Context<Self>) {
        let Some(drawing) = self.choosing.drawing.take() else { return };
        if !drawing.has_moved && !drawing.with {
            self.memory.selection.clear();
        }
        self.choosing.drawn.1.to(0.0);
        cx.notify();
    }

    /// Before the page is laid out. `end` is how far it can be scrolled.
    pub fn scroll_at_edges(&mut self, scroll: &mut Scroll, end: f64, window: &Window, cx: &App) {
        let height = self.sight.window.height;
        let Some(drawing) = self.choosing.drawing.as_ref().filter(|drawing| drawing.has_moved) else {
            let by = pull(spot(window.mouse_position()).1, height);
            self.choosing.may_pull = cx.has_active_drag() && (self.choosing.may_pull || by == 0.0);
            if self.choosing.may_pull {
                go_on(scroll, by, end, window);
            }
            return;
        };
        let by = go_on(scroll, pull(drawing.at.1, height), end, window);
        let corner = (self.sight.at.0, self.sight.at.1 - by);
        let (x, y) = (drawing.at.0 - corner.0, drawing.at.1 - corner.1);
        let (left, right) = (x.min(drawing.from.0), x.max(drawing.from.0));
        let (over, under) = (y.min(drawing.from.1), y.max(drawing.from.1));
        let by = Rect::new(left, over, right - left, under - over);
        self.choosing.drawn.0 = by;
        self.choosing.drawn.1.to(1.0);
        self.memory.selection.draw(&drawing.before, self.hung.touched(&by), drawing.with);
    }

    /// The rectangle, to go beside the pieces.
    pub fn drawn(&mut self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        if self.choosing.drawing.is_some() {
            let wall = cx.weak_entity();
            // The whole window tells where the mouse is, also over the bar and the buttons.
            let ears = canvas(
                |_, _, _| (),
                move |_, (), window, _| {
                    let own = wall.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase.capture() {
                            own.update(cx, |own, cx| own.draw_on(event, cx)).ok();
                        }
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                        if phase.capture() && event.button == MouseButton::Left {
                            wall.update(cx, |own, cx| own.end_drawing(cx)).ok();
                        }
                    });
                },
            );
            parts.push(ears.absolute().size_0().into_any_element());
        }
        let (rect, shown) = (self.choosing.drawn.0, self.choosing.drawn.1.now(window));
        if shown > 0.0 {
            let sheet = div().id("drawn").absolute().left(pt(rect.x)).top(pt(rect.y)).w(pt(rect.width)).h(pt(rect.height));
            let sheet = sheet.rounded(px(6.0)).border_1().border_color(fg().opacity(0.7)).bg(fg().opacity(0.1)).opacity(shown);
            parts.push(sheet.into_any_element());
        }
        parts
    }
}
