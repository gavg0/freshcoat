//! Edges that fade where a list goes on. gpui has no masks, and there is a picture behind everything, so no colour could be
//! laid over an edge either: what lies near one is drawn in strips, each a little fainter than the one before.

use std::panic::Location;

use gpui::{
    Along, AnyElement, App, AvailableSpace, Axis, Bounds, ContentMask, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, ParentElement, Pixels, Styled, Window, div, point, px, size,
};

/// How far from the edge it begins.
pub const REACH: f32 = 36.0;
const STEP: f32 = 2.0;
/// With this much beyond an edge it fades all the way: words cut in half look wrong however little is missing.
pub(crate) const ENOUGH: f32 = 6.0;

/// One thing of a list that scrolls along `axis`. `beyond`: how much of the list lies before its first and after its last
/// edge. The edges are those of what clips it. `build` makes it anew for every strip, so it has no side effects.
pub fn fade<E: IntoElement>(axis: Axis, beyond: [f32; 2], build: impl Fn() -> E + 'static) -> Fade {
    Fade { axis, beyond, round: 0.0, full: build().into_any_element(), build: Box::new(move || build().into_any_element()) }
}

pub struct Fade {
    axis: Axis,
    beyond: [f32; 2],
    round: f32,
    build: Box<dyn Fn() -> AnyElement>,
    full: AnyElement,
}

impl Fade {
    /// It is cut with `clip` and corners of that radius. They are drawn pixel by pixel then: of a strip only the ends can
    /// give way.
    pub fn round(mut self, radius: f32) -> Self {
        self.round = radius;
        self
    }
}

/// How much of a list is seen so far from its two edges.
pub(crate) fn faded(from: [f32; 2], beyond: [f32; 2]) -> f32 {
    let much = |from: f32, beyond: f32| 1.0 - (beyond / ENOUGH).clamp(0.0, 1.0) * (1.0 - (from / REACH).clamp(0.0, 1.0));
    much(from[0], beyond[0]) * much(from[1], beyond[1])
}

/// Where a thing from `from` to `to` is cut, and how much is seen of each part: nothing if it doesn't touch a fading edge.
pub(crate) fn strips([from, to]: [f32; 2], round: f32, seen: [f32; 2], beyond: [f32; 2], scale: f32) -> Vec<(f32, f32, f32)> {
    let near = |edge: bool, beyond: f32| edge && beyond > 0.5;
    if to <= seen[0] || from >= seen[1] || !(near(from < seen[0] + REACH, beyond[0]) || near(to > seen[1] - REACH, beyond[1])) {
        return Vec::new();
    }
    // On whole pixels, else two strips share one.
    let whole = |at: f32| (at * scale).round() / scale;
    let (mut at, last) = (whole(from.max(seen[0])), whole(to.min(seen[1])));
    let mut strips: Vec<(f32, f32, f32)> = Vec::new();
    while at < last {
        let is_round = |at: f32| at < from + round || at > to - round;
        let step = if is_round(at) || is_round(at + STEP) { 1.0 / scale } else { STEP };
        let end = (at + step).min(last);
        let much = faded([(at + end) / 2.0 - seen[0], seen[1] - (at + end) / 2.0], beyond);
        match strips.last_mut() {
            Some(before) if (before.2 - much).abs() < 0.004 && step == STEP => before.1 = end,
            _ => strips.push((at, end, much)),
        }
        at = end;
    }
    strips
}

impl Element for Fade {
    type RequestLayoutState = ();
    type PrepaintState = Vec<(ContentMask<Pixels>, AnyElement)>;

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
    ) -> Self::PrepaintState {
        let seen = window.content_mask().bounds;
        let along = |at: gpui::Point<Pixels>| f32::from(at.along(self.axis));
        let edges = [along(seen.origin), along(seen.bottom_right())];
        let strips = strips([along(bounds.origin), along(bounds.bottom_right())], self.round, edges, self.beyond, window.scale_factor());
        if strips.is_empty() {
            self.full.prepaint(window, cx);
            return Vec::new();
        }
        let room = bounds.size.map(AvailableSpace::Definite);
        let mut drawn = Vec::with_capacity(strips.len());
        for (from, to, much) in strips {
            let mut strip = div().size_full().opacity(much).child((self.build)()).into_any_element();
            strip.layout_as_root(room, window, cx);
            strip.prepaint_at(bounds.origin, window, cx);
            // Across the axis nothing is cut: a ring or a shadow may reach out of the thing.
            let place = match self.axis {
                Axis::Horizontal => Bounds::new(point(px(from), seen.top()), size(px(to - from), seen.size.height)),
                Axis::Vertical => Bounds::new(point(seen.left(), px(from)), size(seen.size.width, px(to - from))),
            };
            drawn.push((ContentMask::new(place), strip));
        }
        drawn
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        strips: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if strips.is_empty() {
            return self.full.paint(window, cx);
        }
        for (mask, strip) in strips {
            window.with_content_mask(Some(*mask), |window| strip.paint(window, cx));
        }
    }
}
