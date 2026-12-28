use std::time::Duration;

use freshcoat_kit::{Base, EffectKind, Layer, Palette, PosterLayout, Recipe, ShapeKind, ShuffleText};
use freshcoat_model::{Detail, framed, picture};
use freshcoat_ui::{Field, FieldDid, look, segmented, text_field};
use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled, Task, Window, div, px};

use super::{effects::fixed, quiet};
use crate::{actions::Around, dock::entering};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    None,
    Some,
    Own,
}

pub struct Words {
    around: Around,
    field: Entity<Field>,
    words: String,
    waits: Option<Task<()>>,
}

impl Words {
    pub fn new(around: Around, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&around.wall, |_, _, cx| cx.notify()).detach();
        let words = match &around.wall.read(cx).options.text {
            ShuffleText::Words(words) => words.clone(),
            _ => String::new(),
        };
        let field = cx.new(|cx| Field::new(words.clone(), window, cx).size(15.0).placeholder("Slow Halo", cx));
        cx.subscribe(&field, |own, _, event: &FieldDid, cx| match event {
            FieldDid::Change(text) => own.typed(text, cx),
            FieldDid::Done(text) => {
                own.words = text.to_string();
                own.waits = None;
                own.commit(cx);
            }
            FieldDid::Cancel => {
                own.words = own.field.read(cx).text(cx).to_string();
                own.waits = None;
                own.commit(cx);
            }
        })
        .detach();
        Self { around, field, words, waits: None }
    }

    fn mode(&self, cx: &gpui::App) -> Mode {
        match self.around.wall.read(cx).options.text {
            ShuffleText::Off => Mode::None,
            ShuffleText::Some => Mode::Some,
            ShuffleText::Words(_) => Mode::Own,
        }
    }

    /// The wall waits until the word is written.
    fn typed(&mut self, text: &SharedString, cx: &mut Context<Self>) {
        self.words = text.to_string();
        self.waits = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            this.update(cx, |own, cx| own.commit(cx)).ok();
        }));
        cx.notify();
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
        if self.mode(cx) == Mode::Own {
            let words = self.words.clone();
            self.around.go(cx, |wall, _| wall.change(|options| options.text = ShuffleText::Words(words)));
        }
    }

    fn poster(&self, index: usize, mode: Mode, cx: &gpui::App) -> Recipe {
        let mut recipe = ground(index);
        if let Some(photo) = &self.around.wall.read(cx).photo {
            recipe.base = Base::Photo(photo.photo.clone());
        }
        if mode == Mode::None {
            return recipe;
        }
        let layout = LAYOUTS[index];
        let own = if mode == Mode::Own && !self.words.trim().is_empty() { self.words.as_str() } else { SAMPLES[index] };
        let words = if layout == PosterLayout::Stacked { own.replace(' ', "\n") } else { own.to_owned() };
        recipe.layers.insert(0, Layer { text: Some(layout.block(Some(&words), None)), ..fixed(EffectKind::Text) });
        recipe
    }
}

const LAYOUTS: [PosterLayout; 4] = [PosterLayout::Stacked, PosterLayout::Centre, PosterLayout::Band, PosterLayout::Inverted];
const SAMPLES: [&str; 4] = ["Slow Halo", "Noon", "Low tide", "Echo"];

fn ground(index: usize) -> Recipe {
    match index {
        0 => {
            let place = [("x", 0.55), ("y", -0.05), ("size", 0.95), ("wobble", 0.16)];
            let glass = Layer { id: uuid::Uuid::from_u128(2), ..Layer::with(EffectKind::Reeded, [("count", 15.0)]) };
            Recipe::shaped(ShapeKind::Halo, place, Palette::RING.colors).with_seed(2.4).with_layers(vec![glass]).with_grain(0.12)
        }
        1 => Recipe::shaped(ShapeKind::Flame, [], Palette::PLUM.colors).with_seed(8.0).with_grain(0.2),
        2 => Recipe::shaped(ShapeKind::Drops, [], Palette::LAGOON.colors).with_seed(3.0).with_grain(0.1),
        _ => Recipe::shaped(ShapeKind::Pour, [("scale", 0.58)], Palette::IRIS.colors).with_seed(54.4258).with_grain(0.1),
    }
}

impl Render for Words {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.mode(cx);
        let own = cx.weak_entity();
        let modes = segmented("mode", ["None", "Some", "Your words"], mode as usize, move |at, window, cx| {
            own.update(cx, |own, cx| {
                let words = own.words.clone();
                own.around.go(cx, |wall, _| {
                    wall.change(|options| {
                        options.text = match at {
                            0 => ShuffleText::Off,
                            1 => ShuffleText::Some,
                            _ => ShuffleText::Words(words),
                        }
                    })
                });
                if at == 2 {
                    own.field.update(cx, |field, cx| field.take(window, cx));
                }
            })
            .ok();
        });
        let beside = match mode {
            Mode::None => quiet("Pictures only").opacity(0.62),
            Mode::Some => quiet("About one in five is a poster").opacity(0.62),
            Mode::Own => div().w_full().child(text_field(&self.field)),
        };
        let seen = entering(window, cx, ("beside", mode as usize));
        let posters = (0..4).map(|index| {
            let poster = picture(("poster", index), &self.around.model, self.poster(index, mode, cx), Detail::Small).once();
            div().relative().flex_1().h(px(92.0)).child(framed(poster, look::STRIP_RADIUS, 0.0))
        });
        div()
            .w(px(598.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .h(px(look::BUTTON))
                    .child(modes)
                    .child(div().flex_1().min_w_0().opacity(seen).child(beside)),
            )
            .child(div().flex().gap(px(10.0)).children(posters))
    }
}
