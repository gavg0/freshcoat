//! The edge of the glass with its handle, and the drops at the right.

use freshcoat_film::grab;
use freshcoat_ui::{Icon, fg, ground, icon};
use gpui::{
    BoxShadow, Context, CursorStyle, Div, IntoElement, ParentElement, Render, Styled, Window, black, div, linear_color_stop,
    linear_gradient, point, px, white,
};

use super::{Hand, Yours, look::DROPS};
use crate::{mine::inks, words::Scale};

/// At 1440 × 900 points: how large a drop is, from one to the next, how far they hang from the right edge, and the first of them
/// from the top.
const DROP: f32 = 58.0;
const PITCH: f32 = 74.0;
const RIGHT: f32 = 93.0;
const TOP: f32 = 141.0;
const HANDLE: f32 = 64.0;
/// Below the drops, so that it never lies under one of them.
const HANDLE_AT: f32 = 0.61;
/// How wide the edge of the glass is.
const EDGE: f32 = 7.0;

/// In a small window they stay large enough to be taken.
fn unit(scale: Scale) -> f32 {
    scale.unit.max(0.7)
}

pub fn home(index: usize, scale: Scale) -> [f32; 2] {
    [scale.width - RIGHT * scale.unit, TOP * scale.unit + PITCH * unit(scale) * index as f32]
}

pub fn drop_at(at: [f32; 2], scale: Scale) -> Option<usize> {
    let far = |index: &usize| {
        let home = home(*index, scale);
        (at[0] - home[0]).hypot(at[1] - home[1])
    };
    (0..DROPS).find(|index| far(index) <= PITCH * unit(scale) / 2.0)
}

/// Where a drop falls that was only clicked.
pub fn middle(scale: Scale) -> [f32; 2] {
    [scale.width * 0.5, scale.height * 0.5]
}

/// Whether a drop that is let go there falls in. Beside its own place it goes back.
pub fn is_over_picture(at: [f32; 2], scale: Scale) -> bool {
    let is_inside = (0.0..=scale.width).contains(&at[0]) && (0.0..=scale.height).contains(&at[1]);
    is_inside && at[0] < scale.width - (RIGHT + DROP) * scale.unit
}

/// The middle of the handle, which stays in the window with the edge at its very end.
fn handle(edge: f32, scale: Scale) -> [f32; 2] {
    let side = HANDLE * unit(scale) * 0.5 + 8.0;
    [(edge * scale.width).min(scale.width - side).max(side), HANDLE_AT * scale.height]
}

pub fn is_on_edge(at: [f32; 2], edge: f32, scale: Scale) -> bool {
    let [x, y] = handle(edge, scale);
    (at[0] - edge * scale.width).abs() < 16.0 || (at[0] - x).hypot(at[1] - y) < HANDLE * unit(scale) * 0.6
}

fn shadow(far: f32, blur: f32, alpha: f32) -> BoxShadow {
    BoxShadow {
        offset: point(px(0.0), px(far)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
        color: black().opacity(alpha),
        inset: false,
    }
}

/// Something round with its middle at a place.
fn round([x, y]: [f32; 2], side: f32) -> Div {
    div().absolute().left(px(x - side / 2.0)).top(px(y - side / 2.0)).size(px(side)).rounded_full()
}

impl Yours {
    fn drop(&self, index: usize, at: [f32; 2], large: f32, lift: f32) -> Div {
        let side = DROP * unit(self.scale) * large;
        let [bright, deep] = inks(&self.look.picture(index, false).colors);
        let light = linear_gradient(150.0, linear_color_stop(bright, 0.12), linear_color_stop(deep, 0.95));
        let shadow = vec![shadow(3.0 + 7.0 * lift, 10.0 + 16.0 * lift, 0.32 + 0.1 * lift)];
        round(at, side).bg(light).border(px(1.5)).border_color(fg().opacity(0.4 + 0.25 * lift)).shadow(shadow)
    }

    fn rail(&self) -> Vec<Div> {
        let (scale, side) = (self.scale, DROP * unit(self.scale));
        let hung = self.rail.iter().enumerate().flat_map(|(index, hung)| {
            let at = home(index, scale);
            let [over, ring, there] = [&hung.over, &hung.ring, &hung.there].map(|follow| follow.at());
            let empty = (there < 0.98).then(|| round(at, side).border(px(1.5)).border_color(fg().opacity(0.35)).bg(ground().opacity(0.3)));
            let drop = (there > 0.02).then(|| self.drop(index, at, there * (1.0 + 0.09 * over), 0.35 * over).opacity(there.min(1.0)));
            // Wide enough to have the picture between it and the drop.
            let wide = side + 14.0 * unit(scale) * (2.0 - ring);
            let around = (ring > 0.01).then(|| round(at, wide).border(px(3.0 * unit(scale))).border_color(fg()).opacity(ring.min(1.0)));
            around.into_iter().chain(empty).chain(drop)
        });
        hung.collect()
    }

    fn glass_edge(&self) -> [Div; 3] {
        let (scale, edge) = (self.scale, self.edge());
        let (x, wide, over) = (edge * scale.width, EDGE * unit(scale), self.over.at());
        let strip = |left: f32, wide: f32| div().absolute().top_0().bottom_0().left(px(left)).w(px(wide));
        // At the very ends there is nothing beside it that it could lie over.
        let there = ((1.0 - edge) * 12.0).min(1.0) * (edge * 12.0).min(1.0);
        let dark =
            linear_gradient(90.0, linear_color_stop(black().opacity(0.42 * there), 0.0), linear_color_stop(black().opacity(0.0), 1.0));
        let shade = strip(x, 46.0 * unit(scale)).bg(dark);
        let half = |left: bool| {
            let (from, to) = if left { (0.35, 0.95) } else { (0.95, 0.45) };
            let light = |much: f32| linear_color_stop(white().opacity(much), if much == from { 0.0 } else { 1.0 });
            strip(if left { 0.0 } else { wide / 2.0 }, wide / 2.0).bg(linear_gradient(90.0, light(from), light(to)))
        };
        let line = strip(x - wide / 2.0, wide).opacity(0.8 + 0.2 * over).child(half(true)).child(half(false));
        let side = HANDLE * unit(scale) * (1.0 + 0.07 * over - if self.held == Some(Hand::Glass) { 0.1 } else { 0.0 });
        let arrow = |sign: Icon, beside: f32| {
            let small = side * 0.34;
            let at = [side / 2.0 + beside * side * (0.13 + 0.03 * over), side / 2.0];
            div().absolute().left(px(at[0] - small / 2.0)).top(px(at[1] - small / 2.0)).child(icon(sign, small).text_color(ground()))
        };
        let knob = round(handle(edge, scale), side).bg(fg()).shadow(vec![shadow(4.0, 18.0, 0.35)]);
        [shade, line, knob.child(arrow(Icon::ChevronLeft, -1.0)).child(arrow(Icon::ChevronRight, 1.0))]
    }

    fn cursor(&self) -> CursorStyle {
        match (self.held, self.pointer) {
            (Some(Hand::Drop(_)), _) => CursorStyle::ClosedHand,
            (Some(Hand::Glass), _) => CursorStyle::ResizeLeftRight,
            (None, Some(at)) if drop_at(at, self.scale).is_some() => CursorStyle::OpenHand,
            (None, Some(at)) if is_on_edge(at, self.edge(), self.scale) => CursorStyle::ResizeLeftRight,
            _ => CursorStyle::Arrow,
        }
    }
}

impl Render for Yours {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let told = self.told.at();
        let root = div().absolute().inset_0().overflow_hidden().opacity(told);
        if told <= 0.0 {
            return root;
        }
        let own = cx.weak_entity();
        let hand = grab(move |grab, _, cx| _ = own.update(cx, |own, cx| own.grabbed(grab, cx)));
        let falls = self.falls.iter().filter(|fall| fall.shown() > 0.0);
        let falls: Vec<Div> = falls.map(|fall| self.drop(fall.index, fall.at(), fall.large(), 1.0).opacity(fall.shown())).collect();
        root.child(hand.cursor(self.cursor())).children(self.glass_edge()).children(self.rail()).children(falls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drops_hang_apart_over_the_button_and_the_handle_never_lies_under_one() {
        for (width, height) in [(1440.0, 900.0), (1728.0, 1080.0), (900.0, 600.0), (2560.0, 1080.0), (1060.0, 700.0)] {
            let scale = Scale::new(width, height);
            let last = home(DROPS - 1, scale);
            let half = DROP * unit(scale) / 2.0;
            assert!(handle(1.0, scale)[1] - HANDLE * unit(scale) / 2.0 > last[1] + half, "{width} x {height}");
            assert!(home(0, scale)[0] + half + 8.0 < width && home(0, scale)[1] - half > 50.0, "{width} x {height}");
            for index in 0..DROPS {
                let at = home(index, scale);
                assert!(drop_at(at, scale) == Some(index) && !is_over_picture(at, scale));
            }
            assert!(drop_at(middle(scale), scale).is_none() && is_over_picture(middle(scale), scale));
        }
    }
}
