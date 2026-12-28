use std::rc::Rc;

use freshcoat_ui::Phase;
use gpui::{
    App, Bounds, ElementId, InteractiveElement, IntoElement, Modifiers, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Point, Refineable, RenderOnce, StyleRefinement, Styled, Window, canvas, div,
};

/// Hears the mouse wherever it goes. The page asks itself whether something is held.
pub fn watch(
    moved: impl Fn(Point<Pixels>, Modifiers, &mut Window, &mut App) + 'static,
    let_go: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, (), window, _| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.bubble() {
                    moved(event.position, event.modifiers, window, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase.bubble() && event.button == MouseButton::Left {
                    let_go(window, cx);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

type OnPull = Rc<dyn Fn((f32, f32), Phase, &mut Window, &mut App)>;

/// A place to press and pull in: says where the mouse is, in shares of it.
#[derive(IntoElement)]
pub struct Pad {
    id: ElementId,
    inset: f32,
    on_pull: OnPull,
    style: StyleRefinement,
    children: Vec<gpui::AnyElement>,
}

/// `inset`: how many points at the left and right end don't count.
pub fn pad(id: impl Into<ElementId>, inset: f32, on_pull: impl Fn((f32, f32), Phase, &mut Window, &mut App) + 'static) -> Pad {
    Pad { id: id.into(), inset, on_pull: Rc::new(on_pull), style: StyleRefinement::default(), children: Vec::new() }
}

impl Styled for Pad {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Pad {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        self.children.extend(elements);
    }
}

#[derive(Default)]
struct Pulled {
    bounds: Bounds<Pixels>,
    is_held: bool,
    last: (f32, f32),
}

impl RenderOnce for Pad {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| Pulled::default());
        let inset = self.inset;
        let share = {
            let state = state.clone();
            Rc::new(move |at: Point<Pixels>, cx: &mut App| {
                state.update(cx, |own, _| {
                    let at = at - own.bounds.origin;
                    let (width, height) = (f32::from(own.bounds.size.width) - 2.0 * inset, f32::from(own.bounds.size.height));
                    own.last =
                        (((f32::from(at.x) - inset) / width.max(1.0)).clamp(0.0, 1.0), (f32::from(at.y) / height.max(1.0)).clamp(0.0, 1.0));
                    own.last
                })
            })
        };
        let (moved, done) = (self.on_pull.clone(), self.on_pull.clone());
        let (on_move, on_up, probe) = (state.clone(), state.clone(), state.clone());
        let to = share.clone();
        let hand = watch(
            move |at, _, window, cx| {
                if on_move.read(cx).is_held {
                    let at = to(at, cx);
                    moved(at, Phase::Changing, window, cx);
                }
            },
            move |window, cx| {
                if on_up.update(cx, |own, _| std::mem::take(&mut own.is_held)) {
                    let last = on_up.read(cx).last;
                    done(last, Phase::Done, window, cx);
                }
            },
        );
        let pressed = self.on_pull;
        let mut el = div()
            .id(self.id)
            .relative()
            .child(canvas(move |bounds, _, cx| probe.update(cx, |own, _| own.bounds = bounds), |_, _, _, _| ()).absolute().inset_0())
            .children(self.children)
            .child(hand)
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                state.update(cx, |own, _| own.is_held = true);
                let at = share(event.position, cx);
                pressed(at, Phase::Changing, window, cx);
                cx.stop_propagation();
            });
        el.style().refine(&self.style);
        el
    }
}
