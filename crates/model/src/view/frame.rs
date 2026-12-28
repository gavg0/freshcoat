use freshcoat_kit::Recipe;
use freshcoat_ui::{Icon, Presence, SNAPPY, fg, ground, hot, icon, lights, mix, panel, r, space, squeeze, tipped, touch, wire};
use gpui::{
    AnyElement, App, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::{
    notice::{NoticeBar, Place, Spot},
    wash::Wash,
};
use crate::{Navigator, Route, WallpaperModel};

/// What is around every page: the wash behind it, the way back, its own actions, the gear and the notices. A page is its
/// children, which fill the whole window and lie under the bar.
#[derive(IntoElement)]
pub struct PageFrame {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    /// None: the picture that is on.
    wash: Option<Option<Recipe>>,
    light: f32,
    spot: Spot,
    has_back: bool,
    actions: Vec<AnyElement>,
    children: Vec<AnyElement>,
}

pub fn page_frame(model: &Entity<WallpaperModel>, navigator: &Entity<Navigator>, _: &App) -> PageFrame {
    PageFrame {
        model: model.clone(),
        navigator: navigator.clone(),
        wash: None,
        light: 1.0,
        spot: Spot::default(),
        has_back: true,
        actions: Vec::new(),
        children: Vec::new(),
    }
}

impl PageFrame {
    /// Where a page's content starts, under the bar.
    pub const TOP: f32 = 112.0;
    /// The bar with the window buttons, the back button and the actions: from here, this high.
    pub const BAR: (f32, f32) = (lights::LINE - 23.0, 46.0);

    /// Another picture behind the page than the one that is on. None is the plain ground: a page that covers it anyway.
    pub fn wash(mut self, recipe: Option<Recipe>) -> Self {
        self.wash = Some(recipe);
        self
    }

    /// How bright the wash is: 1 for a page, up to 2.1 where it is all there is to see.
    pub fn light(mut self, light: f32) -> Self {
        self.light = light;
        self
    }

    /// Notices sit above what this page has at the bottom of the window.
    pub fn notice_inset(mut self, height: f32) -> Self {
        self.spot = Spot { inset: height, place: Place::Middle };
        self
    }

    /// The same at the left of a column, never wider than it: what stands beside it stays free.
    pub fn notice_column(mut self, height: f32, x: f32, width: f32) -> Self {
        self.spot = Spot { inset: height, place: Place::ColumnStart(x, width) };
        self
    }

    /// The same at the right of a column.
    pub fn notice_column_end(mut self, height: f32, x: f32, width: f32) -> Self {
        self.spot = Spot { inset: height, place: Place::ColumnEnd(x, width) };
        self
    }

    /// The page has its own way out.
    pub fn no_back(mut self) -> Self {
        self.has_back = false;
        self
    }

    /// The page's own actions, left of the gear. Each further one goes to the right of the last.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl ParentElement for PageFrame {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// The space at the left and right of a page: less in a narrow window.
pub fn side(window: &Window) -> f32 {
    if window.viewport_size().width < px(1040.0) { 32.0 } else { space::PAGE }
}

impl RenderOnce for PageFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let recipe = self.wash.unwrap_or_else(|| {
            let model = self.model.read(cx);
            model.on_now().now.and_then(|now| model.recipe(&now.slot))
        });
        let back = self.has_back.then(|| self.navigator.read(cx).back_title(&self.model, cx)).flatten();
        let back = back.map(|title| back_pill(title, &self.navigator, window, cx));
        let gear = gear(&self.model, &self.navigator, window, cx);
        let (top, height) = Self::BAR;
        let row = || div().absolute().top(px(top)).h(px(height)).flex().items_center().gap(px(space::XS));
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .text_color(fg())
            .child(Wash::new("wash", &self.model, recipe).light(self.light))
            .child(div().absolute().inset_0().children(self.children))
            .children(back.map(|back| row().left(px((lights::end(window) + 28.0).max(space::L))).child(back)))
            .child(row().right(px(space::L)).children(self.actions).child(gear))
            .child(NoticeBar::new(&self.model, self.spot))
    }
}

/// The sign on the gear.
const DOT: f32 = 9.0;

/// How far a round control gives way under the mouse.
fn scale(press: f32) -> f32 {
    1.0 - 0.04 * press
}

fn back_pill(title: SharedString, navigator: &Entity<Navigator>, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let (own, now) = touch("back", false, false, window, cx);
    let scale = scale(now.press);
    let body = squeeze(scale, move || {
        panel().radius(23.0 * scale).child(
            div()
                .h(r(46.0))
                .pl(r(16.0))
                .pr(r(20.0))
                .flex()
                .items_center()
                .gap(r(8.0))
                .rounded_full()
                .bg(fg().opacity(0.1 * now.hover))
                .child(icon(Icon::ChevronLeft, 16.0).text_color(fg()))
                .child(
                    div()
                        .max_w(r(260.0))
                        .truncate()
                        .font_family(freshcoat_ui::theme::SANS)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(r(14.0))
                        .line_height(r(18.0))
                        .child(title.clone()),
                ),
        )
    });
    let navigator = navigator.clone();
    let el = div().id("back").flex_none().occlude().rounded_full().opacity(1.0 - 0.15 * now.press).child(body);
    wire(el, &own, false).on_click(move |_, _, cx| navigator.update(cx, |navigator, cx| navigator.back(cx)))
}

/// Opens Settings, or closes it again. A dot says that there is a newer Freshcoat to be had there.
fn gear(model: &Entity<WallpaperModel>, navigator: &Entity<Navigator>, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let is_on = *navigator.read(cx).current() == Route::Settings;
    let (own, now) = touch("gear", is_on, false, window, cx);
    let scale = scale(now.press);
    let ink = mix(fg(), ground(), now.on);
    let newer = model.read(cx).newer_version().cloned();
    let sign = window.use_keyed_state("gear-sign", cx, |_, _| Presence::new(newer.is_some(), SNAPPY));
    let sign = sign.update(cx, |sign, _| {
        sign.show(newer.is_some());
        sign.now(window).max(0.0)
    }) * (1.0 - now.on);
    let body = squeeze(scale, move || {
        panel().radius(23.0 * scale).child(
            div()
                .relative()
                .size(r(46.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(fg().opacity(0.1 * now.hover * (1.0 - now.on) + (0.94 + 0.06 * now.hover) * now.on))
                .child(icon(Icon::Gear, 18.0).text_color(ink))
                .child(
                    div()
                        .absolute()
                        .top(r(7.0))
                        .right(r(7.0))
                        .size(r(DOT))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().flex_none().size(r(DOT * sign)).rounded_full().bg(hot()).opacity(sign.min(1.0))),
                ),
        )
    });
    let navigator = navigator.clone();
    let el = div().id("gear").flex_none().occlude().rounded_full().opacity(1.0 - 0.15 * now.press).child(body);
    let label = match newer {
        _ if is_on => "Close Settings".into(),
        Some(version) => SharedString::from(format!("Settings: Freshcoat {version} is here")),
        None => "Settings".into(),
    };
    tipped(wire(el, &own, false), label).on_click(move |_, _, cx| navigator.update(cx, |navigator, cx| navigator.toggle_settings(cx)))
}
