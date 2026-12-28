use std::time::Duration;

use freshcoat_kit::PhotoBase;
use freshcoat_model::{PhotoPeek, crop_frame, paint, photo_part};
use freshcoat_ui::{Paint, flowing, picture_edge, slider, theme};
use gpui::{App, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, Task, Window, div, prelude::FluentBuilder, px};

use crate::{actions::Around, dock::entering};

/// What stays in view: drag the frame on the whole photo, zoom, and see it in the shape of every display.
pub struct Framing {
    around: Around,
    peek: Option<PhotoPeek>,
    /// The crop while it moves. The wall follows a little later.
    moving: Option<PhotoBase>,
    waits: Option<Task<()>>,
    _reads: Option<Task<()>>,
}

const SIDE: f32 = 216.0;

impl Framing {
    pub fn new(around: Around, cx: &mut Context<Self>) -> Self {
        cx.observe(&around.wall, |_, _, cx| cx.notify()).detach();
        cx.observe(&around.model, |_, _, cx| cx.notify()).detach();
        let photo = around.wall.read(cx).photo.as_ref().map(|photo| photo.photo.clone());
        let reads = photo.map(|photo| {
            let peek = PhotoPeek::load(&around.model, &photo, 1100, cx);
            cx.spawn(async move |this, cx| {
                let peek = peek.await;
                this.update(cx, |this, cx| {
                    this.peek = peek;
                    cx.notify();
                })
                .ok();
            })
        });
        Self { around, peek: None, moving: None, waits: None, _reads: reads }
    }

    fn photo(&self, cx: &App) -> Option<PhotoBase> {
        self.moving.clone().or_else(|| self.around.wall.read(cx).photo.as_ref().map(|photo| photo.photo.clone()))
    }

    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut PhotoBase)) {
        let Some(mut next) = self.photo(cx) else { return };
        change(&mut next);
        self.moving = Some(next);
        self.waits = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(90)).await;
            this.update(cx, |this, cx| this.commit(cx)).ok();
        }));
        cx.notify();
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
        let Some(next) = self.moving.take() else { return };
        let photo = self.around.go(cx, |wall, _| {
            wall.crop(|photo| *photo = next);
            wall.photo.clone()
        });
        self.around.model.update(cx, |model, cx| {
            model.photo_in_hand = photo;
            cx.notify();
        });
    }
}

impl Render for Framing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(photo) = self.photo(cx) else { return div() };
        let model = self.around.model.read(cx);
        let own = cx.weak_entity();
        let whole = crop_frame("whole", &self.around.model, &photo, self.peek.as_ref(), &model.main_display(), (440.0, 300.0)).on_move({
            let own = own.clone();
            move |x, y, _, cx| {
                own.update(cx, |own, cx| own.edit(cx, |photo| (photo.focus_x, photo.focus_y) = (x, y))).ok();
            }
        });
        let zoom = slider("zoom", photo.zoom, 1.0..=3.0).label("Zoom").standard(1.0).format(|zoom| format!("{zoom:.1}×"));
        let zoom = zoom.on_change(move |zoom, _, _, cx| _ = own.update(cx, |own, cx| own.edit(cx, |photo| photo.zoom = zoom)));
        let displays: Vec<_> = model.displays().to_vec();
        let dress = self.peek.as_ref().map_or_else(Paint::quiet, |peek| paint(peek.colors));
        let dress = flowing("framing-paint", dress, false, window, cx);
        let seen = if self.peek.is_some() { entering(window, cx, "parts") } else { 0.0 };
        let screens = displays.into_iter().map(|display| {
            let aspect = display.size.aspect() as f32;
            let width = SIDE.min(84.0 * aspect).round();
            let part = self.peek.as_ref().map(|peek| photo_part(peek, photo.crop(peek.aspect(), aspect), 8.0));
            let name = div().w(px(SIDE)).truncate().text_size(px(12.0)).line_height(px(16.0)).opacity(0.72).child(display.name);
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .relative()
                        .w(px(width))
                        .h(px((width / aspect).round()))
                        .rounded(px(8.0))
                        .bg(theme::panel())
                        .when_some(part, |el, part| el.child(div().size_full().opacity(seen).child(part)))
                        .child(picture_edge(8.0, 0.0)),
                )
                .child(name)
        });
        let side = div()
            .w(px(SIDE))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(zoom.paint(dress))
            .child(div().flex().flex_col().gap(px(12.0)).children(screens));
        div().id("framing").flex().items_start().gap(px(18.0)).child(whole).child(side).map(|el| div().child(el))
    }
}
