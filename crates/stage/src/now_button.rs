//! The small round button on the picture the window shows, while something else is on the desktop. It does what Return does.

use freshcoat_kit::{PictureID, SunLight};
use freshcoat_ui::{Icon, Many, SNAPPY, fg, icon, panel, r, squeeze, tipped, touch, wire};
use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{
    frame::Frame,
    page::{Scene, StagePage},
    pointing::Look,
};

const SIZE: f32 = 28.0;
const INSIDE: f32 = 7.0;

pub(crate) struct NowButtons {
    tiles: Many<PictureID>,
    pub lights: Many<SunLight>,
}

impl Default for NowButtons {
    fn default() -> Self {
        Self { tiles: Many::new(SNAPPY), lights: Many::new(SNAPPY) }
    }
}

impl StagePage {
    /// From `corner` of the window.
    pub(crate) fn tile_buttons(&mut self, scene: &Scene, corner: [f32; 2], window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let kept = self.kept_tile(scene, cx);
        let own = &mut self.now_buttons.tiles;
        kept.iter().for_each(|id| own.enter(id.clone(), 0.0, 1.0));
        own.leave_others(kept.as_slice(), 0.0);
        let ids: Vec<PictureID> = own.keys().cloned().collect();
        let (from, to) = (scene.frame.left(), scene.frame.left() + scene.frame.room());
        ids.into_iter()
            .filter_map(|id| {
                let much = self.now_buttons.tiles.now(&id, window)?;
                let [left, top, wide, high] = self.tiles.place(&id, scene)?;
                let (x, y) = (left + wide - INSIDE - SIZE, top + high - INSIDE - SIZE);
                // It goes with its tile where the row fades.
                let seen = ((x - from).min(to - x - SIZE) / 24.0 + 1.0).clamp(0.0, 1.0);
                (seen > 0.0).then(|| self.now_button(Look::Picture(id), [x - corner[0], y - corner[1]], much, seen, window, cx))
            })
            .collect()
    }

    /// `parts` are the places of the chosen light, from left to right: the night has two.
    pub(crate) fn light_button(
        &mut self,
        parts: impl Fn(SunLight) -> Vec<[f32; 2]>,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let kept = self.light.filter(|light| scene.is_sun() && !self.is_dragging() && !self.is_up(&Look::Light(*light), scene, cx));
        let own = &mut self.now_buttons.lights;
        kept.iter().for_each(|light| own.enter(*light, 0.0, 1.0));
        own.leave_others(kept.as_slice(), 0.0);
        let lights: Vec<SunLight> = own.keys().copied().collect();
        lights
            .into_iter()
            .filter_map(|light| {
                let much = self.now_buttons.lights.now(&light, window)?;
                let [left, wide] = parts(light).into_iter().max_by(|a, b| a[1].total_cmp(&b[1]))?;
                let frame: Frame = scene.frame;
                let inside = INSIDE.min((wide - SIZE) / 2.0);
                let at = [left + wide - inside - SIZE, frame.floor() - INSIDE - SIZE];
                Some(self.now_button(Look::Light(light), at, much, 1.0, window, cx))
            })
            .collect()
    }

    fn now_button(
        &self,
        look: Look,
        [left, top]: [f32; 2],
        much: f32,
        seen: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id: ElementId = match &look {
            Look::Picture(id) => ElementId::Name(format!("now-{id}").into()),
            Look::Light(light) => ElementId::Name(format!("now-{}", light.title()).into()),
        };
        let (own, now) = touch(id.clone(), false, false, window, cx);
        let (scale, hover) = (much.max(0.02) * (1.0 - 0.07 * now.press), now.hover);
        let body = squeeze(scale, move || {
            let sign = icon(Icon::Return, 15.0).text_color(fg());
            let inside = div().size(r(SIZE)).flex().items_center().justify_center().rounded_full().bg(fg().opacity(0.18 * hover));
            panel().strong().radius(SIZE / 2.0 * scale).child(inside.child(sign))
        });
        let el = div().id(id).size(px(SIZE)).occlude().rounded_full().cursor_pointer().child(body);
        let el = tipped(wire(el, &own, false), "Show it now").on_click(cx.listener(move |own, _, _, cx| own.show_it(&look, cx)));
        div().absolute().left(px(left)).top(px(top)).opacity(much.clamp(0.0, 1.0) * seen).child(el).into_any_element()
    }
}
