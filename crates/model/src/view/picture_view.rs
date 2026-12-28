use std::time::Duration;

use freshcoat_kit::{PixelSize, RGB, Recipe, Rect};
use freshcoat_render::{Pending, PictureCache, Priority, RenderError};
use freshcoat_ui::{FADE, Icon, icon, sans, text};
use gpui::{
    App, Bounds, Context, ElementId, Entity, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce, Rgba, Styled, Task,
    Window, WindowId, canvas, div, linear_color_stop, linear_gradient, prelude::FluentBuilder, px,
};

use super::{
    images::{Fit, Images, Layers},
    sheet::{Sheet, begins},
};
use crate::WallpaperModel;

/// The most pixels a picture is drawn with. A place that needs fewer gets the next smaller step, so it is sharp but never
/// drawn larger than it can be seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Detail {
    /// Strips and small tiles, up to about 260 points wide.
    #[default]
    Small,
    /// Cards and wall tiles, up to about 520 points.
    Medium,
    /// A display, a hovered tile, up to about 960 points.
    Large,
    /// A whole window: exactly its pixels.
    Window,
}

/// Heights in pixels. Twice as many as the place has still looks clean; more would flicker, as gpui takes no averages.
const STEPS: [u32; 10] = [90, 160, 240, 320, 480, 640, 800, 960, 1080, 1600];
const TWICE: f32 = 2.05;
/// A place that changes its size draws anew once it has rested this long.
const REST: Duration = Duration::from_millis(120);

impl Detail {
    fn most(self) -> u32 {
        match self {
            Self::Small => 320,
            Self::Medium => 640,
            Self::Large => 1080,
            Self::Window => 1600,
        }
    }

    /// `height` is how many pixels high the whole picture appears.
    pub(super) fn size(self, height: f32, aspect: f64) -> PixelSize {
        if self == Self::Window {
            return shaped(aspect, height.round().clamp(1.0, 5120.0) as u32);
        }
        let step = STEPS.into_iter().find(|step| *step as f32 >= height * 0.98).unwrap_or(self.most());
        shaped(aspect, step.min(self.most()))
    }
}

pub(super) fn shaped(aspect: f64, height: u32) -> PixelSize {
    PixelSize::new((aspect * f64::from(height)) as u32, height)
}

/// Everything a picture is asked for with.
#[derive(Clone, PartialEq)]
struct Ask {
    recipe: Option<Recipe>,
    detail: Detail,
    aspect: f64,
    keep: bool,
    fades: bool,
    priority: Priority,
    fit: Fit,
}

/// A recipe as a picture, filling the place it is put in. It is there in the first frame when it was drawn before;
/// otherwise the recipe's colours are, and it fades in over them.
#[derive(IntoElement)]
pub struct PictureView {
    id: ElementId,
    model: Entity<WallpaperModel>,
    aspect: Option<f64>,
    ask: Ask,
}

/// `id` names the place, not the picture: another recipe in the same place fades over. None shows an empty place.
pub fn picture(id: impl Into<ElementId>, model: &Entity<WallpaperModel>, recipe: impl Into<Option<Recipe>>, detail: Detail) -> PictureView {
    let ask = Ask { recipe: recipe.into(), detail, aspect: 1.0, keep: true, fades: true, priority: Priority::Visible, fit: Fit::default() };
    PictureView { id: id.into(), model: model.clone(), aspect: None, ask }
}

impl PictureView {
    /// The shape it is drawn in, width by height. Without it, the main display's.
    pub fn aspect(mut self, aspect: f64) -> Self {
        self.aspect = Some(aspect);
        self
    }

    /// Shows only this part, in shares of the picture. Without it, as much of the middle as the place has room for.
    pub fn crop(mut self, part: Rect) -> Self {
        self.ask.fit.part = part;
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.ask.fit.radius = radius;
        self
    }

    /// False: another picture is there at once, without a fade.
    pub fn fade(mut self, fades: bool) -> Self {
        self.ask.fades = fades;
        self
    }

    /// For pictures only looked at once: a fresh wall. They aren't written to disk.
    pub fn once(mut self) -> Self {
        self.ask.keep = false;
        self
    }

    /// What the pointer is on: drawn before everything else.
    pub fn now(mut self) -> Self {
        self.ask.priority = Priority::Now;
        self
    }

    /// 1 for a picture that waits for light mode: pale and with little colour. In between while that changes.
    pub fn waits(mut self, much: f32) -> Self {
        self.ask.fit.waits = much.clamp(0.0, 1.0);
        self
    }
}

/// Where a place is in what can be seen of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen {
    /// More than two screens away: it lets go of its picture, so a long page doesn't hold all of them.
    Far,
    /// Less than one screen away: drawn before it is scrolled to.
    Near,
    /// On screen, or it just was: nothing changes for a quarter of a screen more.
    Here,
}

impl Seen {
    /// `was` in between, so a place at the border doesn't come and go.
    fn at(place: Bounds<Pixels>, view: Bounds<Pixels>, was: Self) -> Self {
        let screens = |gap: Pixels, side: Pixels| f32::from(gap) / f32::from(side).max(1.0);
        let across = screens((view.left() - place.right()).max(place.left() - view.right()), view.size.width);
        let down = screens((view.top() - place.bottom()).max(place.top() - view.bottom()), view.size.height);
        match across.max(down) {
            gap if gap < 0.0 || was == Self::Here && gap < BESIDE => Self::Here,
            gap if gap < 1.0 => Self::Near,
            gap if gap > 2.0 => Self::Far,
            _ if was == Self::Here => Self::Near,
            _ => was,
        }
    }
}

/// So far beside what can be seen, in screens, a picture that was seen stays in graphics memory.
pub(super) const BESIDE: f32 = 0.25;

struct PictureState {
    seen: Seen,
    model: Entity<WallpaperModel>,
    asked: Option<Recipe>,
    /// `Recipe::stamp` of it then.
    stamp: u64,
    /// Pixels of the drawing that was asked for last.
    size: PixelSize,
    room: Option<gpui::Size<Pixels>>,
    layers: Layers,
    loading: Option<Task<()>>,
    /// A new size, and the wait until the place rests.
    settling: Option<(PixelSize, Task<()>)>,
    problem: Option<RenderError>,
    arrivals: usize,
}

impl PictureState {
    fn new(model: Entity<WallpaperModel>) -> Self {
        Self {
            seen: Seen::Here,
            model,
            asked: None,
            stamp: 0,
            size: PixelSize::new(0, 0),
            room: None,
            layers: Layers::new(FADE),
            loading: None,
            settling: None,
            problem: None,
            arrivals: 0,
        }
    }

    /// Makes sure that what is asked for is there or on its way. Does nothing before the place is known.
    fn look(&mut self, ask: &Ask, window: &Window, cx: &mut Context<Self>) {
        let Some(room) = self.room else { return };
        let Some(recipe) = ask.recipe.as_ref().filter(|_| self.seen != Seen::Far) else {
            self.layers.clear();
            self.problem = None;
            self.loading = None;
            self.settling = None;
            self.asked = None;
            return;
        };
        if let Some(lost) = self.layers.lost(window) {
            Images::forget(&lost, cx);
            self.asked = None;
        }
        let height = ask.fit.height(room, ask.aspect as f32) * window.scale_factor();
        let size = ask.detail.size(height, ask.aspect);
        let arrivals = self.model.read(cx).photo_arrivals();
        let arrived = self.problem == Some(RenderError::PhotoMissing) && arrivals != self.arrivals;
        let is_same = self.asked.as_ref() == Some(recipe) && self.stamp == recipe.stamp();
        if is_same && !arrived {
            if self.fits(size, ask.detail) {
                self.settling = None;
                return;
            }
            if !self.layers.is_empty() || self.loading.is_some() {
                return self.settle(size, ask, window.window_handle().window_id(), cx);
            }
        }
        let is_other = !is_same;
        self.arrivals = arrivals;
        (self.asked, self.stamp) = (Some(recipe.clone()), recipe.stamp());
        if is_other {
            self.problem = None;
        }
        self.load(size, ask, is_other, window.window_handle().window_id(), cx);
    }

    /// Whether the drawing there or on its way is good for this size too.
    fn fits(&self, size: PixelSize, detail: Detail) -> bool {
        let (has, wants) = (self.size.height as f32, size.height as f32);
        // The shape changed with the main display.
        let is_shape = (self.size.aspect() - size.aspect()).abs() < 0.02;
        is_shape && if detail == Detail::Window { has == wants } else { has >= wants && has <= wants * TWICE }
    }

    fn settle(&mut self, size: PixelSize, ask: &Ask, window: WindowId, cx: &mut Context<Self>) {
        if self.settling.as_ref().is_some_and(|(settling, _)| *settling == size) {
            return;
        }
        let ask = ask.clone();
        let wait = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            this.update(cx, |this, cx| {
                if let Some((_, wait)) = this.settling.take() {
                    wait.detach();
                }
                this.load(size, &ask, false, window, cx);
                cx.notify();
            })
            .ok();
        });
        self.settling = Some((size, wait));
    }

    fn load(&mut self, size: PixelSize, ask: &Ask, is_other: bool, window: WindowId, cx: &mut Context<Self>) {
        let Some(recipe) = &ask.recipe else { return };
        self.size = size;
        self.loading = None;
        self.settling = None;
        let pool = self.model.read(cx).pool.clone();
        let fades = ask.fades && !self.layers.is_empty();
        if let Some(there) = Images::known(pool.cache(), recipe, size, ask.keep, Some(window), cx) {
            self.problem = None;
            return self.layers.put(there, fades);
        }
        // Another size of it is better than nothing for the moment.
        if is_other
            && let Some(near) = nearby(size.height)
                .find_map(|height| Images::known(pool.cache(), recipe, shaped(ask.aspect, height), ask.keep, Some(window), cx))
        {
            self.layers.put(near, fades);
        }
        let priority = if self.seen == Seen::Here { ask.priority } else { Priority::Ahead };
        let pending = pool.thumbnail(recipe, size, ask.keep, priority);
        self.wait_for(pending, PictureCache::key(recipe, size), ask, cx);
    }

    fn wait_for(&mut self, pending: Pending, key: String, ask: &Ask, cx: &mut Context<Self>) {
        let (fades, is_stored) = (ask.fades, ask.keep);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let drawn = pending.get().await;
            let made = cx
                .background_executor()
                .spawn(async move { drawn.and_then(|drawn| Sheet::new(&drawn).ok_or(RenderError::TooLarge)) })
                .await;
            this.update(cx, |this, cx| {
                match made {
                    Ok(image) => {
                        let cache = this.model.read(cx).cache().clone();
                        let image = Images::keep(key, image, &cache, is_stored, cx);
                        this.problem = None;
                        let is_first = this.layers.is_empty();
                        this.layers.put(image, fades || is_first);
                    }
                    Err(RenderError::Cancelled) => {}
                    Err(problem) => {
                        this.problem = Some(problem);
                        this.layers.clear();
                    }
                }
                if let Some(task) = this.loading.take() {
                    task.detach();
                }
                cx.notify();
            })
            .ok();
        }));
    }
}

/// The other steps, the ones nearest to `height` first.
pub(super) fn nearby(height: u32) -> impl Iterator<Item = u32> {
    let mut steps = STEPS;
    steps.sort_by_key(|step| step.abs_diff(height));
    steps.into_iter()
}

impl RenderOnce for PictureView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, model, aspect, mut ask } = self;
        ask.aspect = aspect.unwrap_or_else(|| model.read(cx).main_display().size.aspect());
        let state = window
            .use_keyed_state(ElementId::NamedChild(std::sync::Arc::new(id.clone()), "picture".into()), cx, |_, _| PictureState::new(model));
        let (layers, problem, room) = state.update(cx, |state, cx| {
            state.look(&ask, window, cx);
            (state.layers.elements(ask.fit, window), state.problem.clone(), state.room)
        });
        let (fit, colors) = (ask.fit, ask.recipe.as_ref().map(Recipe::lit_colors));
        let is_first = layers.is_empty();
        let probe = probe(&state, ask, is_first);
        div()
            .id(id)
            .relative()
            .size_full()
            .overflow_hidden()
            .rounded(px(fit.radius))
            .children(ground(colors.filter(|_| problem.is_none()), fit))
            .child(probe)
            .children(layers)
            .children(problem.map(|problem| {
                let retry = move |cx: &mut App| {
                    state.update(cx, |state, cx| {
                        state.asked = None;
                        state.problem = None;
                        cx.notify();
                    });
                };
                trouble(problem, room, fit.radius, retry)
            }))
    }
}

/// Learns how much room there is. In the first frame that is only known now: what is in memory is painted right here.
fn probe(state: &Entity<PictureState>, ask: Ask, is_first: bool) -> impl IntoElement + use<> {
    let (state, fit) = (state.clone(), ask.fit);
    canvas(
        move |room, window, cx| {
            begins(window);
            let view = Bounds::new(Default::default(), window.viewport_size());
            let seen = Seen::at(room, view, state.read(cx).seen);
            state.update(cx, |state, cx| {
                if state.room == Some(room.size) && state.seen == seen {
                    return None;
                }
                let goes = state.seen == Seen::Here && seen != Seen::Here;
                Images::stir(cx);
                state.room = Some(room.size);
                state.seen = seen;
                // It stays in memory, but graphics memory is for what is on screen. Without its pixels it can't come back from
                // there, and another place may show it too.
                if goes && let Some(image) = state.layers.top().filter(|image| image.wake()) {
                    image.unload(Some(window), cx);
                }
                if state.loading.is_some() && seen == Seen::Here {
                    // Asked for ahead of time and still not there: now it can't wait behind the others.
                    state.asked = None;
                }
                state.look(&ask, window, cx);
                // The fade starts with the next frame.
                cx.notify();
                state.layers.top().filter(|_| is_first).cloned()
            })
        },
        move |room, image, window, _| {
            if let Some(image) = image {
                fit.paint(room, &image, false, window);
            }
        },
    )
    .absolute()
    .inset_0()
}

pub(super) fn rgb(color: RGB) -> Hsla {
    Rgba { r: color.r, g: color.g, b: color.b, a: 1.0 }.into()
}

/// The recipe's colours as a soft gradient: what a picture looks like before it is drawn. gpui's gradients have two stops,
/// so there are two of them.
pub(super) fn ground(colors: Option<[RGB; 5]>, fit: Fit) -> Vec<gpui::Div> {
    let sheet = || div().absolute().inset_0().rounded(px(fit.radius)).opacity(1.0 - 0.8 * fit.waits);
    let Some(colors) = colors else { return vec![sheet().bg(freshcoat_ui::theme::panel())] };
    let [dark, middle, light] = [colors[0], colors[1], colors[2]].map(rgb);
    vec![
        sheet().bg(linear_gradient(45.0, linear_color_stop(dark, 0.0), linear_color_stop(middle, 0.5))),
        sheet().bg(linear_gradient(45.0, linear_color_stop(light.opacity(0.0), 0.5), linear_color_stop(light, 1.0))),
    ]
}

/// Says that a picture isn't there and why, as far as the place has room. The whole reason is in the tip.
pub(super) fn trouble(
    problem: RenderError,
    room: Option<gpui::Size<Pixels>>,
    radius: f32,
    retry: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let (width, height) = room.map_or((0.0, 0.0), |room| (f32::from(room.width), f32::from(room.height)));
    let is_missing = problem == RenderError::PhotoMissing;
    let words = if is_missing { "Photo missing" } else { "Can't draw this" };
    let reason = problem.to_string();
    let has_words = width >= 126.0 && height >= 58.0;
    let has_all = !is_missing && width >= 250.0 && height >= 150.0;
    div()
        .id("trouble")
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .bg(freshcoat_ui::theme::panel())
        .text_color(freshcoat_ui::muted())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .child(icon(if is_missing { Icon::CloudSlash } else { Icon::Warning }, 18.0).text_color(freshcoat_ui::muted()))
        .when(has_words, |el| {
            let label = sans(text::META).whitespace_nowrap().child(words);
            el.child(if is_missing { label } else { label.text_color(freshcoat_ui::fg()).font_weight(gpui::FontWeight::MEDIUM) })
        })
        .when(has_all, |el| {
            el.child(sans(text::META).w(px(220.0)).text_center().child(reason.clone()))
                .child(div().mt(px(4.0)).child(freshcoat_ui::button("again", "Try again").small().on_click(move |_, _, cx| retry(cx))))
        })
        .when(!has_all, |el| freshcoat_ui::tipped(el, reason))
}

/// Draws a picture before a page needs it, at the size a place of `width` × `height` points will ask for. It waits in memory
/// with the pages before; the drawing stops when the task goes.
pub fn drawn(
    model: &Entity<WallpaperModel>,
    recipe: &Recipe,
    detail: Detail,
    room: gpui::Size<Pixels>,
    window: &Window,
    cx: &mut App,
) -> Task<bool> {
    let model = model.read(cx);
    let aspect = model.main_display().size.aspect();
    let size = detail.size(Fit::default().height(room, aspect as f32) * window.scale_factor(), aspect);
    let (pool, key) = (model.pool.clone(), PictureCache::key(recipe, size));
    if Images::known(pool.cache(), recipe, size, true, Some(window.window_handle().window_id()), cx).is_some() {
        return Task::ready(true);
    }
    let pending = pool.thumbnail(recipe, size, true, Priority::Ahead);
    cx.spawn(async move |cx| {
        let made = async move { Sheet::new(&pending.get().await.ok()?) };
        let Some(sheet) = cx.background_executor().spawn(made).await else { return false };
        cx.update(|cx| Images::ahead(key, sheet, pool.cache(), cx));
        true
    })
}

/// The hairline that keeps a picture's edge visible is `freshcoat_ui::picture_edge`; this is the whole thing: edge, picture,
/// and the ring when it is `chosen` (0 to 1).
pub fn framed(picture: PictureView, radius: f32, chosen: f32) -> impl IntoElement {
    div().relative().size_full().child(picture.radius(radius)).child(freshcoat_ui::picture_edge(radius, chosen))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn a_drawing_is_never_smaller_than_its_place() {
        let height = |detail: Detail, height: f32| detail.size(height, 1.6).height;
        assert_eq!(height(Detail::Small, 124.0), 160);
        assert_eq!(height(Detail::Medium, 420.0), 480);
        assert_eq!(height(Detail::Large, 700.0), 800);
        assert_eq!(height(Detail::Small, 900.0), 320);
        assert_eq!(height(Detail::Window, 1801.4), 1801);
        assert_eq!(Detail::Large.size(1000.0, 1.6), PixelSize::new(1728, 1080));
    }

    #[test]
    fn places_far_away_let_go() {
        let view = Bounds::new(point(px(0.0), px(100.0)), size(px(1000.0), px(500.0)));
        let at = |y: f32, was: Seen| Seen::at(Bounds::new(point(px(0.0), px(y)), size(px(300.0), px(200.0))), view, was);
        assert_eq!(at(200.0, Seen::Far), Seen::Here);
        assert_eq!(at(700.0, Seen::Far), Seen::Near);
        assert_eq!(at(1300.0, Seen::Near), Seen::Near);
        assert_eq!(at(1300.0, Seen::Far), Seen::Far);
        assert_eq!(at(1700.0, Seen::Near), Seen::Far);
        assert_eq!(at(-1200.0, Seen::Here), Seen::Far);
        // One that just left the screen is still painted.
        assert_eq!((at(650.0, Seen::Here), at(650.0, Seen::Near), at(750.0, Seen::Here)), (Seen::Here, Seen::Near, Seen::Near));
    }
}
