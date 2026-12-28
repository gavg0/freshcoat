//! Names that are typed: the collection's in its own place, a picture's in a small panel over it.

use freshcoat_kit::PictureID;
use freshcoat_ui::{Field, FieldDid, Presence, SNAPPY, muted, panel, sans, space, text, text_field};
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, Point, Styled, Subscription, Window,
    div, px,
};

use crate::page::{Scene, StagePage};

pub(crate) enum What {
    Title,
    /// And where the panel stands: over this point.
    Picture(PictureID, Point<Pixels>),
}

pub(crate) struct Naming {
    pub what: What,
    pub field: Entity<Field>,
    shown: Presence,
    _heard: Subscription,
}

const WIDE: f32 = 280.0;

impl StagePage {
    pub(crate) fn is_naming_title(&self) -> bool {
        self.naming.as_ref().is_some_and(|naming| matches!(naming.what, What::Title) && naming.shown.is_shown())
    }

    pub(crate) fn name_title(&mut self, size: f32, room: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.stored(cx).map(|stored| stored.name) else { return };
        let field = cx.new(|cx| Field::new(name, window, cx).poster(size, 118.0).fit(room));
        self.name(What::Title, field, window, cx);
    }

    pub(crate) fn name_picture(&mut self, id: PictureID, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.model.read(cx).picture(&id).map(|picture| picture.name.clone()) else { return };
        let field = cx.new(|cx| Field::new(name, window, cx));
        self.name(What::Picture(id, at), field, window, cx);
    }

    fn name(&mut self, what: What, field: Entity<Field>, window: &mut Window, cx: &mut Context<Self>) {
        let heard = cx.subscribe_in(&field, window, |own, _, did: &FieldDid, window, cx| {
            match did {
                FieldDid::Change(_) => return,
                FieldDid::Done(text) => own.named(text.to_string(), cx),
                FieldDid::Cancel => {}
            }
            if let Some(naming) = &mut own.naming {
                naming.shown.show(false);
            }
            window.focus(&own.focus, cx);
            cx.notify();
        });
        field.update(cx, |field, cx| field.take(window, cx));
        self.naming = Some(Naming { what, field, shown: Presence::entering(SNAPPY), _heard: heard });
        cx.notify();
    }

    fn named(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(naming) = self.naming.as_ref().filter(|naming| naming.shown.is_shown()) else { return };
        match &naming.what {
            What::Title => {
                let id = self.id.clone();
                self.model.update(cx, |model, cx| model.rename_collection(&id, &text, cx));
            }
            What::Picture(id, _) => {
                let id = id.clone();
                self.model.update(cx, |model, cx| model.rename_picture(&id, &text, cx));
            }
        }
    }

    pub(crate) fn naming_layer(&mut self, scene: &Scene, window: &mut Window, _: &mut Context<Self>) -> Option<AnyElement> {
        let naming = self.naming.as_mut()?;
        let shown = naming.shown.now(window).min(1.0);
        if naming.shown.is_gone() {
            self.naming = None;
            return None;
        }
        let What::Picture(_, at) = &naming.what else { return None };
        let left = (f32::from(at.x) - WIDE / 2.0).clamp(24.0, (scene.frame.wide - WIDE - 24.0).max(24.0));
        let bottom = scene.frame.high - f32::from(at.y) + 10.0 - 8.0 * (1.0 - shown);
        let inside = panel()
            .strong()
            .radius(16.0)
            .p(px(space::S))
            .flex()
            .flex_col()
            .gap(px(space::XS))
            .child(sans(text::META).text_color(muted()).child("Rename"))
            .child(text_field(&naming.field));
        let el = div().absolute().left(px(left)).bottom(px(bottom)).w(px(WIDE)).occlude().opacity(shown);
        Some(el.child(div().absolute().inset_0().rounded(px(16.0)).bg(freshcoat_ui::ground())).child(inside).into_any_element())
    }
}
