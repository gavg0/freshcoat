//! Layout that gpui has no element for: the first of a few rows that has room, widths that glide, words that fade over.

use std::{cell::Cell, panic::Location, rc::Rc};

use freshcoat_ui::{FADE, Follow, SNAPPY, child_id};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    ParentElement, Pixels, RenderOnce, SharedString, Style, Styled, Window, div, point, prelude::FluentBuilder, px, size,
};

/// The first of `count` ways to build something that is no wider than `room`, or the last one. In its own size.
pub fn first_fit(room: f32, count: usize, build: impl Fn(usize) -> AnyElement + 'static) -> FirstFit {
    FirstFit { room, count, build: Box::new(build) }
}

pub struct FirstFit {
    room: f32,
    count: usize,
    build: Box<dyn Fn(usize) -> AnyElement>,
}

impl Element for FirstFit {
    type RequestLayoutState = AnyElement;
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
    ) -> (LayoutId, AnyElement) {
        let mut at = 0;
        loop {
            let mut row = (self.build)(at);
            let own = row.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx);
            at += 1;
            if at < self.count && own.width > px(self.room + 0.5) {
                continue;
            }
            let style = Style { size: own.map(Into::into), flex_shrink: 0.0, ..Default::default() };
            return (window.request_layout(style, [], cx), row);
        }
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        row: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        row.prepaint_at(bounds.origin, window, cx);
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        row: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        row.paint(window, cx);
    }
}

/// As wide as its content, and follows when that gets wider or narrower.
pub fn hug(id: impl Into<ElementId>, child: impl IntoElement) -> Hug {
    Hug { id: id.into(), turn: None, child: div().flex().flex_none().child(child).into_any_element() }
}

pub struct Hug {
    id: ElementId,
    turn: Option<u64>,
    child: AnyElement,
}

impl Hug {
    /// Follows only the change of width that comes with another `turn`. All others are there at once.
    pub fn on_turn(mut self, turn: u64) -> Self {
        self.turn = Some(turn);
        self
    }
}

/// In rems: a button that gives way under the mouse is laid out with smaller ones.
#[derive(Clone, Copy)]
struct Width {
    /// None before the first layout.
    follow: Option<Follow>,
    turn: u64,
    follows: bool,
}

impl Element for Hug {
    type RequestLayoutState = LayoutId;
    type PrepaintState = Option<ContentMask<Pixels>>;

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
        let rem = f32::from(window.rem_size());
        let turn = self.turn;
        let width = id.and_then(|id| {
            window.with_element_state(id, |width: Option<Width>, window| {
                let mut width = width.unwrap_or(Width { follow: None, turn: turn.unwrap_or(0), follows: turn.is_none() });
                if let Some(turn) = turn {
                    width.follows = width.follows && width.follow.is_some_and(|follow| follow.is_moving()) || width.turn != turn;
                    width.turn = turn;
                }
                let now = width.follow.as_mut().map(|follow| follow.now(window).max(0.0) * rem);
                (now.filter(|_| width.follows), width)
            })
        });
        let child = self.child.request_layout(window, cx);
        let mut style = Style { flex_shrink: 0.0, display: gpui::Display::Flex, ..Default::default() };
        if let Some(width) = width {
            style.size.width = px(width).into();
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
    ) -> Option<ContentMask<Pixels>> {
        let natural = window.layout_bounds(*child).size.width;
        let to = f32::from(natural) / f32::from(window.rem_size());
        if let Some(id) = id {
            window.with_element_state(id, |width: Option<Width>, window| {
                let mut width = width.unwrap_or(Width { follow: None, turn: 0, follows: false });
                match &mut width.follow {
                    // Rounding to whole pixels is no change.
                    Some(follow) if width.follows => {
                        if (follow.target() - to).abs() > 0.06 {
                            follow.to(to);
                        }
                        if follow.is_moving() {
                            window.request_animation_frame();
                        }
                    }
                    follow => *follow = Some(Follow::new(to, SNAPPY)),
                }
                ((), width)
            });
        }
        let mask = (natural - bounds.size.width > px(1.0)).then(|| ContentMask::new(bounds));
        window.with_content_mask(mask, |window| self.child.prepaint(window, cx));
        mask
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        mask: &mut Option<ContentMask<Pixels>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(*mask, |window| self.child.paint(window, cx));
    }
}

/// A line of text that fades over into another one.
#[derive(IntoElement)]
pub struct Line {
    id: ElementId,
    text: SharedString,
    most: Option<f32>,
}

/// Its size and colour are those of the text around it.
pub fn line(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Line {
    Line { id: id.into(), text: text.into(), most: None }
}

impl Line {
    /// Cut with an ellipsis where it gets wider than so many points.
    pub fn most(mut self, width: f32) -> Self {
        self.most = Some(width);
        self
    }
}

/// What was here and what is here now, and how far the change is.
pub struct Fading<T> {
    pub before: Option<T>,
    pub now: T,
    fade: Follow,
}

impl<T: PartialEq> Fading<T> {
    pub fn new(now: T) -> Self {
        Self { before: None, now, fade: Follow::new(1.0, FADE) }
    }

    pub fn to(&mut self, next: T) {
        if next != self.now {
            self.before = Some(std::mem::replace(&mut self.now, next));
            self.fade.snap(0.0);
            self.fade.to(1.0);
        }
    }

    /// How much of the new one is there.
    pub fn at(&mut self, window: &Window) -> f32 {
        let at = self.fade.now(window);
        if at >= 1.0 && !self.fade.is_moving() {
            self.before = None;
        }
        at
    }
}

impl RenderOnce for Line {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let text = self.text;
        let state = window.use_keyed_state(child_id(&self.id, "words"), cx, |_, _| Fading::new(text.clone()));
        let (before, at) = state.update(cx, |state, _| {
            state.to(text.clone());
            let at = state.at(window);
            (state.before.clone(), at)
        });
        let most = self.most;
        let part = |text: SharedString, seen: f32| {
            div().whitespace_nowrap().opacity(seen).when_some(most, |el, most| el.max_w(freshcoat_ui::r(most)).truncate()).child(text)
        };
        let old = before.map(|before| part(before, 1.0 - at).absolute().top_0().left_0());
        hug(self.id, div().relative().flex_none().child(part(text, at)).children(old))
    }
}

/// Where something lies in the window, told by itself.
pub type Place = Rc<Cell<Option<Bounds<Pixels>>>>;

pub fn tells(place: &Place) -> impl IntoElement + use<> {
    let place = place.clone();
    gpui::canvas(move |bounds, _, _| place.set(Some(bounds)), |_, _, _, _| ()).absolute().inset_0()
}

/// Where a panel stands: so far over the window's lower edge, or under its upper one.
#[derive(Clone, Copy, Debug)]
pub enum Stand {
    Over(f32),
    Under(f32),
}

/// Stands over the dock, centred on the chip. It keeps to the dock's ends, or to the window's when it is wider.
pub struct OverChip {
    pub chip: Place,
    pub dock: Place,
    pub stand: Stand,
    pub child: AnyElement,
}

const MARGIN: f32 = 16.0;

impl Element for OverChip {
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
        let style = Style { position: gpui::Position::Absolute, ..Default::default() };
        (window.request_layout(style, [], cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let whole = window.viewport_size();
        let own = self.child.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx);
        let dock = self.dock.get().filter(|dock| own.width <= dock.size.width);
        let (left, right) = dock.map_or((px(MARGIN), whole.width - px(MARGIN)), |dock| (dock.left(), dock.right()));
        let middle = self.chip.get().map_or(whole.width / 2.0, |chip| chip.center().x);
        let x = (middle - own.width / 2.0).max(left).min((right - own.width).max(left));
        let y = match self.stand {
            Stand::Over(bottom) => whole.height - px(bottom) - own.height,
            Stand::Under(top) => px(top),
        };
        self.child.prepaint_at(point(x.round(), y), window, cx);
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
