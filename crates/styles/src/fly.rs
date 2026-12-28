//! A picture on its way from the wall into the collection, or into a strip.

use std::time::{Duration, Instant};

use freshcoat_kit::{PictureID, Recipe};
use freshcoat_model::{Detail, WallpaperModel, picture};
use gpui::{AnyElement, Bounds, Entity, IntoElement, ParentElement, Pixels, SharedString, Styled, Window, div, point, px, size};

#[derive(Clone, Debug, PartialEq)]
pub enum To {
    Thumb(PictureID),
    Strip(u64),
}

pub struct Flight {
    pub recipe: Recipe,
    pub to: To,
    from: Bounds<Pixels>,
    late: Duration,
    /// It starts with the first frame it is drawn in.
    began: Option<Instant>,
}

/// How long one after the other when several leave together.
const APART: Duration = Duration::from_millis(26);
const LONG: Duration = Duration::from_millis(440);

impl Flight {
    pub fn new(recipe: Recipe, from: Bounds<Pixels>, to: To, order: u64) -> Self {
        Self { recipe, to, from, late: APART * order as u32, began: None }
    }

    /// 0 when it leaves, 1 when it is there.
    pub fn at(&mut self, now: Instant) -> f32 {
        let gone = now.saturating_duration_since(*self.began.get_or_insert(now)).saturating_sub(self.late);
        (gone.as_secs_f32() / LONG.as_secs_f32()).min(1.0)
    }

    /// Where it is, and how much of it is seen. Up a little first and then down in one go, so the eye gets hold of it.
    fn place(&self, t: f32, to: Bounds<Pixels>) -> (Bounds<Pixels>, f32) {
        let down = if t < 0.5 { 2.0 * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(2) / 2.0 };
        let across = 1.0 - (1.0 - t).powi(2);
        let is_strip = matches!(self.to, To::Strip(_));
        let up = if is_strip { 0.0 } else { (std::f32::consts::PI * t).sin() * -26.0 };
        let between = |from: Pixels, to: Pixels, t: f32| from + (to - from) * t;
        let (from, seen) = (self.from, if is_strip { 1.0 - down.powi(3) } else { 1.0 });
        let origin = point(between(from.left(), to.left(), across), between(from.top(), to.top(), down) + px(up));
        let own = size(between(from.size.width, to.size.width, down), between(from.size.height, to.size.height, down));
        (Bounds::new(origin, own), seen)
    }

    pub fn draw(&self, t: f32, to: Bounds<Pixels>, model: &Entity<WallpaperModel>) -> AnyElement {
        let (place, seen) = self.place(t, to);
        let id = match &self.to {
            To::Thumb(id) => format!("fly/{id}"),
            To::Strip(key) => format!("fly/{key}"),
        };
        div()
            .absolute()
            .left(place.left())
            .top(place.top())
            .w(place.size.width)
            .h(place.size.height)
            .opacity(seen)
            .child(picture(SharedString::from(id), model, self.recipe.clone(), Detail::Medium).once().radius(12.0 - 2.0 * t))
            .into_any_element()
    }
}

/// Asks for the next frame while one is on its way.
pub fn goes_on(flights: &[Flight], window: &Window) {
    if !flights.is_empty() {
        window.request_animation_frame();
    }
}
