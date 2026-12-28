//! A row that scrolls with the trackpad and by pulling it. A pull that starts upwards can pick something up instead.

use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

use freshcoat_ui::{Follow, Motion, SNAPPY, fade::fade};
use gpui::{
    AnyElement, App, Axis, Div, HitboxBehavior, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Overflow,
    ParentElement, Pixels, Point, ScrollDelta, ScrollEvent, Styled, Window, canvas, div, px,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PickUp {
    /// In the window's coordinates.
    Moved {
        from: Point<Pixels>,
        to: Point<Pixels>,
    },
    Dropped,
}

/// Returns false when there is nothing to pick up at that point.
pub type OnPickUp = Rc<dyn Fn(PickUp, &mut Window, &mut App) -> bool>;

const SLACK: f32 = 6.0;
/// How many seconds of its speed a throw goes on, as SwiftUI predicts it.
const AHEAD: f32 = 0.25;
const THROW: Motion = Motion::EaseOut(0.4);

#[derive(Clone, Copy, PartialEq)]
enum Pull {
    Scrolling { from: f32 },
    Carrying,
}

struct State {
    offset: Follow,
    furthest: f32,
    press: Option<Point<Pixels>>,
    pull: Option<Pull>,
    trail: VecDeque<(Instant, f32)>,
}

/// Where a strip is. Keep one in the page's state.
#[derive(Clone)]
pub struct Strip(Rc<RefCell<State>>);

impl Default for Strip {
    fn default() -> Self {
        let state = State { offset: Follow::new(0.0, SNAPPY), furthest: 0.0, press: None, pull: None, trail: VecDeque::new() };
        Self(Rc::new(RefCell::new(state)))
    }
}

/// The left edge and the width of everything in a strip.
pub fn row(widths: impl IntoIterator<Item = f32>, start: f32, gap: f32) -> Vec<(f32, f32)> {
    widths
        .into_iter()
        .scan(start, |at, width| {
            let left = *at;
            *at += width + gap;
            Some((left, width))
        })
        .collect()
}

/// The offset that puts something in the middle of the room, as far as the strip goes.
pub fn centered((left, width): (f32, f32), room: f32, content: f32) -> f32 {
    (left + width / 2.0 - room / 2.0).clamp(0.0, (content - room).max(0.0))
}

impl Strip {
    pub fn offset(&self) -> f32 {
        self.0.borrow().offset.at()
    }

    /// Springs to an offset, or is there at once.
    pub fn go(&self, to: f32, at_once: bool) {
        let offset = &mut self.0.borrow_mut().offset;
        if at_once { offset.snap(to) } else { offset.to_with(to, SNAPPY) }
    }

    fn pulled(&self, event: &MouseMoveEvent, pick: Option<&OnPickUp>, window: &mut Window, cx: &mut App) -> bool {
        let Some(from) = self.0.borrow().press else { return false };
        let way = event.position - from;
        let (dx, dy) = (f32::from(way.x), f32::from(way.y));
        let carry =
            |window: &mut Window, cx: &mut App| pick.is_some_and(|pick| pick(PickUp::Moved { from, to: event.position }, window, cx));
        let pull = self.0.borrow().pull;
        let pull = match pull {
            Some(pull) => pull,
            None if dx.hypot(dy) < SLACK => return false,
            None if -dy > dx.abs() && carry(window, cx) => Pull::Carrying,
            None => Pull::Scrolling { from: self.offset() },
        };
        if pull == Pull::Carrying {
            carry(window, cx);
        }
        let mut state = self.0.borrow_mut();
        state.pull = Some(pull);
        if let Pull::Scrolling { from } = pull {
            let at = (from - dx).clamp(0.0, state.furthest);
            state.offset.snap(at);
            state.trail.push_back((Instant::now(), from - dx));
            if state.trail.len() > 24 {
                state.trail.pop_front();
            }
        }
        true
    }

    fn let_go(&self, pick: Option<&OnPickUp>, window: &mut Window, cx: &mut App) -> bool {
        let pull = {
            let mut state = self.0.borrow_mut();
            state.press = None;
            state.pull.take()
        };
        match pull {
            None => return false,
            Some(Pull::Carrying) => _ = pick.is_some_and(|pick| pick(PickUp::Dropped, window, cx)),
            Some(Pull::Scrolling { .. }) => {
                let mut state = self.0.borrow_mut();
                let to = (state.offset.at() + speed(&state.trail, Instant::now()) * AHEAD).clamp(0.0, state.furthest);
                state.offset.to_with(to, THROW);
            }
        }
        true
    }

    fn wheel(&self, delta: ScrollDelta) {
        let delta = delta.pixel_delta(px(40.0));
        let (x, y) = (f32::from(delta.x), f32::from(delta.y));
        let mut state = self.0.borrow_mut();
        let at = (state.offset.at() - if x.abs() >= y.abs() { x } else { y }).clamp(0.0, state.furthest);
        state.offset.snap(at);
    }

    /// `places` are those of the things in it, `content` is how long all of it is. `item` draws one of those that can be
    /// seen, without side effects: near an edge it is drawn several times. `around` dresses each once, for how it comes in.
    #[allow(clippy::too_many_arguments)]
    pub fn view(
        &self,
        (room, height): (f32, f32),
        content: f32,
        places: &[(f32, f32)],
        item: Rc<dyn Fn(usize) -> AnyElement>,
        around: impl Fn(usize, Div) -> Div,
        pick: Option<OnPickUp>,
        window: &mut Window,
    ) -> Div {
        let furthest = (content - room).max(0.0);
        let offset = {
            let mut state = self.0.borrow_mut();
            state.furthest = furthest;
            if state.offset.target() > furthest {
                state.offset.snap(furthest);
            }
            state.offset.now(window)
        };
        let near = |(left, width): (f32, f32)| left - offset + width > -60.0 && left - offset < room + 60.0;
        let beyond = [offset.max(0.0), (furthest - offset).max(0.0)];
        let shown = places.iter().enumerate().filter(|(_, place)| near(**place)).map(|(i, (left, width))| {
            let item = item.clone();
            let el = div().absolute().left(px(left - offset)).top_0().w(px(*width)).h(px(height));
            around(i, el.child(fade(Axis::Horizontal, beyond, move || item(i))))
        });
        let mut el = div().relative().flex_none().w(px(room)).h(px(height)).children(shown.collect::<Vec<_>>()).child(self.hand(pick));
        // Across the row nothing is cut: a ring reaches out of it.
        el.style().overflow.x = Some(Overflow::Hidden);
        el
    }

    fn hand(&self, pick: Option<OnPickUp>) -> impl IntoElement + use<> {
        let (own, strip) = (self.clone(), self.clone());
        canvas(
            move |bounds, window, _| {
                // While it is pulled nothing in it is under the mouse, so letting go clicks nothing.
                let is_pulled = own.0.borrow().pull.is_some();
                window.insert_hitbox(bounds, if is_pulled { HitboxBehavior::BlockMouse } else { HitboxBehavior::Normal })
            },
            move |_, hitbox, window, _| {
                let view = window.current_view();
                window.on_mouse_event({
                    let (strip, hitbox) = (strip.clone(), hitbox.clone());
                    move |event: &MouseDownEvent, phase, window, _| {
                        if phase.capture() && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                            let mut state = strip.0.borrow_mut();
                            let at = state.offset.at();
                            state.offset.snap(at);
                            (state.press, state.pull) = (Some(event.position), None);
                            state.trail.clear();
                        }
                    }
                });
                window.on_mouse_event({
                    let (strip, pick) = (strip.clone(), pick.clone());
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase.capture() && strip.pulled(event, pick.as_ref(), window, cx) {
                            cx.notify(view);
                        }
                    }
                });
                window.on_mouse_event({
                    let strip = strip.clone();
                    move |event: &MouseUpEvent, phase, window, cx| {
                        if phase.capture() && event.button == MouseButton::Left && strip.let_go(pick.as_ref(), window, cx) {
                            cx.notify(view);
                        }
                    }
                });
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase.bubble() && hitbox.should_handle_scroll(window) {
                        strip.wheel(event.delta);
                        cx.notify(view);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

/// Points a second over the last tenth of one.
fn speed(trail: &VecDeque<(Instant, f32)>, now: Instant) -> f32 {
    let Some((then, from)) = trail.iter().find(|(then, _)| now.duration_since(*then) < Duration::from_millis(100)) else { return 0.0 };
    let Some((_, to)) = trail.back() else { return 0.0 };
    (to - from) / now.duration_since(*then).as_secs_f32().max(0.008)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_has_gaps_between_and_none_at_the_end() {
        assert_eq!(row([100.0, 50.0, 80.0], 48.0, 24.0), [(48.0, 100.0), (172.0, 50.0), (246.0, 80.0)]);
        assert!(row([], 48.0, 24.0).is_empty());
    }

    #[test]
    fn the_chosen_one_is_in_the_middle_as_far_as_the_strip_goes() {
        let content = 24.0 * 100.0;
        assert_eq!(centered((1000.0, 100.0), 1000.0, content), 550.0);
        assert_eq!(centered((0.0, 100.0), 1000.0, content), 0.0);
        assert_eq!(centered((2300.0, 100.0), 1000.0, content), 1400.0);
        assert_eq!(centered((300.0, 100.0), 1000.0, 500.0), 0.0);
    }

    #[test]
    fn a_throw_counts_the_last_tenth_of_a_second() {
        let now = Instant::now();
        let ago = |ms: u64| now - Duration::from_millis(ms);
        let trail: VecDeque<_> = [(ago(400), 0.0), (ago(50), 100.0), (ago(0), 150.0)].into();
        assert!((speed(&trail, now) - 1000.0).abs() < 1.0);
        assert_eq!(speed(&[(ago(300), 0.0), (ago(200), 90.0)].into(), now), 0.0);
    }
}
