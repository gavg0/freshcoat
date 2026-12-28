//! What stands over the picture at the bottom: its name, what to do with it, and how many were kept.

use freshcoat_kit::{EffectKind, Part};
use freshcoat_model::{tip_on, try_on};
use freshcoat_ui::{Follow, Icon, Motion, fg, ground, icon, key_cap, motion::smoothstep, poster, poster::HEIGHT, r, sans, tipped};
use gpui::{
    App, Bounds, BoxShadow, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px, size,
};

use super::{
    ShufflePage,
    learned::{self, Learned},
};
use crate::{
    TileID, Verdict, WallTile,
    actions::labelled,
    flow::{line, tells},
    paint::shade,
    touch::{Plate, plate},
};

/// At 1440 × 900 points.
const NAME: f32 = 96.0;
pub(super) const UP: f32 = 42.0;
/// What the pile and its number take at the left, so a long name stays clear of them.
const BESIDE: f32 = 288.0;
/// Between the name, what was learned and the buttons.
const UNDER_NAME: f32 = 24.0;
const UNDER_LEARNED: f32 = 26.0;
/// How far a "d" or an "l" reaches over the box of a line, of the size.
pub(super) const OVER: f32 = 0.12;

pub(super) fn buttons_high(unit: f32) -> f32 {
    (52.0 * unit).clamp(42.0, 58.0)
}

#[derive(Default)]
pub struct Foot {
    /// The last one is the picture that is there, the others go.
    names: Vec<(TileID, SharedString, Follow)>,
    bright: Option<Follow>,
    /// 0 while a panel lies where the name is.
    clear: Option<Follow>,
    learned: Learned,
}

pub struct Parts {
    pub shade: Div,
    pub words: Div,
}

impl Foot {
    /// How high the row of buttons and what stands on it reach over the bottom of the window. A notice sits right above.
    pub fn top(&self, unit: f32) -> f32 {
        let name = if !self.name_now().is_empty() { (UNDER_NAME + NAME * (HEIGHT + OVER)) * unit } else { 0.0 };
        let learned = if self.learned.is_there() { learned::HEIGHT + UNDER_LEARNED * unit } else { 0.0 };
        UP * unit + buttons_high(unit) + learned + name
    }

    pub fn name_now(&self) -> &str {
        self.names.last().map_or("", |(_, name, _)| name)
    }

    fn name(&mut self, tile: &WallTile, window: &Window) -> Vec<(SharedString, f32, bool)> {
        // A picture with words in it says it itself.
        let has_words = tile.recipe.layers.iter().any(|layer| layer.is_on && layer.kind == EffectKind::Text);
        let name = if has_words { "".into() } else { tile.name.clone() };
        if self.names.last().is_none_or(|(id, there, _)| *id != tile.id || *there != name) {
            let mut seen = Follow::new(if self.names.is_empty() { 1.0 } else { 0.0 }, Motion::Ease(0.26));
            seen.to(1.0);
            self.names.iter_mut().for_each(|(.., seen)| seen.to_with(0.0, Motion::Ease(0.12)));
            self.names.push((tile.id, name, seen));
        }
        self.names.retain(|(.., seen)| seen.target() > 0.0 || seen.is_moving());
        let names = self.names.iter_mut().map(|(_, name, seen)| (name.clone(), seen.now(window), seen.target() > 0.0));
        let mut names: Vec<_> = names.collect();
        // Two names over each other can't be read, so the new one waits for the old ones.
        let gone = 1.0 - names.iter().filter(|(.., is_now)| !is_now).map(|(_, seen, _)| *seen).fold(0.0, f32::max);
        names.iter_mut().filter(|(.., is_now)| *is_now).for_each(|(_, seen, _)| *seen *= gone * gone);
        names
    }
}

impl ShufflePage {
    /// `calm` is 0 while a hand is on the picture: then nothing stands over it.
    /// `open` is how much of the drums is there: then the name and the buttons stand at the right.
    pub(super) fn foot(&mut self, calm: f32, open: f32, window: &mut Window, cx: &mut Context<Self>) -> Parts {
        let room = self.room;
        let unit = room.unit;
        let [_, light] = self.film.light(match open < 0.5 {
            // The pile with its number, the name and the buttons.
            true => Bounds::new(point(0.05, 0.74), size(0.7, 0.24)),
            false => Bounds::new(point(0.55, 0.6), size(0.42, 0.24)),
        });
        let bright = self.foot.bright.get_or_insert(Follow::new(light, Motion::Ease(0.3)));
        // By steps, or it would go up and down with every frame.
        bright.to((light * 8.0).round() / 8.0);
        let bright = bright.now(window);
        // Beside the drums the name is higher up. On a light picture cream needs more under it.
        let high = (400.0 + (160.0 * open).max(150.0 * bright)) * unit;
        let shade = div().absolute().left_0().right_0().bottom_0().h(px(high)).opacity(calm).child(shade(
            false,
            0.42 + (0.46 + 0.06 * open) * bright,
            0.0,
        ));
        let Some(tile) = self.tile(cx) else { return Parts { shade, words: div() } };
        let widest = (room.width - 2.0 * BESIDE * unit).min(1100.0 * unit);
        let is_open = self.around.wall.read(cx).picker.is_some();
        let clear = self.foot.clear.get_or_insert(Follow::new(1.0, Motion::Ease(0.2)));
        clear.to(if is_open { 0.0 } else { 1.0 });
        let clear = clear.now(window);
        let names = self.foot.name(&tile, window);
        let closed = (1.0 - open * 2.2).clamp(0.0, 1.0);
        let side = (open > 0.4).then(|| self.side((open - 0.4) / 0.6 * calm, names.clone(), &tile, window, cx));
        let names = names.into_iter().map(|(name, seen, is_now)| {
            let way = if is_now { 1.0 } else { -1.0 };
            let row = div().absolute().inset_0().top(px(14.0 * unit * (1.0 - seen) * way)).flex().justify_center();
            row.opacity(seen).child(poster(name, NAME * unit, 118.0).fit(widest))
        });
        let names = div().relative().h(px(NAME * unit * HEIGHT)).w(px(widest)).opacity(clear).children(names);
        let own = cx.weak_entity();
        let taste = self.around.wall.read(cx).taste().clone();
        let forget = move |part, cx: &mut App| drop(own.update(cx, |own, cx| own.forget(part, cx)));
        let (open, learned) = self.foot.learned.row(&taste, widest, window, forget);
        let learned = div().occlude().h(px((learned::HEIGHT + UNDER_LEARNED * unit) * open)).opacity(open).child(learned);
        let words = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(UP * unit - 10.0 * (1.0 - calm)))
            .flex()
            .flex_col()
            .items_center()
            .opacity(calm * closed)
            .child(names.mb(px(UNDER_NAME * unit)))
            .child(learned)
            .child(self.buttons(&tile, cx));
        let words = div().absolute().inset_0().children((closed > 0.0).then_some(words)).children(side);
        Parts { shade, words }
    }

    fn forget(&mut self, part: Part, cx: &mut Context<Self>) {
        let model = self.around.model.clone();
        self.around.go(cx, |wall, cx| wall.forget(part, &model, cx));
    }

    fn buttons(&self, tile: &WallTile, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let high = buttons_high(self.room.unit);
        let is_wide = self.room.width >= 1000.0;
        let not_this = move |_, _| div().flex().items_center().gap(r(10.0)).child("Not this").when(is_wide, |el| el.child(key_cap("←")));
        let own = cx.weak_entity();
        let says = move |verdict: Verdict| {
            let own = own.clone();
            move |_: &mut Window, cx: &mut App| drop(own.update(cx, |own, cx| own.press(verdict, cx)))
        };
        let button = |plate: Plate| plate.height(high).pad(20.0);
        let around = self.around.clone();
        let studio = button(plate("studio", labelled(Icon::Sliders, "Studio"))).on_click({
            let (around, tile) = (around.clone(), tile.clone());
            move |_, cx| {
                let draft = Self::draft(&around, &tile, cx);
                around.studio(draft, cx);
            }
        });
        let look = button(plate("try-on", labelled(Icon::Eye, "Try on"))).on_click({
            let (around, tile) = (around.clone(), tile.clone());
            move |window, cx| {
                let this = around.wall.read(cx).to_try(&tile, around.model.read(cx));
                try_on(this, &around.model, window, cx);
            }
        });
        let row = div()
            .flex()
            .gap(px(if is_wide { 12.0 } else { 8.0 }))
            .child(button(plate("not-this", not_this)).tip("Gone, and less like it").on_click(says(Verdict::NotThis)))
            .child(studio)
            .child(look)
            .child(self.keep_button("keep", tile, is_wide.then_some(true), cx).dress(move |plate| plate.main().height(high).pad(20.0)));
        let page = (&self.around.model, &self.around.navigator);
        let is_calm = self.around.wall.read(cx).picker.is_none() && !self.swipe.is_held();
        tip_on("one/swipe", page, div().occlude().child(row)).shown(is_calm)
    }

    /// The pile itself is drawn with the pictures. Here is what a pointer finds, and the number beside it.
    pub(super) fn pile(&self, calm: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let unit = self.room.unit;
        let count = self.around.wall.read(cx).kept(self.around.model.read(cx)).len();
        let is_empty = count == 0;
        // It has another place beside the drums. The pictures fly there, the rest goes here and comes there.
        let (has_drums, open) = (self.room.has_drums, self.drums.open.at());
        let here = if has_drums { smoothstep(0.4, 1.0, open) } else { smoothstep(0.6, 0.1, open) };
        // Up there the shade of the bottom doesn't reach.
        let glow = || {
            let shadow = BoxShadow {
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(26.0 * unit),
                spread_radius: px(8.0 * unit),
                color: ground().opacity(0.6),
                inset: false,
            };
            div().absolute().left_0().right(px(12.0 * unit)).top_0().bottom_0().rounded(px(18.0 * unit)).shadow(vec![shadow])
        };
        let words = div()
            .absolute()
            .top(px(26.0 * unit))
            .map(|el| match has_drums {
                true => el.right_full().pr(px(12.0 * unit)).text_right(),
                false => el.left_full().pl(px(12.0 * unit)),
            })
            .whitespace_nowrap()
            .opacity(calm * here)
            .children(has_drums.then(glow))
            .child(sans(27.0 * unit).line_height(px(32.0 * unit)).font_weight(FontWeight::SEMIBOLD).child(line("count", count.to_string())))
            .child(
                sans((17.0 * unit).max(13.0))
                    .line_height(px(24.0 * unit))
                    .text_color(fg().opacity(if has_drums { 0.88 } else { 0.72 }))
                    .child("kept"),
            );
        let empty = is_empty.then(|| {
            let frame = div().absolute().left(px(42.0 * unit)).top(px(11.0 * unit)).w(px(140.0 * unit)).h(px(88.0 * unit));
            let frame = frame.rounded(px(10.0 * unit)).border_1().border_dashed().border_color(fg().opacity(0.4));
            frame.flex().items_center().justify_center().opacity(here).child(icon(Icon::ArrowRight, 18.0).text_color(fg().opacity(0.5)))
        });
        let area = div()
            .id("pile")
            .relative()
            .size_full()
            .cursor_pointer()
            .occlude()
            .on_hover(cx.listener(|own, is_over: &bool, _, cx| own.point(0, *is_over, cx)))
            .on_click(cx.listener(|own, _, _, cx| own.open_kept(cx)))
            .children(empty)
            .children((!is_empty).then_some(words))
            .child(tells(self.places.chip(crate::Picker::Kept)));
        let is_open = self.around.wall.read(cx).picker.is_some();
        if is_open {
            return area.into_any_element();
        }
        tipped(area, if is_empty { "Nothing kept yet" } else { "What you kept" }).into_any_element()
    }
}
