//! A hand that holds something, also beyond the edges of what it took hold of and of the window.

use gpui::{
    App, Div, InteractiveElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Styled, Window, canvas, div,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    Down(Point<Pixels>),
    Move(Point<Pixels>),
    Up(Point<Pixels>),
}

/// As large as what it is put in. Its `Move`s and `Up` also come when it wasn't pressed: the scene knows what it holds.
pub fn grab(on: impl Fn(Grab, &mut Window, &mut App) + Clone + 'static) -> Div {
    let press = on.clone();
    let listen = canvas(
        |_, _, _| (),
        move |_, (), window, _| {
            let (moved, let_go) = (on.clone(), on.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() && event.pressed_button == Some(MouseButton::Left) {
                    moved(Grab::Move(event.position), window, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase.capture() && event.button == MouseButton::Left {
                    let_go(Grab::Up(event.position), window, cx);
                }
            });
        },
    );
    div().absolute().inset_0().child(listen.size_0()).on_mouse_down(MouseButton::Left, move |event, window, cx| {
        // The first click only brings the window to the front.
        if !event.first_mouse {
            press(Grab::Down(event.position), window, cx);
        }
    })
}
