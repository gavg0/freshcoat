//! A display as it is drawn: frame, notch and picture, in any size.

use freshcoat_kit::{DisplayInfo, Recipe};
use freshcoat_model::{Detail, WallpaperModel, picture};
use freshcoat_ui::{fg, hot, motion::lerp, shadow};
use gpui::{
    App, Div, ElementId, Entity, IntoElement, ParentElement, RenderOnce, Rgba, Styled, Window, div, prelude::FluentBuilder, px, rgb,
};

/// The outside of a display, and the frame around its picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayShape {
    pub width: f32,
    pub height: f32,
    pub frame: f32,
}

impl DisplayShape {
    /// The largest one with a picture of this proportion that fits.
    pub fn fitted(aspect: f64, (width, height): (f32, f32)) -> Self {
        let frame = (width.max(height) * 0.022).clamp(3.0, 14.0);
        let aspect = aspect as f32;
        let (room, high) = ((width - 2.0 * frame).max(1.0), (height - 2.0 * frame).max(1.0));
        let inner = if room / aspect <= high { (room, room / aspect) } else { (high * aspect, high) };
        Self { width: inner.0 + 2.0 * frame, height: inner.1 + 2.0 * frame, frame }
    }

    pub fn radius(&self) -> f32 {
        self.frame + self.inner_radius()
    }

    /// Of the picture.
    pub fn inner_radius(&self) -> f32 {
        (self.width.max(self.height) * 0.022).clamp(3.0, 12.0)
    }
}

/// The frame itself. Darker than the ground, so it stands on every page.
pub fn frame_color() -> Rgba {
    rgb(0x0b_08_0b)
}

/// Fills the place it is put in, which has the size of `shape`.
#[derive(IntoElement)]
pub struct DisplayTile {
    id: ElementId,
    model: Entity<WallpaperModel>,
    recipe: Option<Recipe>,
    shape: DisplayShape,
    aspect: f64,
    has_notch: bool,
    detail: Detail,
    ring: f32,
    target: f32,
    hover: f32,
}

impl DisplayTile {
    pub fn new(
        id: impl Into<ElementId>,
        display: &DisplayInfo,
        recipe: Option<Recipe>,
        shape: DisplayShape,
        model: &Entity<WallpaperModel>,
    ) -> Self {
        Self {
            id: id.into(),
            model: model.clone(),
            recipe,
            shape,
            aspect: display.size.aspect(),
            has_notch: display.has_notch,
            detail: Detail::Large,
            ring: 0.0,
            target: 0.0,
            hover: 0.0,
        }
    }

    pub fn detail(mut self, detail: Detail) -> Self {
        self.detail = detail;
        self
    }

    /// 1: it is the chosen one.
    pub fn ring(mut self, ring: f32) -> Self {
        self.ring = ring;
        self
    }

    /// 1: what is let go now ends up here.
    pub fn target(mut self, target: f32) -> Self {
        self.target = target;
        self
    }

    pub fn hover(mut self, hover: f32) -> Self {
        self.hover = hover;
        self
    }
}

impl RenderOnce for DisplayTile {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { shape, ring, target, hover, .. } = self;
        let (radius, inner) = (shape.radius(), shape.inner_radius());
        let is_large = shape.width > 300.0;
        let strong = ring.max(target);
        let (width, notch) = (shape.width - 2.0 * shape.frame, (shape.width - 2.0 * shape.frame) * 0.186);
        let round = notch * 0.073;
        div()
            .relative()
            .size_full()
            .when(strong > 0.0, |el| {
                let by = lerp(-1.0, lerp(2.5, 4.0, target), strong);
                el.child(div().absolute().inset(px(-by)).rounded(px(radius + by.max(0.0))).bg(fg().opacity(strong)))
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(radius))
                    .bg(frame_color())
                    .border_1()
                    .border_color(fg().opacity(0.12 + 0.14 * hover))
                    .shadow(if is_large { shadow(70.0, 30.0, 0.47) } else { shadow(18.0, 8.0, 0.35) }),
            )
            .child(
                div()
                    .absolute()
                    .inset(px(shape.frame))
                    .child(picture(self.id, &self.model, self.recipe, self.detail).aspect(self.aspect).radius(inner))
                    .when(target > 0.0, |el| el.child(div().absolute().inset_0().rounded(px(inner)).bg(fg().opacity(0.14 * target))))
                    // It reaches up into the frame, so its upper corners can't be seen.
                    .when(self.has_notch, |el| {
                        let place = div().absolute().top(px(-round - 1.0)).left(px((width - notch) / 2.0)).w(px(notch));
                        el.child(place.h(px(notch * 0.156 + round + 1.0)).rounded(px(round)).bg(frame_color()))
                    }),
            )
    }
}

/// Beside what went wrong.
pub fn dot() -> Div {
    div().flex_none().size(px(7.0)).rounded_full().bg(hot())
}

/// Several displays in one row, the left one first, as large beside each other as they really are. `room` is what they may
/// take with `gap` between them. None gets smaller than `least` or higher than `most`.
pub fn beside(displays: &[DisplayInfo], (room, most, least): (f32, f32, f32), gap: f32) -> Vec<(String, DisplayShape)> {
    let mut order: Vec<&DisplayInfo> = displays.iter().collect();
    order.sort_by(|a, b| a.frame.min_x().total_cmp(&b.frame.min_x()).then(b.frame.min_y().total_cmp(&a.frame.min_y())));
    let highest = displays.iter().map(|display| display.frame.height).fold(1.0, f64::max) as f32;
    let shapes = |most: f32| -> Vec<(String, DisplayShape)> {
        let one = |display: &&DisplayInfo| {
            let height = (display.frame.height as f32 / highest * most).max(least);
            (display.id.clone(), DisplayShape::fitted(display.size.aspect(), (height * display.size.aspect() as f32, height)))
        };
        order.iter().map(one).collect()
    };
    let gaps = gap * order.len().saturating_sub(1) as f32;
    let wide = |shapes: &[(String, DisplayShape)]| shapes.iter().map(|(_, shape)| shape.width).sum::<f32>();
    let full = shapes(most);
    let share = (room - gaps).max(1.0) / wide(&full).max(1.0);
    if share >= 1.0 { full } else { shapes(most * share) }
}

#[cfg(test)]
mod tests {
    use freshcoat_kit::{PixelSize, Rect};

    use super::*;

    fn display(id: &str, x: f64, width: f64, height: f64) -> DisplayInfo {
        DisplayInfo::new(id, id, PixelSize::new(width as u32, height as u32), Rect::new(x, 0.0, width, height))
    }

    #[test]
    fn a_display_keeps_its_proportion_in_any_room() {
        for (aspect, room) in [(1.547, (540.0, 349.0)), (2.4, (540.0, 349.0)), (0.5625, (540.0, 349.0)), (1.6, (90.0, 60.0))] {
            let shape = DisplayShape::fitted(aspect, room);
            let inner = (shape.width - 2.0 * shape.frame) / (shape.height - 2.0 * shape.frame);
            assert!((f64::from(inner) - aspect).abs() < 0.01, "{aspect}: {inner}");
            assert!(shape.width <= room.0 + 0.01 && shape.height <= room.1 + 0.01);
            assert!((shape.width - room.0).abs() < 0.01 || (shape.height - room.1).abs() < 0.01, "it fills the room one way");
        }
    }

    #[test]
    fn displays_stand_in_the_order_of_the_desk_and_fit() {
        let desk = [display("mac", 0.0, 1728.0, 1117.0), display("wide", 1728.0, 3840.0, 1600.0), display("left", -2560.0, 2560.0, 1440.0)];
        let row = beside(&desk, (440.0, 90.0, 30.0), 20.0);
        assert_eq!(row.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["left", "mac", "wide"]);
        let wide = row.iter().map(|(_, shape)| shape.width).sum::<f32>() + 40.0;
        assert!(wide <= 441.0 && wide > 380.0, "{wide}");
        let height = |id: &str| row.iter().find(|(own, _)| own == id).unwrap().1.height;
        assert!(height("wide") > height("left") && height("left") > height("mac") && height("mac") >= 30.0);
        assert!(beside(&[], (440.0, 90.0, 30.0), 20.0).is_empty());
    }
}
