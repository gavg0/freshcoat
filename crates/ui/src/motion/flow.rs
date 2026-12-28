//! Changes of the layout that move instead of jumping.

use std::{cell::Cell, panic::Location};

use gpui::{
    AnyElement, App, Bounds, ContentMask, Display, Element, ElementId, FlexDirection, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Overflow, ParentElement, Pixels, Point, Position, Style, Styled, Window, div, point, px, size,
};

use super::{Follow, Motion, SNAPPY};

thread_local! {
    /// Where the row or list lies in which things glide.
    static ROOM: Cell<Option<Point<Pixels>>> = const { Cell::new(None) };
}

/// Glides to its new place when the layout moves it: one of a list that grew, shrank or was sorted. Its place is the one
/// in the nearest `Glide::room`, so what moves the whole room moves it at once.
pub fn glide(id: impl Into<ElementId>, child: impl IntoElement) -> Glide {
    Glide { id: id.into(), room: false, motion: SNAPPY, child: div().child(child).into_any_element() }
}

pub struct Glide {
    id: ElementId,
    room: bool,
    motion: Motion,
    child: AnyElement,
}

impl Glide {
    /// The row or list around things that glide.
    pub fn room(child: impl IntoElement) -> Self {
        Self { id: "room".into(), room: true, motion: SNAPPY, child: child.into_any_element() }
    }

    pub fn motion(mut self, motion: Motion) -> Self {
        self.motion = motion;
        self
    }
}

struct Place {
    at: Point<Pixels>,
    x: Follow,
    y: Follow,
}

impl Element for Glide {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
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
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.room {
            let outer = ROOM.replace(Some(bounds.origin));
            self.child.prepaint(window, cx);
            return ROOM.set(outer);
        }
        let (Some(id), motion) = (id, self.motion) else { return };
        let at = bounds.origin - ROOM.get().unwrap_or(window.element_offset());
        let shift = window.with_element_state(id, |place: Option<Place>, window| {
            let mut place = place.unwrap_or_else(|| Place { at, x: Follow::new(0.0, motion), y: Follow::new(0.0, motion) });
            place.x.shift(f32::from(place.at.x - at.x));
            place.y.shift(f32::from(place.at.y - at.y));
            place.at = at;
            (point(px(place.x.now(window)), px(place.y.now(window))), place)
        });
        window.with_element_offset(shift, |window| self.child.prepaint(window, cx));
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// As high as its content, and follows when that gets higher or lower.
pub fn grow(id: impl Into<ElementId>, child: impl IntoElement) -> Grow {
    Grow { id: id.into(), motion: SNAPPY, shown: true, enters: false, child: div().flex_none().child(child).into_any_element() }
}

pub struct Grow {
    id: ElementId,
    motion: Motion,
    shown: bool,
    enters: bool,
    child: AnyElement,
}

impl Grow {
    /// Closes to nothing while it isn't.
    pub fn shown(mut self, shown: bool) -> Self {
        self.shown = shown;
        self
    }

    /// Opens from nothing when it is drawn for the first time.
    pub fn entering(mut self) -> Self {
        self.enters = true;
        self
    }

    pub fn motion(mut self, motion: Motion) -> Self {
        self.motion = motion;
        self
    }
}

impl Element for Grow {
    type RequestLayoutState = LayoutId;
    type PrepaintState = bool;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }
    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutId) {
        let start = (self.enters || !self.shown).then(|| Follow::new(0.0, self.motion));
        let height = id.and_then(|id| {
            window.with_element_state(id, |follow: Option<Option<Follow>>, window| {
                let mut follow = follow.unwrap_or(start);
                (follow.as_mut().map(|follow| follow.now(window).max(0.0)), follow)
            })
        });
        let child = self.child.request_layout(window, cx);
        let mut style = Style { display: Display::Flex, flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..Default::default() };
        style.position = Position::Relative;
        if let Some(height) = height {
            style.overflow = point(Overflow::Visible, Overflow::Hidden);
            style.size.height = px(height).into();
            style.min_size = size(px(0.0).into(), px(0.0).into());
        }
        (window.request_layout(style, [child], cx), child)
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child: &mut LayoutId,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let natural = f32::from(window.layout_bounds(*child).size.height);
        let (shown, motion) = (self.shown, self.motion);
        if let Some(id) = id {
            window.with_element_state(id, |follow: Option<Option<Follow>>, window| {
                let mut follow = follow.flatten().unwrap_or(Follow::new(natural, motion));
                follow.to(if shown { natural } else { 0.0 });
                if follow.is_moving() {
                    window.request_animation_frame();
                }
                ((), Some(follow))
            });
        }
        let clips = (f32::from(bounds.size.height) - natural).abs() > 0.5;
        window.with_content_mask(clips.then(|| ContentMask::new(bounds)), |window| self.child.prepaint(window, cx));
        clips
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut LayoutId,
        clips: &mut bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(clips.then(|| ContentMask::new(bounds)), |window| self.child.paint(window, cx));
    }
}
