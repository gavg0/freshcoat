//! The picture in the window has scrolled out of the row: a small one of it stands at that edge and leads back.

use freshcoat_kit::PictureID;
use freshcoat_model::{Detail, picture};
use freshcoat_ui::{Presence, SNAPPY, fg, picture_edge, shadow, tipped, touch, wire};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use crate::{
    frame::{Frame, PAD},
    look::name_of,
    page::{Scene, StagePage},
    tiles::RING,
};

const RADIUS: f32 = 7.0;
/// From the row's end, so the ring has room.
const INSIDE: f32 = 5.0;

pub(crate) struct Edge {
    there: Presence,
    of: Option<PictureID>,
    /// At the right end.
    is_after: bool,
}

impl Default for Edge {
    fn default() -> Self {
        Self { there: Presence::new(false, SNAPPY), of: None, is_after: false }
    }
}

impl StagePage {
    /// The end of the row behind which a tile lies with more than half of it. True is the right one.
    pub(crate) fn lies_beyond(&self, id: &PictureID, scene: &Scene) -> Option<bool> {
        if scene.is_sun() || self.tiles.sheet.is_shown() {
            return None;
        }
        let slot = scene.all.pictures.iter().position(|other| other == id)?;
        let row = self.tiles.row(scene);
        let middle = row.left(slot as f32) + row.width / 2.0 - self.tiles.scroll.target();
        if middle < 0.0 { Some(false) } else { (middle > scene.frame.room()).then_some(true) }
    }

    pub(crate) fn way_back(
        &mut self,
        scene: &Scene,
        shown: Option<&PictureID>,
        corner: [f32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let out = shown.filter(|_| !self.is_dragging()).and_then(|id| Some((id.clone(), self.lies_beyond(id, scene)?)));
        self.edge.there.show(out.is_some());
        if let Some((id, is_after)) = out {
            (self.edge.of, self.edge.is_after) = (Some(id), is_after);
        }
        let much = self.edge.there.now(window);
        let id = self.edge.of.clone().filter(|_| much > 0.001)?;
        let model = self.model.read(cx);
        let recipe = model.picture(&id)?.recipe.clone();
        let tip = format!("Back to {}", name_of(model, &id));
        let (own, now) = touch("way-back", false, false, window, cx);
        let frame: Frame = scene.frame;
        let high = (frame.tile * 0.46).round();
        let wide = (high * 1.45).round();
        let left = if self.edge.is_after { PAD - 1.0 + frame.room() - wide - INSIDE } else { PAD - 1.0 + INSIDE };
        // It comes in from its edge.
        let left = left + if self.edge.is_after { 18.0 } else { -18.0 } * (1.0 - much);
        let top = frame.floor() - (frame.tile + high) / 2.0 - corner[1];
        let less = 2.0 * now.press;
        let face = div()
            .absolute()
            .inset(px(less))
            .child(div().absolute().inset_0().rounded(px(RADIUS)).shadow(shadow(16.0, 3.0, 1.0)))
            .child(picture("way-back-picture", &self.model, recipe, Detail::Small).radius(RADIUS))
            .when(now.hover > 0.0, |el| el.child(div().absolute().inset_0().rounded(px(RADIUS)).bg(fg().opacity(0.12 * now.hover))))
            .child(picture_edge(RADIUS, 1.0));
        let el = div().id("way-back").size_full().relative().occlude().rounded(px(RADIUS)).cursor_pointer().child(face);
        let el = tipped(wire(el, &own, false), tip).on_click(cx.listener(move |own, _, _, cx| {
            own.tiles.reveal(&id);
            cx.notify();
        }));
        debug_assert!(top >= RING - 0.5);
        let el = div().absolute().left(px(left)).top(px(top)).w(px(wide)).h(px(high)).opacity(much.clamp(0.0, 1.0)).child(el);
        Some(el.into_any_element())
    }
}
