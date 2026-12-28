use std::panic::Location;

use gpui::{
    AnyElement, App, Bounds, ContentMask, Corners, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    Window, px,
};

/// Cuts its child to its own bounds with round corners, also while a part of it is scrolled out of the window: gpui's
/// `overflow_hidden` has square corners as soon as another edge cuts it.
pub fn clip(radius: f32, child: impl IntoElement) -> Clip {
    Clip { radius: px(radius), child: child.into_any_element() }
}

pub struct Clip {
    radius: Pixels,
    child: AnyElement,
}

/// How far a round corner stands back from the side, at that depth below its edge.
fn stands_back(radius: f32, depth: f32) -> f32 {
    let up = (radius - depth).clamp(0.0, radius);
    radius - (radius * radius - up * up).sqrt()
}

/// What is left of `own` inside `outer`. gpui knows round corners only at the corners of what is left, so a corner that is
/// partly cut off gets the radius that begins where the curve is at the cut. Of a slice thinner than the corner, as a fade
/// draws them, the ends give way instead.
pub(crate) fn mask(own: Bounds<Pixels>, radius: Pixels, outer: Bounds<Pixels>) -> ContentMask<Pixels> {
    let mut bounds = own.intersect(&outer);
    let radius = f32::from(radius.min(own.size.width / 2.0).min(own.size.height / 2.0)).max(0.0);
    let cut = |inner: Pixels, edge: Pixels| f32::from(inner - edge).abs();
    let (left, right) = (cut(bounds.left(), own.left()), cut(bounds.right(), own.right()));
    let (top, bottom) = (cut(bounds.top(), own.top()), cut(bounds.bottom(), own.bottom()));
    let (wide, tall) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    if bounds.is_empty() || radius == 0.0 {
        return ContentMask { bounds, corner_radii: Corners::default() };
    }
    if tall < radius {
        let back = stands_back(radius, top.min(bottom) + tall / 2.0);
        let (from, to) = (bounds.left().max(own.left() + px(back)), bounds.right().min(own.right() - px(back)));
        (bounds.origin.x, bounds.size.width) = (from, (to - from).max(px(0.0)));
        return ContentMask { bounds, corner_radii: Corners::default() };
    }
    if wide < radius {
        let back = stands_back(radius, left.min(right) + wide / 2.0);
        let (from, to) = (bounds.top().max(own.top() + px(back)), bounds.bottom().min(own.bottom() - px(back)));
        (bounds.origin.y, bounds.size.height) = (from, (to - from).max(px(0.0)));
        return ContentMask { bounds, corner_radii: Corners::default() };
    }
    let at = |one: f32, other: f32| px(if one > 0.0 && other > 0.0 { 0.0 } else { stands_back(radius, one.max(other)) });
    let corner_radii =
        Corners { top_left: at(top, left), top_right: at(top, right), bottom_right: at(bottom, right), bottom_left: at(bottom, left) };
    ContentMask { bounds, corner_radii: corner_radii.clamp_radii_for_quad_size(bounds.size) }
}

impl Element for Clip {
    type RequestLayoutState = ();
    type PrepaintState = ();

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
        (self.child.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let mask = mask(bounds, self.radius, window.content_mask().bounds);
        window.with_content_mask(Some(mask), |window| self.child.prepaint(window, cx));
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let mask = mask(bounds, self.radius, window.content_mask().bounds);
        window.with_content_mask(Some(mask), |window| self.child.paint(window, cx));
    }
}
