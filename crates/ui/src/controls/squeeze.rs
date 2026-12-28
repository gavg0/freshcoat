use std::panic::Location;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Rems,
    Window, point, rems,
};

/// Points as rems, for what is drawn inside a `Squeeze`.
pub fn r(points: f32) -> Rems {
    rems(points / 16.0)
}

/// Draws its child at `scale` about the middle, in the room it takes at full size, so nothing around it moves. gpui can't
/// scale what it draws: the child gives all its sizes in rems and is laid out with smaller ones.
pub struct Squeeze {
    scale: f32,
    build: Box<dyn Fn() -> AnyElement>,
    full: AnyElement,
}

pub fn squeeze<E: IntoElement>(scale: f32, build: impl Fn() -> E + 'static) -> Squeeze {
    Squeeze { scale, full: build().into_any_element(), build: Box::new(move || build().into_any_element()) }
}

impl Element for Squeeze {
    type RequestLayoutState = ();
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.full.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        if (self.scale - 1.0).abs() < 0.002 {
            self.full.prepaint(window, cx);
            return None;
        }
        let mut other = (self.build)();
        let size = bounds.size.map(|side| side * self.scale);
        window.with_rem_size(Some(window.rem_size() * self.scale), |window| {
            other.layout_as_root(size.map(AvailableSpace::Definite), window, cx);
            let inset = point((bounds.size.width - size.width) / 2.0, (bounds.size.height - size.height) / 2.0);
            other.prepaint_at(bounds.origin + inset, window, cx);
        });
        Some(other)
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        other: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        match other {
            Some(other) => window.with_rem_size(Some(window.rem_size() * self.scale), |window| other.paint(window, cx)),
            None => self.full.paint(window, cx),
        }
    }
}
