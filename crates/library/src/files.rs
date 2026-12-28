//! Photos and videos from Finder: over the page, on a display, or asked for.

use std::path::PathBuf;

use freshcoat_kit::{Rect, Showing, Size};
use freshcoat_model::WallpaperDrag;
use freshcoat_ui::{FADE, Follow, fg, ground, sans};
use freshcoat_wall::{Filter, Piece, Sight, keep_one};
use gpui::{Context, Div, FontWeight, ParentElement, Pixels, Point, Styled, Window, div, px};

use crate::{
    layout::Layout,
    page::LibraryPage,
    sections::{Mark, Plan},
};

/// What is held over the page and not let go yet.
pub struct Held {
    /// Files are somewhere over the window.
    pub has_files: bool,
    /// They are over a collection, which takes them itself.
    pub is_over_cover: bool,
    /// What is let go now ends up on this display. The large one is named by the display it stands for.
    pub display: Option<String>,
    /// The large display is meant, not the small one of the same name.
    pub is_large: bool,
    /// Files that are being copied.
    pub copying: usize,
    pub(crate) words: Follow,
}

impl Default for Held {
    fn default() -> Self {
        let words = Follow::new(0.0, FADE);
        Self { has_files: false, is_over_cover: false, display: None, is_large: false, copying: 0, words }
    }
}

impl LibraryPage {
    /// gpui says when something comes over an element, not when it leaves the window.
    pub(crate) fn follow_drag(&mut self, cx: &mut Context<Self>) {
        if !cx.has_active_drag() {
            self.held.has_files = false;
            self.held.display = None;
        }
    }

    pub(crate) fn hold_files(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let (x, y) = (
            f64::from(at.x) - Layout::new(Size::new(self.room.0, self.room.1)).side,
            f64::from(at.y) + self.scroll.y() - f64::from(self.foot.target()),
        );
        let is_in = |place: &Rect| (place.x..place.max_x()).contains(&x) && (place.y..place.max_y()).contains(&y);
        let has = |(piece, place): &(Piece, Rect)| matches!(piece, Piece::Collection(_)) && is_in(place);
        let is_over_cover = self.plan.as_ref().is_some_and(|(.., plan)| plan.hung.pieces.iter().any(has));
        if !self.held.has_files || self.held.is_over_cover != is_over_cover {
            (self.held.has_files, self.held.is_over_cover) = (true, is_over_cover);
            cx.notify();
        }
    }

    /// Files that are let go now are kept in the library.
    pub(crate) fn keeps_files(&self) -> bool {
        self.held.has_files && self.held.display.is_none() && !self.held.is_over_cover
    }

    /// Says what happens to them where the dashed place that says it can't be seen.
    pub(crate) fn drop_words(&mut self, plan: &Plan, sight: Sight, window: &Window) -> Option<Div> {
        let is_seen = plan.place(Mark::Add).is_some_and(|place| {
            let top = place.y + sight.at.1;
            top > 0.0 && top + place.height * 0.7 < sight.window.height
        });
        self.held.words.to(f32::from(self.keeps_files() && !is_seen));
        let shown = self.held.words.now(window).clamp(0.0, 1.0);
        let words = div().px(px(20.0)).py(px(12.0)).rounded(px(14.0)).bg(ground().opacity(0.9)).text_color(fg());
        let words = words.child(sans(17.0).font_weight(FontWeight::SEMIBOLD).child("Let go to keep them in your library"));
        let line = div().absolute().left_0().right_0().bottom(px(28.0 - 10.0 * (1.0 - shown))).flex().justify_center();
        (shown > 0.0).then(|| line.opacity(shown).child(words))
    }

    pub(crate) fn hold_over_display(&mut self, display: &str, is_large: bool, is_over: bool, cx: &mut Context<Self>) {
        let is_it = self.held.display.as_deref() == Some(display) && self.held.is_large == is_large;
        if is_it != is_over {
            self.held.display = is_over.then(|| display.to_owned());
            self.held.is_large = is_large;
            cx.notify();
        }
    }

    /// Asks for photos and videos.
    pub fn ask_for_files(&mut self, cx: &mut Context<Self>) {
        let asked = self.model.read(cx).choose_photos();
        cx.spawn(async move |this, cx| {
            let files = asked.await;
            this.update(cx, |own, cx| own.take(files, cx)).ok();
        })
        .detach();
    }

    /// Everything is kept as it is. One alone is shown on top.
    pub fn take(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.held.has_files = false;
        if files.is_empty() {
            return;
        }
        self.held.copying += 1;
        let model = self.model.clone();
        let taken = model.update(cx, |model, cx| model.take_in(files, None, cx));
        cx.spawn(async move |this, cx| {
            let one = taken.await;
            // Also when the page is gone by now: what was brought isn't lost.
            let kept = one.and_then(|photo| model.update(cx, |model, cx| keep_one(&photo, model, cx)));
            this.update(cx, |own, cx| {
                own.held.copying -= 1;
                own.wall.update(cx, |wall, cx| wall.set_filter(Filter::default(), cx));
                if kept.is_some() {
                    own.pick(kept, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// All that can be read are kept, and the first one is put on there.
    pub fn take_on_display(&mut self, files: Vec<PathBuf>, display: Option<String>, cx: &mut Context<Self>) {
        (self.held.has_files, self.held.display) = (false, None);
        self.held.copying += 1;
        let model = self.model.clone();
        let photos = model.update(cx, |model, cx| model.bring_in(files, cx));
        cx.spawn(async move |this, cx| {
            let photos = photos.await;
            let kept = model.update(cx, |model, cx| {
                let all: Vec<_> = photos.iter().map(|photo| model.keep_photo(photo, cx).id).collect();
                all.into_iter().find(|id| model.picture(id).is_some()).map(Showing::Picture)
            });
            this.update(cx, |own, cx| {
                own.held.copying -= 1;
                if let Some(showing) = kept {
                    own.put_there(&showing, display.as_deref(), cx);
                }
                cx.notify();
            })
            .ok();
            model.update(cx, |model, cx| model.put_photos_down(&photos, cx));
        })
        .detach();
        cx.notify();
    }

    pub fn drop_on_display(&mut self, drag: &WallpaperDrag, display: Option<&str>, cx: &mut Context<Self>) {
        self.held.display = None;
        let showing = match drag {
            WallpaperDrag::Picture(id) => Showing::Picture(id.clone()),
            WallpaperDrag::Collection(id) => Showing::Collection(id.clone()),
        };
        self.put_there(&showing, display, cx);
    }

    fn put_there(&mut self, showing: &Showing, display: Option<&str>, cx: &mut Context<Self>) {
        if display.is_some() {
            self.choose_display(display, cx);
        }
        self.wall.update(cx, |wall, cx| wall.put_on(showing, display, cx));
        cx.notify();
    }
}
