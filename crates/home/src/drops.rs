//! Files from Finder: one over the tools goes under the Studio's glass, on the wall they are kept.

use std::path::PathBuf;

use freshcoat_model::WallpaperModel;
use freshcoat_wall::keep_one;
use gpui::{App, Context, DragMoveEvent, Entity, ExternalPaths, Window};

use crate::{HomePage, Tool};

impl HomePage {
    /// Files are held over the page. Over the tools the Studio opens by itself.
    pub(crate) fn hold_files(&mut self, event: &DragMoveEvent<ExternalPaths>, cx: &mut Context<Self>) {
        let y = f32::from(event.event.position.y);
        let is_over = !self.is_covered(y, cx) && y + (self.scroll.y() as f32) < self.stage.height;
        if is_over {
            self.open_tool(Tool::Studio, cx);
        }
        if self.tools.studio.holds.is_shown() != is_over {
            self.tools.studio.holds.show(is_over);
            cx.notify();
        }
    }

    pub(crate) fn drop_files(&mut self, files: &ExternalPaths, window: &Window, cx: &mut Context<Self>) {
        let at = window.mouse_position();
        let (x, y) = (f32::from(at.x), f32::from(at.y));
        let page_y = y + self.scroll.y() as f32;
        let files = files.paths().to_vec();
        self.tools.studio.holds.show(false);
        if self.is_covered(y, cx) || page_y >= self.stage.height {
            // Pieces of the wall take what falls on them themselves.
            return keep(&self.model, files, cx);
        }
        let at = [x / self.stage.open.max(1.0), page_y / self.stage.height.max(1.0)];
        self.take_photos(files, at.map(|share| share.clamp(0.0, 1.0)), cx);
    }
}

/// Into the library as they are, a single one too.
pub(crate) fn keep(model: &Entity<WallpaperModel>, files: Vec<PathBuf>, cx: &mut App) {
    let taken = model.update(cx, |model, cx| model.take_in(files, None, cx));
    let model = model.clone();
    cx.spawn(async move |cx| {
        if let Some(photo) = taken.await {
            model.update(cx, |model, cx| keep_one(&photo, model, cx));
        }
    })
    .detach();
}
