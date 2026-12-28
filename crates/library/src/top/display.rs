//! The large display. A click shows its picture large; what is dropped on it is put on.

use freshcoat_kit::{Rect, Size};
use freshcoat_model::WallpaperDrag;
use freshcoat_screens::{DisplayShape, DisplayTile};
use freshcoat_ui::{Follow, SNAPPY, context_menu, fg, ground, sans};
use freshcoat_wall::parts::{pt, sharp};
use gpui::{
    AnyElement, Context, CursorStyle, DragMoveEvent, ExternalPaths, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::in_window;
use crate::{layout::Layout, page::LibraryPage, shown::chosen_display};

impl LibraryPage {
    /// And how large it is in this frame.
    pub(super) fn large_display(
        &mut self,
        layout: &Layout,
        moves: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, Size) {
        let display = chosen_display(self.model.read(cx), self.shown.display.as_deref());
        let room = (layout.display.width as f32, layout.display.height as f32);
        let fitted = DisplayShape::fitted(display.size.aspect(), room);
        let size = self.top.size.get_or_insert_with(|| [fitted.width, fitted.height].map(|side| Follow::new(side, SNAPPY)));
        for (follow, to) in size.iter_mut().zip([fitted.width, fitted.height]) {
            if moves {
                follow.to(to);
            } else if follow.target() != to {
                follow.snap(to);
            }
        }
        let [width, height] = size.each_mut().map(|side| side.now(window));
        let shape = DisplayShape { width, height, frame: fitted.frame };
        let is_target = self.held.is_large && self.held.display.as_deref() == Some(&display.id);
        self.top.target.to(f32::from(is_target));
        let (target, hover) = (self.top.target.now(window).clamp(0.0, 1.0), self.top.hover.now(window));
        let place = Rect::new(layout.display.x, layout.display.y, width.into(), height.into());
        self.top.place = in_window(place, self.scroll.y());

        let sight = self.shown.sight(!self.wall.read(cx).is_look_open());
        self.top.inside.look(&sight, &display, &self.model, cx);
        let recipe = self.shown.recipe.clone().filter(|_| !self.top.inside.replaces());
        let detail = sharp(Size::new((width * 0.95).into(), (height * 0.95).into()), &self.model, window, cx);
        let tile = DisplayTile::new("large picture", &display, recipe, shape, &self.model);
        let tile = tile.detail(detail).hover(hover).target(target);
        let inside = self.top.inside.over(&sight, (shape, fitted), &display, &self.model, window, cx);
        // At the foot: what is dragged covers the middle.
        let words = (target > 0.0).then(|| {
            let label = sans(17.0).font_weight(FontWeight::SEMIBOLD).px(px(18.0)).py(px(10.0)).rounded(px(14.0));
            let label = label.bg(ground().opacity(0.82)).text_color(fg()).child("Let go to put it on");
            div().absolute().inset_0().pb(px(24.0)).flex().items_end().justify_center().opacity(target).child(label)
        });
        let has_picture = self.shown.picture().is_some() || self.shown.collection().is_some();
        let (id, page) = (display.id.clone(), cx.weak_entity());
        let menu = context_menu("menu", div().relative().w(px(width)).h(px(height)).child(tile).children(inside).children(words))
            .items(move |_, cx| page.upgrade().map(|page| page.update(cx, |own, cx| own.more(cx))).unwrap_or_default());
        let (over, filed) = (id.clone(), id);
        let el = div()
            .id("display")
            .absolute()
            .left(pt(place.x))
            .top(pt(place.y))
            .w(px(width))
            .h(px(height))
            .on_hover(cx.listener(|own, on: &bool, _, cx| {
                own.top.hover.to(f32::from(*on));
                cx.notify();
            }))
            .on_drag_move(cx.listener(move |own, event: &DragMoveEvent<WallpaperDrag>, _, cx| {
                own.hold_over_display(&over, true, event.bounds.contains(&event.event.position), cx);
            }))
            .on_drag_move(cx.listener(move |own, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                own.hold_over_display(&filed, true, event.bounds.contains(&event.event.position), cx);
            }))
            .on_drop(cx.listener(|own, drag: &WallpaperDrag, _, cx| {
                let display = own.shown.display.clone();
                own.drop_on_display(drag, display.as_deref(), cx);
            }))
            .on_drop(cx.listener(|own, files: &ExternalPaths, _, cx| {
                cx.stop_propagation();
                let display = own.shown.display.clone();
                own.take_on_display(files.paths().to_vec(), display, cx);
            }))
            .when(has_picture, |el| el.cursor(CursorStyle::PointingHand).on_click(cx.listener(|own, _, _, cx| own.open_large(cx))))
            .child(menu);
        (el.into_any_element(), Size::new(width.into(), height.into()))
    }

    /// The picture grows out of the display and goes back into it.
    pub(crate) fn open_large(&mut self, cx: &mut Context<Self>) {
        let place = self.display_in();
        match (self.shown.picture().cloned(), self.shown.collection().cloned()) {
            (Some(id), _) => self.wall.update(cx, |wall, cx| wall.open_look_from(&id, place, cx)),
            (None, Some(id)) => self.open_shown(&id, cx),
            _ => {}
        }
    }

    /// Its picture in the window: that of the bar once the display itself is out of sight.
    fn display_in(&self) -> Rect {
        let place = self.top.place;
        if place.max_y() < Layout::BAR { self.top.bar_place } else { place }
    }

    /// The page of a collection grows out of the display.
    pub(crate) fn open_shown(&mut self, id: &str, cx: &mut Context<Self>) {
        let place = self.display_in();
        self.wall.update(cx, |wall, cx| wall.open_from(id, Some(place), 14.0, cx));
    }
}
