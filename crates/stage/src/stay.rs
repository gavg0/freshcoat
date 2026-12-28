//! One picture or light of the collection stays although its rhythm would go on.

use freshcoat_kit::{Mode, PictureSlot, Schedule, Showing, SunLight, WallpaperCollection};
use freshcoat_model::WallpaperModel;
use freshcoat_ui::button;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

use crate::{
    look::name_of,
    page::StagePage,
    pointing::Look,
    rhythm::{quiet, row},
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stays {
    pub slot: PictureSlot,
    pub light: Option<SunLight>,
}

impl Stays {
    /// On the first display that runs `all`.
    pub fn of(all: &WallpaperCollection, model: &WallpaperModel) -> Option<Self> {
        let (own, main) = (model.on_desktop(all), model.main_display().id);
        let displays = std::iter::once(&main).chain(model.displays().iter().map(|display| &display.id));
        let showing = Showing::Collection(all.id.clone());
        let mut running = displays.filter_map(|id| model.running(Some(id))).filter(|running| running.showing == showing);
        running.find_map(|running| {
            let slot = Schedule::staying(running, &own)?.clone();
            let light = (own.mode == Mode::Sun).then(|| model.schedule().light_up(running, &own, model.now()));
            Some(Self { slot, light })
        })
    }

    pub fn is(&self, look: &Look) -> bool {
        match look {
            Look::Picture(id) => self.light.is_none() && self.slot.picture == *id,
            Look::Light(light) => self.light == Some(*light),
        }
    }

    pub fn name(&self, model: &WallpaperModel) -> String {
        self.light.map_or_else(|| name_of(model, &self.slot.picture), |light| light.title().to_owned())
    }
}

impl StagePage {
    pub(crate) fn stay_with(&mut self, look: &Look, cx: &mut Context<Self>) {
        let Some(slot) = self.scene().and_then(|scene| self.slot_of(look, &scene)) else { return };
        let light = if let Look::Light(light) = look { Some(*light) } else { None };
        let id = self.id.clone();
        self.model.update(cx, |model, cx| model.stay_with(&slot.picture, light, &id, cx));
        (self.pinned, self.light) = (None, None);
        cx.notify();
    }

    /// Everywhere this collection runs.
    pub(crate) fn go_on(&mut self, cx: &mut Context<Self>) {
        let showing = Showing::Collection(self.id.clone());
        self.model.update(cx, |model, cx| {
            let displays: Vec<String> = model.displays().iter().map(|display| display.id.clone()).collect();
            for display in displays {
                if model.stays(Some(&display)) && model.running(Some(&display)).is_some_and(|running| running.showing == showing) {
                    model.go_on(Some(&display), cx);
                }
            }
        });
        cx.notify();
    }

    /// In place of the rhythm while it waits.
    pub(crate) fn stays_part(&self, name: &str, cx: &mut Context<Self>) -> AnyElement {
        row()
            .gap(px(14.0))
            .child(quiet(div().max_w(px(320.0)).truncate().child(format!("Stays on {name}"))))
            .child(button("go-on", "Go on").small().on_click(cx.listener(|own, _, _, cx| own.go_on(cx))))
            .into_any_element()
    }
}
