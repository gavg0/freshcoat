use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, prelude::FluentBuilder, px, size,
};

use super::{over, r, squeeze, tipped, touch, wire};
use crate::{
    icons::{Icon, icon},
    motion::{Follow, SNAPPY, lerp},
    theme::{MONO, SANS, fg, ground, look, mix, sans, text},
};

const PAD: f32 = 3.0;
const BETWEEN: f32 = 2.0;
const HEIGHT: f32 = 32.0;
const ROW_PAD: f32 = 4.0;

/// How a part of it is set.
#[derive(Clone, Copy)]
struct Build {
    height: f32,
    pad: f32,
    text: f32,
    radius: f32,
}

const USUAL: Build = Build { height: HEIGHT, pad: 13.0, text: 13.0, radius: 9.0 };
/// Inside a row as high as a slider.
const ROW: Build = Build { height: 26.0, pad: 10.0, text: text::LABEL, radius: 6.0 };
/// As high as the tall buttons.
const TALL: Build = Build { height: look::TALL_BUTTON - PAD * 2.0, pad: 16.0, text: 15.0, radius: look::TALL_RADIUS - PAD };

type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// One of a few things, where a thumb slides to the one that is chosen.
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    items: Vec<Segment>,
    selected: usize,
    bright: bool,
    fills: bool,
    build: Build,
    disabled: bool,
    label: Option<SharedString>,
    on_pick: OnPick,
}

#[derive(Clone)]
pub struct Segment {
    title: SharedString,
    icon: Option<Icon>,
    count: Option<usize>,
    icon_only: bool,
}

pub fn segment(title: impl Into<SharedString>) -> Segment {
    Segment { title: title.into(), icon: None, count: None, icon_only: false }
}

impl Segment {
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }
    /// Its title becomes the tip.
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }
}

impl<T: Into<SharedString>> From<T> for Segment {
    fn from(title: T) -> Self {
        segment(title)
    }
}

/// `on_pick` gets the place of what was picked. The place of nothing (`usize::MAX`, say) shows no thumb.
pub fn segmented<S: Into<Segment>>(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = S>,
    selected: usize,
    on_pick: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Segmented {
    let items = items.into_iter().map(Into::into).collect();
    Segmented {
        id: id.into(),
        items,
        selected,
        bright: false,
        fills: false,
        build: USUAL,
        disabled: false,
        label: None,
        on_pick: Rc::new(on_pick),
    }
}

impl Segmented {
    /// On a dense ground with an off-white thumb, for the head of a page.
    pub fn bright(mut self) -> Self {
        self.bright = true;
        self
    }
    /// Takes all the room, every part the same.
    pub fn fills(mut self) -> Self {
        self.fills = true;
        self
    }
    /// On a row with its name, in a list with sliders. What doesn't fit beside the name goes under it.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        (self.label, self.build) = (Some(label.into()), ROW);
        self
    }
    /// For the few on a large picture.
    pub fn tall(mut self) -> Self {
        self.build = TALL;
        self
    }
    /// The parts closer together, where there is little room.
    pub fn tight(mut self) -> Self {
        self.build.pad = 7.0;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Where the thumb lies: its left edge and its width, for a place between the parts. Beyond the first or the last one the
/// spring's swing presses it against the end instead of pushing it out.
pub(crate) fn thumb(at: f32, parts: &[(f32, f32)]) -> Option<(f32, f32)> {
    let last = parts.len().checked_sub(1)?;
    if at <= 0.0 {
        let (left, width) = parts[0];
        return Some((left, width * (1.0 + at.max(-0.5))));
    }
    if at >= last as f32 {
        let (left, width) = parts[last];
        let lost = width * (at - last as f32).min(0.5);
        return Some((left + lost, width - lost));
    }
    let (i, t) = (at as usize, at.fract());
    let ((from, wide), (to, broad)) = (parts[i], parts[i + 1]);
    Some((lerp(from, to, t), lerp(wide, broad, t)))
}

struct Slide {
    at: Follow,
    count: usize,
    /// How much of a thumb there is.
    shown: Follow,
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (count, selected) = (self.items.len(), self.selected);
        let there = selected < count;
        let slide = window.use_keyed_state(self.id.clone(), cx, |_, _| Slide {
            at: Follow::new(if there { selected as f32 } else { 0.0 }, SNAPPY),
            count,
            shown: Follow::new(f32::from(there), crate::FADE),
        });
        let (at, shown) = slide.update(cx, |slide, _| {
            if there {
                // Other parts, or no thumb yet: nothing to slide from.
                if slide.count != count || slide.shown.at() == 0.0 {
                    slide.at.snap(selected as f32);
                }
                slide.at.to(selected as f32);
            }
            slide.count = count;
            slide.shown.to(f32::from(there));
            (slide.at.now(window), slide.shown.now(window))
        });
        let (_, whole) = touch(self.id.clone(), false, self.disabled, window, cx);
        let bright = self.bright;
        let build = self.build;
        let (radius, gap) = (px(build.radius + PAD), px(BETWEEN));

        // The parts tell the thumb where they are; it is painted before them, in the same frame.
        let places: Rc<std::cell::RefCell<Vec<Bounds<Pixels>>>> = Rc::default();
        let seen = places.clone();
        let thumb_color = if bright { fg() } else { fg().opacity(0.18) };
        let ground_layer = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let places = places.borrow();
                let parts: Vec<_> = places.iter().map(|place| (f32::from(place.left()), f32::from(place.size.width))).collect();
                if let (Some((left, width)), Some(first)) = (thumb(at, &parts), places.first()) {
                    let place = Bounds::new(point(px(left), first.top()), size(px(width), first.size.height));
                    window.paint_quad(fill(place, thumb_color.opacity(shown)).corner_radii(px(build.radius)));
                }
            },
        )
        .absolute()
        .inset_0();

        let fills = self.fills;
        let parts: Vec<_> = self
            .items
            .into_iter()
            .enumerate()
            .map(|(i, item)| {
                let lit = if there { (1.0 - (at - i as f32).abs()).clamp(0.0, 1.0) * shown } else { 0.0 };
                Part { index: i, item, lit, bright, fills, build, disabled: self.disabled, on_pick: self.on_pick.clone() }
            })
            .collect();
        let has_label = self.label.is_some();
        let body = div()
            .id(self.id)
            .relative()
            .flex_none()
            .when(fills, |el| el.w_full())
            .rounded(radius)
            .opacity(whole.opacity())
            .map(|el| if has_label { el.ml_auto().px(px(ROW_PAD)) } else { el.p(px(PAD)) })
            .map(|el| {
                if has_label {
                    el
                } else if bright {
                    el.bg(ground().opacity(0.62))
                        .child(div().absolute().inset_0().rounded(radius).border_1().border_color(fg().opacity(0.16)))
                } else {
                    el.bg(fg().opacity(0.07))
                }
            })
            .child(ground_layer)
            .child(div().flex().gap(gap).on_children_prepainted(move |bounds, _, _| *seen.borrow_mut() = bounds).children(parts));
        let Some(label) = self.label else { return body.into_any_element() };
        let name = sans(text::LABEL).font_weight(FontWeight::MEDIUM).whitespace_nowrap().px(px(11.0)).py(px(4.0)).child(label);
        let row = div().w_full().flex().flex_wrap().items_center().py(px(ROW_PAD)).rounded(px(9.0)).bg(fg().opacity(0.07));
        row.child(name.opacity(whole.opacity())).child(body).into_any_element()
    }
}

#[derive(IntoElement)]
struct Part {
    index: usize,
    item: Segment,
    lit: f32,
    bright: bool,
    fills: bool,
    build: Build,
    disabled: bool,
    on_pick: OnPick,
}

impl RenderOnce for Part {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::from(("part", self.index));
        // The group fades as a whole when it is disabled.
        let (own, now) = touch(id.clone(), false, false, window, cx);
        let (lit, bright, fills, build) = (self.lit, self.bright, self.fills, self.build);
        let hover = now.hover * (1.0 - lit);
        let ink = mix(fg().opacity(0.8 + 0.2 * hover.max(lit)), if bright { ground() } else { fg() }, lit);
        let Segment { title, icon: symbol, count, icon_only } = self.item;
        let words = title.clone();
        let body = squeeze(now.scale(), move || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(r(7.0))
                .h(r(build.height))
                .px(r(if icon_only { 10.0 } else { build.pad }))
                .when(fills, |el| el.w_full())
                .rounded(r(build.radius))
                .bg(over(fg().opacity(0.07 * hover), gpui::transparent_black()))
                .text_color(ink)
                .font_family(SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(r(build.text))
                .line_height(r(18.0))
                .whitespace_nowrap()
                .children(symbol.map(|name| icon(name, 16.0).text_color(ink)))
                .when(!icon_only, |el| el.child(words.clone()))
                .children(count.map(|count| {
                    div()
                        .font_family(MONO)
                        .font_weight(FontWeight::NORMAL)
                        .text_size(r(12.0))
                        .text_color(ink.opacity(0.6))
                        .child(count.to_string())
                }))
        });
        let el = div().id(id).map(|el| if fills { el.flex_1().min_w_0() } else { el.flex_none() }).child(body);
        let (on_pick, index) = (self.on_pick, self.index);
        wire(el, &own, self.disabled)
            .when(icon_only, |el| tipped(el, title))
            .when(!self.disabled, |el| el.on_click(move |_, window, cx| on_pick(index, window, cx)))
    }
}
