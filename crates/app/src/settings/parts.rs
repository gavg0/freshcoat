use std::time::Duration;

use freshcoat_kit::Recipe;
use freshcoat_model::{Navigator, Route, WallpaperModel, Wash};
use freshcoat_ui::{FADE, Follow, fg, motion::grow, sans, space, text};
use gpui::{
    App, ElementId, Entity, FontWeight, IntoElement, ParentElement, Pixels, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};

/// The same room on every side of a panel.
pub const PAD: f32 = 24.0;

/// Text that fades over into another one.
#[derive(IntoElement)]
pub struct Swap {
    id: ElementId,
    text: SharedString,
}

pub fn swap(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Swap {
    Swap { id: id.into(), text: text.into() }
}

struct Said {
    now: SharedString,
    before: SharedString,
    fade: Follow,
}

impl RenderOnce for Swap {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let said = window.use_keyed_state(self.id, cx, |_, _| Said {
            now: self.text.clone(),
            before: SharedString::default(),
            fade: Follow::new(1.0, FADE),
        });
        let (before, shown) = said.update(cx, |said, _| {
            if said.now != self.text {
                said.before = std::mem::replace(&mut said.now, self.text.clone());
                said.fade.snap(0.0);
                said.fade.to(1.0);
            }
            (said.before.clone(), said.fade.now(window))
        });
        div()
            .relative()
            .child(div().opacity(shown).child(self.text))
            .when(shown < 1.0, |el| el.child(div().absolute().top_0().left_0().w_full().opacity(1.0 - shown).child(before)))
    }
}

/// What can be changed, a line about it, and the control at the right.
pub fn row(id: &'static str, title: impl IntoElement, note: impl Into<SharedString>, control: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(space::L))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(sans(text::BODY).font_weight(FontWeight::MEDIUM).child(title))
                .child(sans(text::LABEL).text_color(fg().opacity(0.68)).child(grow((id, 1usize), swap(id, note)))),
        )
        .child(div().flex_none().child(control))
}

/// Whether Settings is what an open window shows. Under other pages and in a closed window it lives on, and has nothing to ask.
pub fn is_on_top(model: &Entity<WallpaperModel>, navigator: &Entity<Navigator>, cx: &App) -> bool {
    model.read(cx).has_open_page() && *navigator.read(cx).current() == Route::Settings
}

/// Tells `f` every now and then while the page is open.
pub fn every<V: 'static>(seconds: u64, cx: &mut gpui::Context<V>, f: impl Fn(&mut V, &mut gpui::Context<V>) + 'static) -> gpui::Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(seconds)).await;
            if this.update(cx, |own, cx| f(own, cx)).is_err() {
                return;
            }
        }
    })
}

/// Where a page that scrolls away is gone, under the window's top edge, and where it begins to fade.
const VEIL: (f32, f32) = (50.0, 100.0);

/// Lets the panels fade out under the floating bar, as the Library does with its tiles. gpui has no masks, so this is the
/// wash behind the page once more, over it, in strips that let less and less through. It darkens a little on the way, so it
/// only comes once a panel is there.
pub fn veil(scrolled: f32, model: &Entity<WallpaperModel>, recipe: Option<&Recipe>, size: gpui::Size<Pixels>) -> impl IntoElement + use<> {
    let amount = ((scrolled - 80.0) / 40.0).clamp(0.0, 1.0);
    let edges: Vec<f32> = [0.0].into_iter().chain((25..=50).map(|at| at as f32 * 2.0)).collect();
    let strips = edges.windows(2).filter(|_| amount > 0.0).map(|edge| {
        let (top, height) = (edge[0], edge[1] - edge[0]);
        let part = ((top + height / 2.0 - VEIL.0) / (VEIL.1 - VEIL.0)).clamp(0.0, 1.0);
        let through = 1.0 - amount * (1.0 - part * part * (3.0 - 2.0 * part));
        // The wash is two sheets over each other, its ground and its picture, and both get the opacity.
        let much = 1.0 - through.sqrt();
        let whole = div().absolute().left_0().top(px(-top)).w(size.width).h(size.height).child(Wash::new("veil", model, recipe.cloned()));
        div().absolute().left_0().right_0().top(px(top)).h(px(height)).overflow_hidden().opacity(much).child(whole)
    });
    div().absolute().top_0().left_0().right_0().h(px(VEIL.1)).children(strips)
}
