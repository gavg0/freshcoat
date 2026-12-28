//! Small things the walls and the pages around them are made of.

use freshcoat_kit::{Recipe, Size};
use freshcoat_model::{Detail, WallpaperModel, Wash};
pub use freshcoat_ui::dot;
use freshcoat_ui::{Follow, SNAPPY, ground, motion::smoothstep, theme::SANS};
use gpui::{
    App, Div, Entity, FontWeight, IntoElement, ParentElement, Pixels, ScrollHandle, Styled, TextRun, Window, div, linear_color_stop,
    linear_gradient, point, px,
};

pub fn pt(value: f64) -> Pixels {
    px(value as f32)
}

/// The smallest that is sharp when the picture fills this space.
pub fn sharp(room: Size, model: &Entity<WallpaperModel>, window: &Window, cx: &App) -> Detail {
    let aspect = model.read(cx).main_display().size.aspect().max(0.1);
    let pixels = room.height.max(room.width / aspect) * f64::from(window.scale_factor());
    let good = [(Detail::Small, 320.0), (Detail::Medium, 640.0), (Detail::Large, 1080.0)];
    good.into_iter().find(|(_, height)| *height >= pixels * 0.98).map_or(Detail::Window, |(detail, _)| detail)
}

/// How wide a line runs in the pages' own type.
pub fn text_width(text: &str, size: f32, weight: FontWeight, window: &Window) -> f64 {
    let run = TextRun {
        len: text.len(),
        font: gpui::Font { weight, ..gpui::font(SANS) },
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().layout_line(text, px(size), &[run], None).width).into()
}

/// The ground's colour, fading out from one edge: `stops` say how far from that edge it is how dense. A gradient in gpui has
/// two stops, so this is one for each pair, and each begins on a whole point.
pub fn fall(stops: impl IntoIterator<Item = (f32, f32)>, height: f64, from_top: bool) -> Div {
    let stops: Vec<_> = stops.into_iter().map(|(at, much)| ((f64::from(at) * height).round(), much)).collect();
    let part = |pair: &[(f64, f32)]| {
        let ((from, near), (to, far)) = (pair[0], pair[1]);
        let angle = if from_top { 180.0 } else { 0.0 };
        let fill = linear_gradient(angle, linear_color_stop(ground().opacity(near), 0.0), linear_color_stop(ground().opacity(far), 1.0));
        let part = div().absolute().left_0().right_0().h(pt(to - from)).bg(fill);
        if from_top { part.top(pt(from)) } else { part.bottom(pt(from)) }
    };
    div().absolute().left_0().right_0().h(pt(height.round())).children(stops.windows(2).map(part))
}

/// Darkens a picture towards one edge, without a visible beginning.
pub fn shade(height: f64, strength: f32, from_top: bool) -> Div {
    let stops = [(0.0, 1.0), (0.2, 0.86), (0.4, 0.58), (0.6, 0.29), (0.8, 0.08), (1.0, 0.0)];
    let shade = fall(stops.map(|(at, much)| (at, much * strength)), height, from_top);
    if from_top { shade.top_0() } else { shade.bottom_0() }
}

/// How far a page is scrolled, and where it goes by itself.
#[derive(Default)]
pub struct Scroll {
    pub handle: ScrollHandle,
    glide: Option<Follow>,
}

impl Scroll {
    pub fn y(&self) -> f64 {
        f64::from(-f32::from(self.handle.offset().y))
    }

    pub fn set(&self, y: f64) {
        self.handle.set_offset(point(px(0.0), pt(-y.max(0.0))));
    }

    pub fn go(&mut self, to: f64) {
        let mut glide = self.glide.take().unwrap_or(Follow::new(self.y() as f32, SNAPPY));
        glide.to(to.max(0.0) as f32);
        self.glide = Some(glide);
    }

    /// A wheel may have thrown it further than there is page, at either end. gpui only finds out once everything is laid out.
    pub fn hold(&self, end: f64) {
        let y = self.y();
        let held = y.clamp(0.0, end.max(0.0));
        if held != y {
            self.set(held);
        }
    }

    /// The page got longer or shorter above what is on screen: everything stays where it is seen.
    pub fn shift(&mut self, by: f64) {
        self.set(self.y() + by);
        if let Some(glide) = &mut self.glide {
            glide.shift(by as f32);
        }
    }

    /// A hand took over.
    pub fn stop(&mut self) {
        self.glide = None;
    }

    /// Before the page is laid out.
    pub fn step(&mut self, window: &Window) {
        if let Some(glide) = &mut self.glide {
            let y = glide.now(window);
            let is_moving = glide.is_moving();
            self.set(f64::from(y));
            if !is_moving {
                self.glide = None;
            }
        }
    }
}

/// How high the way under the bar is in which the page runs out.
const VEIL: f32 = 90.0;

/// Lets the page run out under the floating bar, so nothing crosses its buttons. gpui has no masks: it is the wash behind the
/// page once more, over the page, in strips that let less and less through.
pub fn veil(scrolled: f64, model: &Entity<WallpaperModel>, recipe: Option<&Recipe>, size: Size) -> Option<impl IntoElement + use<>> {
    let amount = ((scrolled - 24.0) / 90.0).clamp(0.0, 1.0) as f32;
    if amount == 0.0 {
        return None;
    }
    let edges = [0.0].into_iter().chain((15..=45).map(|at| at as f32 * 2.0)).collect::<Vec<_>>();
    let strips: Vec<_> = edges
        .windows(2)
        .map(|edge| {
            let (top, height) = (edge[0], edge[1] - edge[0]);
            let middle = top + height / 2.0;
            let through = 1.0 - amount * (1.0 - smoothstep(30.0, VEIL, middle));
            // The wash is two sheets over each other, its ground and its picture, and both get the opacity.
            let much = 1.0 - through.max(0.0).sqrt();
            let wash = Wash::new("veil", model, recipe.cloned());
            let whole = div().absolute().left_0().top(px(-top)).w(pt(size.width)).h(pt(size.height)).child(wash);
            div().absolute().left_0().right_0().top(px(top)).h(px(height)).overflow_hidden().opacity(much).child(whole)
        })
        .collect();
    Some(div().absolute().top_0().left_0().right_0().h(px(VEIL)).children(strips))
}
