//! The panel above a chip. Choosing changes the wall behind it right away; the panel stays until you leave it.

mod colours;
mod effects;
mod framing;
mod kept;
mod photos;
mod text;

pub use effects::fixed;

use std::rc::Rc;

use freshcoat_kit::Recipe;
use freshcoat_model::{Detail, WallpaperModel, picture};
use freshcoat_ui::{Follow, SANS, SNAPPY, fg, look, panel, picture_edge, r, tipped, touch, wire};
use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Div, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    Picker,
    actions::Around,
    dock::Places,
    flow::{OverChip, Stand, tells},
    touch::OnClick,
};

/// A picker that only shows what the wall's options are.
struct Plain {
    around: Around,
    build: fn(&Around, &Window, &App) -> AnyElement,
}

impl Render for Plain {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        (self.build)(&self.around, window, cx)
    }
}

fn view(picker: Picker, around: &Around, window: &mut Window, cx: &mut App) -> AnyView {
    let around = around.clone();
    match picker {
        Picker::Effects => cx.new(|_| Plain { around, build: effects::effects }).into(),
        Picker::Colours => cx.new(|cx| colours::Colours::new(around, cx)).into(),
        Picker::Text => cx.new(|cx| text::Words::new(around, window, cx)).into(),
        Picker::Kept => cx.new(|cx| kept::KeptPictures::new(around, window, cx)).into(),
        Picker::Photos => cx.new(|cx| photos::Photos::new(around, cx)).into(),
        Picker::Crop => cx.new(|cx| framing::Framing::new(around, cx)).into(),
    }
}

struct Open {
    id: u64,
    picker: Picker,
    view: AnyView,
    seen: Follow,
}

/// The open picker, and the ones before it while they leave.
#[derive(Default)]
pub struct Pickers {
    open: Vec<Open>,
    next: u64,
}

impl Pickers {
    /// `stand` says where the panel of a picker is.
    pub fn render(
        &mut self,
        now: Option<Picker>,
        around: &Around,
        places: &Places,
        stand: impl Fn(Picker) -> Stand,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<OverChip> {
        let is_there = |open: &Open| now == Some(open.picker) && open.seen.target() == 1.0;
        if let Some(picker) = now
            && !self.open.iter().any(is_there)
        {
            let mut seen = Follow::new(0.0, SNAPPY);
            seen.to(1.0);
            self.next += 1;
            self.open.push(Open { id: self.next, picker, view: view(picker, around, window, cx), seen });
        }
        for open in &mut self.open {
            open.seen.to(f32::from(is_there(open)));
        }
        self.open.retain(|open| open.seen.target() == 1.0 || open.seen.is_moving());
        let panels = self.open.iter_mut().map(|open| {
            let (seen, is_leaving) = (open.seen.now(window), open.seen.target() == 0.0);
            let own = panel().strong().p(px(18.0)).font_family(SANS).child(open.view.clone());
            let cover = is_leaving.then(|| div().absolute().inset_0().occlude());
            let place = (!is_leaving).then(|| tells(&places.panel));
            let child =
                div().id(("picker", open.id)).relative().occlude().opacity(seen.clamp(0.0, 1.0)).child(own).children(cover).children(place);
            OverChip {
                chip: places.chip(open.picker).clone(),
                dock: places.dock.clone(),
                stand: match stand(open.picker) {
                    Stand::Over(bottom) => Stand::Over(bottom - 10.0 * (1.0 - seen)),
                    Stand::Under(top) => Stand::Under(top - 10.0 * (1.0 - seen)),
                },
                child: child.into_any_element(),
            }
        });
        panels.collect()
    }
}

const TILE: f32 = 98.0;
const GAP: f32 = 10.0;

/// Tiles in even rows, as many in one as the window has room for. `columns` from most to fewest.
fn grid(columns: &[usize], window: &Window, tiles: impl IntoIterator<Item = Choice>) -> AnyElement {
    let wide = |count: usize| count as f32 * (TILE + GAP) - GAP;
    // The margins beside the panel, and its padding.
    let room = f32::from(window.viewport_size().width) - 32.0 - 36.0;
    let count = columns.iter().copied().find(|count| wide(*count) <= room).or(columns.last().copied()).unwrap_or(1);
    div().flex().flex_wrap().gap_x(px(GAP)).gap_y(px(12.0)).w(px(wide(count))).children(tiles).into_any_element()
}

/// A choice shown as what it does.
#[derive(IntoElement)]
struct Choice {
    id: ElementId,
    title: SharedString,
    is_on: bool,
    height: f32,
    face: AnyElement,
    tip: Option<SharedString>,
    on_click: OnClick,
}

fn choice(
    title: impl Into<SharedString>,
    is_on: bool,
    face: impl IntoElement,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Choice {
    let title = title.into();
    let id = ElementId::Name(title.clone());
    Choice { id, title, is_on, height: 62.0, face: face.into_any_element(), tip: None, on_click: Rc::new(on_click) }
}

impl Choice {
    fn low(mut self) -> Self {
        self.height = 40.0;
        self
    }
    fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }
}

impl RenderOnce for Choice {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id.clone(), self.is_on, false, window, cx);
        let radius = px(look::STRIP_RADIUS);
        let face = div()
            .relative()
            .w_full()
            .h(px(self.height))
            .child(self.face)
            .child(div().absolute().inset_0().rounded(radius).bg(fg().opacity(0.14 * now.hover)))
            .child(picture_edge(look::STRIP_RADIUS, now.on));
        let title = div()
            .w_full()
            .truncate()
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font_weight(if self.is_on { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
            .opacity(0.72 + 0.28 * now.hover.max(now.on))
            .child(self.title);
        let f = self.on_click;
        let el = div().id(self.id).flex().flex_col().flex_none().gap(px(7.0)).w(px(TILE)).opacity(1.0 - 0.25 * now.press);
        wire(el.child(face).child(title), &own, false).when_some(self.tip, tipped).on_click(move |_, window, cx| f(window, cx))
    }
}

/// A drawing that fills a tile.
fn face(id: impl Into<ElementId>, model: &Entity<WallpaperModel>, recipe: Recipe) -> AnyElement {
    picture(id, model, recipe, Detail::Small).radius(look::STRIP_RADIUS).into_any_element()
}

/// Stands for "Any": four of the choices in one tile.
fn mosaic(model: &Entity<WallpaperModel>, recipes: [Recipe; 4]) -> Div {
    let [a, b, c, d] = recipes;
    let part = |id: &'static str, recipe: Recipe| div().flex_1().min_h_0().child(picture(id, model, recipe, Detail::Small).radius(5.0));
    let column = || div().flex_1().min_w_0().flex().flex_col().gap(px(2.0));
    let (left, right) = (column().child(part("a", a)).child(part("b", b)), column().child(part("c", c)).child(part("d", d)));
    div().size_full().flex().gap(px(2.0)).child(left).child(right)
}

/// Text beside a control.
fn quiet(text: impl Into<SharedString>) -> Div {
    div().text_size(r(14.0)).line_height(r(18.0)).child(text.into())
}
