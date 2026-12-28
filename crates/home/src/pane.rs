//! The wall in a view of its own: while a tool's picture moves, nothing of it has to be drawn anew.

use std::rc::Rc;

use freshcoat_wall::{Hung, Sight, Wall, parts::pt};
use gpui::{Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div};

pub struct Pane {
    wall: Entity<Wall>,
    pub hung: Rc<Hung>,
    pub sight: Sight,
}

impl Pane {
    pub fn new(wall: Entity<Wall>, cx: &mut Context<Self>) -> Self {
        cx.observe(&wall, |_, _, cx| cx.notify()).detach();
        Self { wall, hung: Rc::default(), sight: Sight::default() }
    }

    /// Where it is in this frame. Scrolled or resized it is drawn anew by itself; whatever else changes says so here.
    pub fn show(&mut self, hung: &Rc<Hung>, sight: Sight) -> bool {
        let is_new = !Rc::ptr_eq(&self.hung, hung) || self.sight != sight;
        (self.hung, self.sight) = (hung.clone(), sight);
        is_new
    }
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sight = self.sight;
        let (pieces, drawn) = self.wall.update(cx, |wall, cx| (wall.pieces(sight, window, cx), wall.drawn(window, cx)));
        div().relative().w_full().h(pt(self.hung.height)).children(pieces).children(drawn)
    }
}
