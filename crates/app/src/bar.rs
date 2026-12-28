//! The bar with the traffic lights. gpui has given up the title bar to this window, so moving the window by it and a
//! double-click on it are done here.

use freshcoat_ui::{Touch, lab, look};
use gpui::{
    App, Context, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Styled, Subscription, Window,
    canvas, px,
};

use crate::root::Root;

/// So far a click may slip without moving the window.
const SLACK: f32 = 3.0;

#[derive(Default)]
pub struct Bar {
    grip: Option<Grip>,
    /// The last click was on the bar itself too.
    clicked: bool,
}

/// The mouse is down on the bar, where there is nothing else to press.
#[derive(Clone, Copy)]
struct Grip {
    at: Point<Pixels>,
    is_second: bool,
}

#[derive(Debug, PartialEq)]
enum Did {
    Nothing,
    Drag,
    DoubleClick,
}

impl Bar {
    /// Hears when a control takes a press, and lets go of the bar.
    pub fn listen(cx: &mut Context<Root>) -> Subscription {
        let root = cx.weak_entity();
        cx.observe_new(move |_: &mut Touch, _, cx| {
            let root = root.clone();
            cx.observe_self(move |own, cx| {
                if own.is_down() {
                    root.update(cx, |root, _| _ = root.bar.let_go()).ok();
                }
            })
            .detach();
        })
    }

    /// Lies under everything else. The root's own mouse listeners would never be called: the pages cover it.
    pub fn watch(cx: &mut Context<Root>) -> impl IntoElement + use<> {
        let root = cx.weak_entity();
        let tell = move |cx: &mut App, f: &dyn Fn(&mut Self) -> Did| root.update(cx, |root, _| f(&mut root.bar)).unwrap_or(Did::Nothing);
        let (down, moved, up) = (tell.clone(), tell.clone(), tell);
        let paint = move |_, (), window: &mut Window, _: &mut App| {
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let on_bar = event.button == MouseButton::Left && event.position.y < px(look::BAR) && !window.is_fullscreen();
                // The first in the tree hears of it last, so whatever took the press for itself has stopped it by then.
                down(cx, &|bar| if phase.capture() || !on_bar { bar.let_go() } else { bar.press(event.position, event.click_count) });
            });
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    act(&moved(cx, &|bar| bar.pull(event.position, event.dragging())), window);
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase.capture() {
                    act(&up(cx, &Self::release), window);
                }
            });
        };
        canvas(|_, _, _| (), paint).absolute().size_0()
    }

    fn press(&mut self, at: Point<Pixels>, clicks: usize) -> Did {
        self.grip = Some(Grip { at, is_second: clicks == 2 && self.clicked });
        Did::Nothing
    }

    fn let_go(&mut self) -> Did {
        self.grip = None;
        Did::Nothing
    }

    fn pull(&mut self, to: Point<Pixels>, is_down: bool) -> Did {
        let Some(grip) = self.grip else { return Did::Nothing };
        if is_down && (to - grip.at).magnitude() <= f64::from(SLACK) {
            return Did::Nothing;
        }
        self.grip = None;
        if is_down { Did::Drag } else { Did::Nothing }
    }

    fn release(&mut self) -> Did {
        let grip = self.grip.take();
        self.clicked = grip.is_some();
        if grip.is_some_and(|grip| grip.is_second) { Did::DoubleClick } else { Did::Nothing }
    }
}

fn act(did: &Did, window: &Window) {
    match did {
        Did::Nothing => {}
        // The lab's window lies still behind everything else.
        _ if lab::is_driven() => println!("title bar: {did:?}"),
        Did::Drag => window.start_window_move(),
        Did::DoubleClick => window.titlebar_double_click(),
    }
}

#[cfg(test)]
mod tests {
    use gpui::point;

    use super::*;

    fn at(x: f32) -> Point<Pixels> {
        point(px(x), px(20.0))
    }

    #[test]
    fn a_double_click_needs_both_clicks_on_the_bar() {
        let mut bar = Bar::default();
        bar.press(at(500.0), 1);
        assert_eq!(bar.release(), Did::Nothing);
        bar.press(at(500.0), 2);
        assert_eq!(bar.release(), Did::DoubleClick);

        // The first one was on a button that went away under it.
        bar.press(at(500.0), 1);
        bar.let_go();
        assert_eq!(bar.release(), Did::Nothing);
        bar.press(at(500.0), 2);
        assert_eq!(bar.release(), Did::Nothing);
    }

    #[test]
    fn only_a_pull_on_the_bar_itself_moves_the_window() {
        let mut bar = Bar::default();
        bar.press(at(500.0), 1);
        assert_eq!(bar.pull(at(502.0), true), Did::Nothing);
        assert_eq!(bar.pull(at(506.0), true), Did::Drag);
        assert_eq!(bar.pull(at(520.0), true), Did::Nothing);

        bar.press(at(500.0), 1);
        bar.let_go();
        assert_eq!(bar.pull(at(520.0), true), Did::Nothing);
    }
}
