use freshcoat_kit::{CollectionID, Mode, Picture};
use freshcoat_ui::{Field, FieldDid, Icon, StripHandle, button, drag_strip, text_field};
use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div, prelude::FluentBuilder, px};

use super::quiet;
use crate::{ShuffleWall, actions::Around, tray::kept_tile};

pub struct KeptPictures {
    around: Around,
    /// The name of a new collection, while somebody types it.
    naming: Option<Entity<Field>>,
    strip: StripHandle,
    /// The collection the strip has gone to.
    shown: Option<Option<CollectionID>>,
}

const WIDTH: f32 = 598.0;

impl KeptPictures {
    pub fn new(around: Around, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&around.wall, |_, _, cx| cx.notify()).detach();
        cx.observe(&around.model, |_, _, cx| cx.notify()).detach();
        Self { around, naming: None, strip: StripHandle::default(), shown: None }
    }

    fn name_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| Field::new("", window, cx).size(13.0).placeholder("Name", cx));
        cx.subscribe(&field, |own, _, event: &FieldDid, cx| {
            let name = match event {
                FieldDid::Change(_) => return,
                FieldDid::Cancel => "".into(),
                FieldDid::Done(name) => name.clone(),
            };
            own.naming = None;
            if !name.trim().is_empty() {
                let around = own.around.clone();
                let made = around.model.update(cx, |model, cx| model.new_collection(name.trim(), Vec::new(), Mode::Interval, cx));
                if around.model.read(cx).collection(&made.id).is_some() {
                    ShuffleWall::keep_into(&around.wall, Some(made.id), &around.model, cx);
                }
            }
            cx.notify();
        })
        .detach();
        field.update(cx, |field, cx| field.take(window, cx));
        self.naming = Some(field);
        cx.notify();
    }
}

impl Render for KeptPictures {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let into = self.around.wall.read(cx).collection.clone();
        let (wall, model) = (self.around.wall.read(cx), self.around.model.read(cx));
        let kept: Vec<Picture> = wall.kept(model).into_iter().cloned().collect();
        let names = model.collections().iter().map(|one| (Some(one.id.clone()), one.name.clone()));
        let places: Vec<_> = std::iter::once((None, "Library only".to_owned())).chain(names).collect();
        if self.shown.as_ref() != Some(&into) {
            self.strip.reveal(places.iter().position(|(id, _)| *id == into).unwrap_or(0));
            self.shown = Some(into.clone());
        }
        let empty = if wall.is_single {
            "Send a picture to the right. It lands here and in the library."
        } else {
            "Point at a picture and press return. It lands here and in the library."
        };
        let around = self.around.clone();
        let strip = drag_strip("places").track(&self.strip).items(places.len(), move |at| {
            let ((to, name), around) = (places[at].clone(), around.clone());
            button(("into", at), name).small().on(into == to).on_click(move |_, _, cx| {
                ShuffleWall::keep_into(&around.wall, to.clone(), &around.model, cx);
            })
        });
        let new = match &self.naming {
            Some(field) => div().flex_none().w(px(150.0)).child(text_field(field)).into_any_element(),
            None => {
                let own = cx.weak_entity();
                button("new", "New collection")
                    .quiet()
                    .small()
                    .icon(Icon::Plus)
                    .on_click(move |_, window, cx| drop(own.update(cx, |own, cx| own.name_one(window, cx))))
                    .into_any_element()
            }
        };
        let tiles = (!kept.is_empty()).then(|| {
            let (around, count) = (self.around.clone(), kept.len());
            let width = (count as f32 * 152.0 - 10.0).min(WIDTH);
            let strip = drag_strip("pictures").gap(10.0).pad(4.0).items(count, move |at| {
                let one = kept[at].clone();
                let name = div().w(px(142.0)).truncate().text_size(px(12.0)).line_height(px(16.0)).child(one.name.clone());
                div().flex_none().flex().flex_col().gap(px(7.0)).child(kept_tile(&around, one, (142.0, 92.0))).child(name)
            });
            div().w(px(width + 8.0)).mx(px(-4.0)).child(strip)
        });
        div()
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .when(tiles.is_none(), |el| el.child(quiet(empty).opacity(0.72)))
            .children(tiles)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .h(px(38.0))
                    .child(quiet("Keep into").flex_none().opacity(0.62))
                    .child(div().flex_1().min_w_0().child(strip))
                    .child(new),
            )
    }
}
