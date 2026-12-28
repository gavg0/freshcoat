//! A name that is typed right where it stands.

use freshcoat_kit::Showing;
use freshcoat_ui::{FADE, Field, FieldDid, Follow, poster};
use gpui::{AppContext, Context, Entity, SharedString, Subscription, Window};

use crate::{cover, wall::Wall};

pub(crate) struct Naming {
    pub whose: Whose,
    pub field: Entity<Field>,
    /// The name it opened with. Left untouched it isn't saved.
    start: SharedString,
    shown: Follow,
    is_done: bool,
    _heard: Subscription,
}

/// On its tile, or on the large picture.
#[derive(Clone, PartialEq)]
pub(crate) enum Whose {
    Tile(Showing),
    Look(String),
}

impl Wall {
    pub fn rename(&mut self, whose: Showing, cx: &mut Context<Self>) {
        self.memory.renaming = Some(whose);
        cx.notify();
    }

    fn wants_name(&self) -> Option<Whose> {
        let look = self.memory.look().filter(|_| self.memory.is_renaming_look).cloned().map(Whose::Look);
        look.or_else(|| self.memory.renaming.clone().map(Whose::Tile))
    }

    fn begin_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(whose) = self.wants_name() else { return };
        let model = self.model.read(cx);
        let (start, field) = match &whose {
            Whose::Tile(showing) => {
                let (Some(name), Some(place)) = (model.title_of(showing), self.hung.place(showing)) else {
                    self.memory.renaming = None;
                    return;
                };
                let (name, face) = (SharedString::from(name.to_owned()), self.face);
                (name.clone(), cx.new(|cx| cover::name_field(Field::new(name, window, cx), face, place.width)))
            }
            Whose::Look(id) => {
                let Some(picture) = model.picture(id) else { return };
                let (name, size) = (SharedString::from(picture.name.clone()), crate::look::title_size(self.sight.window) * 0.8);
                let room = (self.sight.window.width - 96.0).min(900.0) as f32;
                (name.clone(), cx.new(|cx| Field::new(name, window, cx).poster(size as f32, poster::WIDE).fit(room)))
            }
        };
        let heard = cx.subscribe_in(&field, window, |own, _, did: &FieldDid, window, cx| match did {
            FieldDid::Change(_) => cx.notify(),
            FieldDid::Done(text) => own.end_name(Some(text.clone()), window, cx),
            FieldDid::Cancel => own.end_name(None, window, cx),
        });
        field.update(cx, |field, cx| field.take(window, cx));
        let mut shown = Follow::new(0.0, FADE);
        shown.to(1.0);
        self.naming = Some(Naming { whose, field, start, shown, is_done: false, _heard: heard });
        cx.notify();
    }

    fn end_name(&mut self, name: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.naming.as_mut().filter(|naming| !naming.is_done) else { return };
        naming.is_done = true;
        naming.shown.to(0.0);
        let whose = naming.whose.clone();
        let name = name.filter(|name| *name != naming.start);
        match &whose {
            Whose::Tile(showing) if self.memory.renaming.as_ref() == Some(showing) => self.memory.renaming = None,
            Whose::Tile(_) => {}
            Whose::Look(_) => self.memory.is_renaming_look = false,
        }
        if let Some(name) = name {
            self.model.update(cx, |model, cx| match &whose {
                Whose::Tile(Showing::Collection(id)) => model.rename_collection(id, &name, cx),
                Whose::Tile(Showing::Picture(id)) | Whose::Look(id) => model.rename_picture(id, &name, cx),
            });
        }
        self.take_keys(window, cx);
        cx.notify();
    }

    /// The page has the keys again when nothing else took them.
    pub fn take_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus.clone();
        window.defer(cx, move |window, cx| {
            if window.focused(cx).is_none() {
                window.focus(&focus, cx);
            }
        });
    }

    /// Once a frame.
    pub(crate) fn follow_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wants = self.wants_name();
        let has = self.naming.as_ref().filter(|naming| !naming.is_done).map(|naming| &naming.whose);
        if wants.is_some() && wants.as_ref() != has {
            cx.defer_in(window, |own, window, cx| own.begin_name(window, cx));
        }
        if let Some(naming) = &mut self.naming {
            naming.shown.now(window);
            if naming.is_done && !naming.shown.is_moving() {
                self.naming = None;
            }
        }
    }

    /// The field over a name, and how much of it is there.
    pub(crate) fn field_of(&self, whose: &Whose) -> Option<(Entity<Field>, f32)> {
        self.naming.as_ref().filter(|naming| naming.whose == *whose).map(|naming| (naming.field.clone(), naming.shown.at()))
    }
}
