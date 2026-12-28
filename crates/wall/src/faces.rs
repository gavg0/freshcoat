//! How a collection looks on Home and in the Library.

use std::rc::Rc;

use freshcoat_kit::{PictureID, Recipe, Size};
use freshcoat_model::{Detail, picture};
use freshcoat_ui::{Field, Icon, clip, fg, icon, motion::lerp, poster, sans, text_field, tip};
use gpui::{
    AnyElement, Context, Div, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    cover::{Look, Tile, name_size, radius},
    hung::Rows,
    missing::last_seen,
    offers::{self, Take},
    parts::{dot, pt, shade, sharp, text_width},
    tile::ring,
    wall::{Face, Wall},
};

type Named = Option<(Entity<Field>, f32)>;

/// On a whole point when it is as good as there, so what stands still has sharp edges and no seams.
fn settled(at: f64) -> f64 {
    if (at - at.round()).abs() < 0.02 { at.round() } else { at }
}

impl Wall {
    /// One picture large, a strip of the next ones under it, the name on the large one.
    pub(crate) fn home_face(&mut self, look: Look, field: Named, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Look { size, hover, drop, empty, on, .. } = look;
        let k = (size.width / 542.0).clamp(0.72, 1.3);
        let side = (22.0 * k).round();
        let front = look.plan.front(size);
        let naming = field.as_ref().map_or(0.0, |(_, shown)| *shown);
        let name = name_size(size.width);
        let foot = size.height - front.max_y() + (18.0 * k).round();

        let slot = look.cover.slots.get(look.pointed.unwrap_or(0)).cloned();
        let large = slot.and_then(|slot| Some((self.model.read(cx).recipe(&slot)?, slot.picture))).map(|(recipe, of)| {
            let own = self.shown("large", &of, Some(recipe.without_words()), &look, sharp(front.size(), &self.model, window, cx));
            clip(0.0, div().absolute().left_0().top_0().w(pt(front.width)).h(pt(front.height)).child(own))
        });
        let facts_width = look.facts.last().map_or(0.0, |(text, _)| text_width(text, 15.0, FontWeight::MEDIUM, window));
        // The name ends before what stands at the right, whichever of the two that is.
        let actions_width = if look.put > 0.5 { 134.0 } else { 38.0 };
        let signs = if on > 0.0 { 17.0 } else { 0.0 } + if look.dark > 0.0 { 22.0 } else { 0.0 };
        let room = size.width - side * 2.0 - 16.0 - (facts_width + signs).max(actions_width);
        let title = div().absolute().left(pt(side)).bottom(pt(foot)).opacity(1.0 - naming);
        let title = title.child(poster(look.cover.collection.name.clone(), name, poster::WIDE).fit(room.max(80.0) as f32));
        let line = || {
            let line = sans(15.0).absolute().right(pt(side)).bottom(pt(foot)).flex().items_center().gap(px(8.0)).whitespace_nowrap();
            line.font_weight(FontWeight::MEDIUM).text_color(fg().opacity(0.86))
        };
        let rest = (1.0 - hover) * (1.0 - drop) * (1.0 - naming);
        let facts = look.facts.iter().map(|(text, shown)| {
            line()
                .opacity(shown * rest)
                .when(look.dark > 0.0, |el| el.child(icon(Icon::Moon, 14.0).text_color(fg()).opacity(look.dark)))
                .children((on > 0.0).then(|| dot(9.0).opacity(on)))
                .child(text.clone())
        });
        let facts: Vec<_> = facts.collect();
        let dropped = (drop > 0.0).then(|| line().text_color(fg()).opacity(drop).child(look.drop_words.clone()));

        let face = div()
            .absolute()
            .inset_0()
            .bg(freshcoat_ui::ground())
            .children(large)
            .children(self.small_ones(&look, window, cx))
            .children(self.offered(&look, cx))
            .child(shade_at(front.max_y(), front.height * 0.62, 0.86 + 0.1 * hover.max(drop).max(empty)))
            .child(title)
            .children(facts)
            .children(dropped);
        let actions = (hover > 0.0 && look.is_live).then(|| {
            let place = div().absolute().right(pt(side - 8.0)).bottom(pt(foot - 6.0)).opacity(hover * (1.0 - drop));
            place.child(self.cover_actions(&look, cx))
        });
        let field = field.map(|(field, shown)| {
            let place = div().absolute().left(pt(side)).bottom(pt(foot)).w(pt(size.width - side * 2.0)).opacity(shown);
            typed(place.child(text_field(&field)))
        });
        let corner = radius(Face::Home);
        div()
            .absolute()
            .inset_0()
            .child(clip(corner, face))
            .child(edge(corner, hover))
            .children(ring(corner, look.picked.max(drop)))
            .children(field)
            .children(actions)
            .into_any_element()
    }

    /// Four pictures beside each other, the words under them.
    pub(crate) fn library_face(&mut self, look: Look, field: Named, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Look { size, hover, drop, on, dark, .. } = look;
        let high = size.height - Rows::WORDS;
        let naming = field.as_ref().map_or(0.0, |(_, shown)| *shown);
        let corner = radius(Face::Library);
        let face = div()
            .absolute()
            .inset_0()
            .bg(freshcoat_ui::ground())
            .children(self.small_ones(&look, window, cx))
            .children(self.offered(&look, cx))
            .when(hover > 0.0, |el| el.child(shade_at(high, high * 0.6, 0.55 * hover)));
        let actions = (hover > 0.0 && look.is_live).then(|| {
            let place = div().absolute().right(px(10.0)).bottom(px(10.0)).opacity(hover * (1.0 - drop));
            place.child(self.cover_actions(&look, cx))
        });
        let facts_width = look.facts.last().map_or(0.0, |(text, _)| text_width(text, 14.0, FontWeight::NORMAL, window));
        let line = || div().absolute().bottom_0().h(px(24.0)).flex().items_center().whitespace_nowrap();
        let name = sans(16.0).font_weight(FontWeight::MEDIUM).min_w_0().truncate().child(look.cover.collection.name.clone());
        let moon = (dark > 0.0).then(|| {
            let moon = div().id("moon").flex_none().opacity(dark).child(icon(Icon::Moon, 14.0).text_color(fg().opacity(0.8)));
            moon.tooltip(|_, cx| tip("Shows only its dark ones while macOS is dark").view(cx))
        });
        let left = line()
            .left_0()
            .w(pt((size.width - facts_width - 16.0).max(60.0)))
            .gap(px(8.0))
            .opacity(1.0 - naming)
            .when(on > 0.0, |el| el.child(div().w(px(lerp(-8.0, 9.0, on).max(0.0))).opacity(on).child(dot(9.0))))
            .child(name)
            .children(moon);
        let right = |text: String, shown: f32| {
            sans(14.0)
                .absolute()
                .right_0()
                .bottom_0()
                .h(px(24.0))
                .flex()
                .items_center()
                .whitespace_nowrap()
                .text_color(fg().opacity(0.66))
                .opacity(shown)
                .child(text)
        };
        let facts: Vec<_> = look.facts.iter().map(|(text, shown)| right(text.clone(), shown * (1.0 - drop) * (1.0 - naming))).collect();
        let dropped = (drop > 0.0).then(|| right(look.drop_words.clone(), drop).text_color(fg()));
        let field =
            field.map(|(field, shown)| typed(line().left_0().right_0().opacity(shown).child(div().w_full().child(text_field(&field)))));
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(pt(size.width))
                    .h(pt(high))
                    .child(clip(corner, face))
                    .child(edge(corner, hover))
                    .children(ring(corner, look.picked.max(drop)))
                    .children(actions),
            )
            .child(left)
            .children(facts)
            .children(dropped)
            .children(field)
            .into_any_element()
    }

    /// The strip on Home, all of them in the Library.
    fn small_ones(&self, look: &Look, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let (width, height) = (look.size.width, look.size.height);
        let low = look.plan.tiles.first().map_or(1.0, |tile| tile.height);
        let first = usize::from(look.plan.large.is_some());
        let is_pointed = |index: Option<usize>| look.pointed.is_none() || first == 0 || index.map(|index| index + first) == look.pointed;
        let one = |tile: &crate::moving::Seen<Tile, _>| {
            let (left, right) = (settled(tile.at.x * width), settled(tile.at.max_x() * width));
            let (above, below) = (settled(tile.at.y * height), settled(tile.at.max_y() * height));
            let recipe = self.model.read(cx).recipe(&tile.data);
            let place = div().absolute().left(pt(left)).top(pt(above)).w(pt(right - left)).h(pt(below - above));
            let inside = match &tile.key {
                // Each light is its own part of the whole picture, so the day runs over one picture.
                Tile::Light(light) => {
                    let detail = sharp(Size::new(width, low), &self.model, window, cx);
                    let whole = div().absolute().left(pt(-left)).top_0().w(pt(width)).h(pt(low));
                    whole.child(self.shown(("light", *light), &tile.data.picture, recipe, look, detail)).into_any_element()
                }
                Tile::Picture(slot) => {
                    let detail = sharp(Size::new(tile.at.width * width, tile.at.height * height), &self.model, window, cx);
                    let id = ElementId::from(format!("{}{:?}", slot.picture, slot.light));
                    self.shown(id, &slot.picture, recipe, look, detail)
                }
            };
            let much = tile.shown * if is_pointed(tile.index) { 1.0 } else { 0.55 };
            clip(0.0, place.opacity(much).child(inside)).into_any_element()
        };
        look.tiles.iter().map(one).collect()
    }

    /// What it is, or the last that is known of it when its photo is gone.
    fn shown(&self, id: impl Into<ElementId>, of: &PictureID, recipe: Option<Recipe>, look: &Look, detail: Detail) -> AnyElement {
        match recipe {
            Some(recipe) if look.cover.missing.contains(of) => last_seen(id, &self.model, recipe).into_any_element(),
            recipe => picture(id, &self.model, recipe, detail).into_any_element(),
        }
    }

    /// In an empty one: pictures nobody has seen, and a click puts one in.
    fn offered(&self, look: &Look, cx: &mut Context<Self>) -> Option<Div> {
        let (wall, id) = (cx.weak_entity(), look.id.clone());
        let take: Take = Rc::new(move |index, _, cx| _ = wall.update(cx, |own, cx| own.take_offer(&id, index, cx)));
        let height = if self.face == Face::Home { look.size.height } else { look.size.height - Rows::WORDS };
        (look.empty > 0.0).then(|| {
            let place = div().absolute().left_0().top_0().w(pt(look.size.width)).h(pt(height)).opacity(look.empty);
            place.child(offers::strip(&look.offers, &self.model, &take))
        })
    }
}

/// Darkens what is above a line.
fn shade_at(foot: f64, height: f64, strength: f32) -> Div {
    div().absolute().left_0().right_0().top(pt(foot - height)).h(pt(height)).child(shade(height, strength, false))
}

fn edge(radius: f32, hover: f32) -> Div {
    div().absolute().inset_0().rounded(px(radius)).border_1().border_color(fg().opacity(0.1 + 0.22 * hover))
}

/// The line under a name while it is typed.
fn typed(place: Div) -> Div {
    let line = div().absolute().left_0().right_0().bottom(px(-5.0)).h(px(2.0)).bg(fg().opacity(0.6));
    place.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(line)
}
