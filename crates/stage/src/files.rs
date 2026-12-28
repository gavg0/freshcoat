//! Files from Finder: macOS holds them, and they can be let go anywhere on the window.

use std::path::PathBuf;

use freshcoat_kit::SunLight;
use freshcoat_ui::{Icon, fg, ground, icon, panel, sans, text};
use gpui::{
    AnyElement, Context, ExternalPaths, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, Point, Styled, Window, div, px,
};

use crate::page::{Scene, StagePage};

impl StagePage {
    pub(crate) fn files_move(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.files.replace(at).is_none() {
            self.stand_still(cx);
        }
        cx.notify();
    }

    /// Over everything while files are over the window, so none of it keeps them from being let go.
    pub(crate) fn files_layer(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.files_shown.show(self.files.is_some());
        let much = self.files_shown.now(window);
        if much <= 0.0 {
            return None;
        }
        let words = match (scene.is_sun(), self.drop_light) {
            (true, Some(_)) if scene.is_empty() => "Let go to show it in six lights".to_owned(),
            (true, Some(light)) => format!("Let go to use it for {}", light.title()),
            _ => format!("Let go to add to {}", scene.all.name),
        };
        let pill = panel().strong().radius(14.0).px(px(18.0)).py(px(11.0)).flex().items_center().gap(px(10.0));
        let pill = pill
            .child(icon(Icon::PhotoPlus, 16.0).text_color(fg()))
            .child(sans(text::BODY).font_weight(FontWeight::MEDIUM).whitespace_nowrap().child(words));
        let el = div()
            .absolute()
            .inset_0()
            .on_drop(cx.listener(|own, files: &ExternalPaths, window, cx| own.files_drop(files.paths().to_vec(), window, cx)))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(scene.frame.over_row() + 14.0 - 8.0 * (1.0 - much)))
                    .flex()
                    .justify_center()
                    .opacity(much)
                    .child(div().relative().child(div().absolute().inset_0().rounded(px(14.0)).bg(ground())).child(pill)),
            );
        Some(el.into_any_element())
    }

    pub(crate) fn files_left(&mut self, cx: &mut Context<Self>) {
        self.files = None;
        cx.notify();
    }

    /// Files let go anywhere on the window. Not over the timeline they come in at the end.
    pub(crate) fn files_drop(&mut self, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scene) = self.scene() else { return };
        self.settle_hand(&scene, window, cx);
        let (gap, light) = (self.gap.take(), self.drop_light.take());
        self.files = None;
        self.bring(files, gap, light, cx);
        cx.notify();
    }

    pub(crate) fn bring(&mut self, files: Vec<PathBuf>, gap: Option<usize>, light: Option<SunLight>, cx: &mut Context<Self>) {
        let Some(scene) = self.scene() else { return };
        let id = self.id.clone();
        let is_sun = scene.is_sun();
        if is_sun && light.is_none() {
            // They have no place in the day yet, so you see where they went.
            self.show_photos(cx);
        }
        self.model.update(cx, |model, cx| {
            model.bring_photos(files, &id.clone(), cx, move |model, ids, cx| {
                if let (Some(light), Some(first)) = (light, ids.first()) {
                    return model.swap(light, first, &id, cx);
                }
                let count = model.collection(&id).map_or(0, |stored| model.usable(stored).pictures.len());
                ids.iter().enumerate().all(|(offset, picture)| model.place_picture(picture, &id, gap.unwrap_or(count) + offset, cx))
            });
        });
    }
}
