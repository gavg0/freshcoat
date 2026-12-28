use std::rc::Rc;

use gpui::{
    Along, AnyElement, App, Axis, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Refineable, RenderOnce, ScrollHandle,
    Stateful, StatefulInteractiveElement, StyleRefinement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::fade::fade;

pub(crate) type Build = Rc<dyn Fn() -> AnyElement>;

/// A list that scrolls and fades at an edge while it goes on beyond it. Takes the size its parent gives it, or `.h()` and
/// the like. What is in it is given as functions, one for every row: a row near an edge is drawn in strips.
#[derive(IntoElement)]
pub struct Scroller {
    id: ElementId,
    axis: Axis,
    handle: Option<ScrollHandle>,
    gap: f32,
    pad: [f32; 2],
    round: f32,
    items: Vec<Build>,
    style: StyleRefinement,
}

pub fn scroller(id: impl Into<ElementId>) -> Scroller {
    Scroller {
        id: id.into(),
        axis: Axis::Vertical,
        handle: None,
        gap: 0.0,
        pad: [0.0; 2],
        round: 0.0,
        items: Vec::new(),
        style: StyleRefinement::default(),
    }
}

impl Scroller {
    pub fn horizontal(mut self) -> Self {
        self.axis = Axis::Horizontal;
        self
    }
    /// To scroll it from elsewhere, or to know how far it is.
    pub fn track(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }
    /// Room before the first and after the last row, that scrolls with them.
    pub fn pad(mut self, before: f32, after: f32) -> Self {
        self.pad = [before, after];
        self
    }
    /// Its rows are cut with `clip` and that radius, so their corners stay round where they fade.
    pub fn round(mut self, radius: f32) -> Self {
        self.round = radius;
        self
    }
    pub fn item<E: IntoElement>(mut self, build: impl Fn() -> E + 'static) -> Self {
        self.items.push(Rc::new(move || build().into_any_element()));
        self
    }
    pub fn items<E: IntoElement>(mut self, count: usize, build: impl Fn(usize) -> E + 'static) -> Self {
        let build = Rc::new(build);
        self.items.extend((0..count).map(|i| {
            let build = build.clone();
            Rc::new(move || build(i).into_any_element()) as Build
        }));
        self
    }
}

impl Styled for Scroller {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// How much lies before the first and after the last edge.
pub(crate) fn beyond(handle: &ScrollHandle, axis: Axis) -> [f32; 2] {
    let (at, most) = (-f32::from(handle.offset().along(axis)), f32::from(handle.max_offset().along(axis)));
    [at.max(0.0), (most - at).max(0.0)]
}

/// The row or column that scrolls.
pub(crate) fn track(
    axis: Axis,
    handle: &ScrollHandle,
    [gap, round]: [f32; 2],
    pad: [f32; 2],
    items: Vec<Build>,
    id: ElementId,
) -> Stateful<Div> {
    let beyond = beyond(handle, axis);
    div()
        .id(id)
        .track_scroll(handle)
        .flex()
        .gap(px(gap))
        .map(|el| match axis {
            Axis::Vertical => el.flex_col().overflow_y_scroll().pt(px(pad[0])).pb(px(pad[1])),
            Axis::Horizontal => el.overflow_x_scroll().pl(px(pad[0])).pr(px(pad[1])),
        })
        .children(items.into_iter().map(|build| div().flex_none().child(fade(axis, beyond, move || build()).round(round))))
}

impl RenderOnce for Scroller {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let own = window.use_keyed_state(self.id.clone(), cx, |_, _| ScrollHandle::new());
        let handle = self.handle.unwrap_or_else(|| own.read(cx).clone());
        let mut el = track(self.axis, &handle, [self.gap, self.round], self.pad, self.items, self.id).min_w_0().min_h_0();
        // Its room changed since the last frame, so how much lies beyond did too.
        let (axis, before) = (self.axis, beyond(&handle, self.axis));
        el = el.child(
            gpui::canvas(
                move |_, window, _| {
                    if beyond(&handle, axis) != before {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0(),
        );
        el.style().refine(&self.style);
        el
    }
}
