use freshcoat_kit::{Base, PhotoBase};
use freshcoat_model::{PhotoPeek, crop_frame};
use gpui::{Context, ParentElement, Styled, div};

use crate::{
    editor::{Hand, StudioEditor},
    page::StudioPage,
    plan::Plan,
    setting::{Setting, Style},
    settings::{Crop, SIDE, Section, section},
};

/// A tall photo keeps the panel short.
const MOST: f32 = 260.0;

fn edit(editor: &mut StudioEditor, key: &str, change: impl FnOnce(&mut PhotoBase)) {
    editor.drag(key, |recipe| {
        if let Base::Photo(photo) = &mut recipe.base {
            change(photo);
        }
    });
}

impl StudioPage {
    /// The whole photo, once it is read.
    pub(crate) fn peek(&mut self, photo: &PhotoBase, cx: &mut Context<Self>) -> Option<PhotoPeek> {
        let of = (photo.source.clone(), photo.frame);
        if self.settings.crop.as_ref().is_none_or(|crop| crop.of != of) {
            let loading = PhotoPeek::load(&self.model, photo, 640, cx);
            let before = self.settings.crop.take().filter(|crop| crop.of.0 == of.0).and_then(|crop| crop.peek);
            let _loading = cx.spawn(async move |this, cx| {
                let found = loading.await;
                this.update(cx, |own, cx| {
                    if let Some(crop) = &mut own.settings.crop {
                        crop.peek = found;
                        cx.notify();
                    }
                })
                .ok();
            });
            self.settings.crop = Some(Crop { of, peek: before, _loading });
        }
        self.settings.crop.as_ref().and_then(|crop| crop.peek.clone())
    }

    /// A photo's settings: the part every display shows, then closer, and which picture of a dynamic wallpaper.
    pub(crate) fn crop_sections(&mut self, photo: &PhotoBase, plan: &Plan, cx: &mut Context<Self>) -> (Option<Section>, Vec<Section>) {
        let peek = self.peek(photo, cx);
        let count = peek.as_ref().map_or(1, |peek| peek.count);
        let (model, editor, display, shown) = (self.model.clone(), self.editor.clone(), self.display(cx), self.photo_on_the_way(photo));
        let room = (plan.panel - 2.0 * SIDE, MOST);
        let frame = section(move |_, _| {
            let (moves, rests) = (editor.clone(), editor.clone());
            let frame = crop_frame("crop", &model, &shown, peek.as_ref(), &display, room)
                .on_move(move |x, y, _, cx| {
                    moves.act(cx, |editor| edit(editor, "photo.focus", |photo| (photo.focus_x, photo.focus_y) = (x, y)));
                })
                .on_done(move |_, cx| rests.act(cx, StudioEditor::rest));
            div().w_full().flex().justify_center().child(frame)
        });
        let zoom = Setting::new("zoom", "Closer", 1.0..=3.0, 1.0, Style::Percent);
        let mut rows =
            vec![self.dial("photo.zoom".into(), zoom, photo.zoom, |editor, key, value| edit(editor, key, |photo| photo.zoom = value))];
        if count > 1 {
            let inside = Setting::new("frame", "Picture inside", 1.0..=count as f32, 1.0, Style::Whole);
            rows.push(self.dial("photo.frame".into(), inside, photo.frame as f32 + 1.0, |editor, key, value| {
                edit(editor, key, |photo| photo.frame = value as i64 - 1);
            }));
        }
        (Some(frame), rows)
    }
}
