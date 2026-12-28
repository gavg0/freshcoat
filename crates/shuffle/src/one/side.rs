//! The name and the buttons beside the open drums, at the right.

use freshcoat_model::try_on;
use freshcoat_ui::{
    Icon, icon, key_cap, poster,
    poster::{HEIGHT, poster_fit},
    r,
};
use gpui::{Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::FluentBuilder, px};

use super::{
    ShufflePage,
    foot::{OVER, UP, buttons_high},
};
use crate::{
    Held, Verdict, WallTile,
    actions::labelled_if,
    flow::line,
    touch::{Plate, plate},
};

const NAME: f32 = 112.0;
const RIGHT: f32 = 64.0;
/// How wide things in the row are without what is around them: a sign with its word, "Shuffle", a key.
const LABELLED: f32 = 72.0;
const SHUFFLE: f32 = 54.0;
pub(super) const CAP: f32 = 34.0;

/// "Plum Pour" in two lines, as even as its words let it.
pub fn lines(name: &str) -> Vec<String> {
    let words: Vec<&str> = name.split_whitespace().collect();
    let at = (1..words.len()).min_by_key(|at| words[..*at].join(" ").len().abs_diff(words[*at..].join(" ").len()));
    match at {
        Some(at) => vec![words[..at].join(" "), words[at..].join(" ")],
        None => vec![name.to_owned()],
    }
}

impl ShufflePage {
    /// The room beside the panel.
    pub(super) fn beside(&self) -> f32 {
        self.room.width - (super::drums::PANEL + 24.0) * self.drum_unit() - self.right()
    }

    pub(super) fn right(&self) -> f32 {
        RIGHT * self.room.unit.min(self.drum_unit().max(0.4))
    }

    /// How large and how wide the name is written. Both lines are as large as the longer one can be.
    fn side_size(&self, lines: &[String]) -> (f32, f32) {
        let unit = self.room.unit;
        let room = self.beside().min(720.0 * unit);
        let fits = lines.iter().map(|line| poster_fit(line, NAME * unit, 118.0, room));
        fits.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1))).unwrap_or((NAME * unit, 118.0))
    }

    /// How high the row of buttons and the name on it reach over the bottom of the window.
    pub(super) fn side_top(&self) -> f32 {
        let unit = self.room.unit;
        let lines = lines(self.foot.name_now());
        let count = lines.iter().filter(|line| !line.is_empty()).count() as f32;
        let name = if count > 0.0 { 46.0 * unit + self.side_size(&lines).0 * (count * HEIGHT + (count - 1.0) * 0.11 + OVER) } else { 0.0 };
        UP * unit + buttons_high(unit) + name
    }

    pub(super) fn side_name(&self, name: &str) -> Div {
        let lines = lines(name);
        let (size, width) = self.side_size(&lines);
        let lines = lines.into_iter().map(|line| div().flex().justify_end().child(poster(line, size, width)));
        div().flex().flex_col().gap(px(size * 0.11)).children(lines)
    }

    pub(super) fn side_buttons(&self, tile: &WallTile, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let room = self.beside();
        let (is_wide, is_tight) = (room >= 560.0, room < 450.0);
        let high = buttons_high(self.room.unit);
        let pad = if is_tight { 12.0 } else { 20.0 };
        let shuffle =
            move |_, _| div().flex().items_center().gap(r(10.0)).child("Shuffle").when(is_wide, |el| el.child(key_cap("space").on_light()));
        let has_before = self.around.wall.read(cx).can_go_back() && !is_tight;
        let gap = if is_wide { 12.0 } else { 6.0 };
        let keep = self.keep_wide(tile, pad, is_wide, window, cx);
        let small = |count: f32| count * (high + gap);
        let has_labels = small(1.0 + f32::from(has_before))
            + 2.0 * (LABELLED + 2.0 * pad + gap)
            + keep
            + gap
            + SHUFFLE
            + 2.0 * pad
            + if is_wide { CAP + 20.0 } else { 0.0 }
            <= room;
        let own = cx.weak_entity();
        let does = move |what: fn(&mut Self, &mut Context<Self>)| {
            let own = own.clone();
            move |_: &mut Window, cx: &mut gpui::App| drop(own.update(cx, what))
        };
        let small = |id: &'static str, symbol: Icon| {
            plate(id, move |ink, _| icon(symbol, 17.0).text_color(ink)).height(high).pad((high - 19.0) / 2.0)
        };
        let other = |plate: Plate, name: &'static str| match has_labels {
            true => plate.height(high).pad(pad),
            false => plate.height(high).pad((high - 18.0) / 2.0).tip(name),
        };
        let around = self.around.clone();
        let studio = other(plate("side-studio", labelled_if(Icon::Sliders, "Studio", has_labels)), "Studio").on_click({
            let (around, tile) = (around.clone(), tile.clone());
            move |_, cx| {
                let draft = Self::draft(&around, &tile, cx);
                around.studio(draft, cx);
            }
        });
        let look = other(plate("side-try-on", labelled_if(Icon::Eye, "Try on", has_labels)), "Try on").on_click({
            let tile = tile.clone();
            move |window, cx| {
                let this = around.wall.read(cx).to_try(&tile, around.model.read(cx));
                try_on(this, &around.model, window, cx);
            }
        });
        div()
            .flex()
            .justify_end()
            .gap(px(gap))
            .child(small("close-drums", Icon::Xmark).tip("Put the drums away (esc)").on_click(does(|own, cx| own.open_drums(false, cx))))
            .when(has_before, |el| {
                el.child(small("back", Icon::Undo).tip("The one before (⌘Z)").on_click(does(|own, cx| own.take_back(cx))))
            })
            .child(studio)
            .child(look)
            .child(self.keep_button("side-keep", tile, is_wide.then_some(false), cx).dress(move |plate| plate.height(high).pad(pad)))
            .child(
                plate("side-shuffle", shuffle)
                    .main()
                    .height(high)
                    .pad(pad)
                    .tip("Turns every drum that isn't held (space)")
                    .on_click(does(|own, cx| own.press(Verdict::Next, cx))),
            )
    }

    /// Opens the drums, and says what is held while they are closed.
    pub(super) fn hold_button(&self, seen: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let wall = self.around.wall.read(cx);
        let held: Vec<Held> = Held::ALL.into_iter().filter(|part| wall.held(*part) > 0).collect();
        let label: SharedString = match held[..] {
            [] => "Hold a part".into(),
            [part] => self.drums.held_title(part, &wall.options).map_or("1 part held".into(), |title| format!("Holding {title}").into()),
            ref many => format!("{} parts held", many.len()).into(),
        };
        let (is_short, is_held) = (self.room.width < 1000.0, !held.is_empty());
        let own = cx.weak_entity();
        let button = plate("hold-a-part", move |ink, _| {
            let sign = icon(if is_held { Icon::Lock } else { Icon::LockOpen }, 16.0).text_color(ink);
            let label = (!is_short).then(|| line("what", label.clone()));
            div().flex().items_center().gap(r(9.0)).child(sign).children(label)
        });
        let button = button.height((52.0 * self.room.unit).clamp(42.0, 58.0)).pad(if is_short { 13.0 } else { 20.0 });
        let button = button
            .tip("Turn the shape, the effect or the colours alone")
            .on_click(move |_, cx| drop(own.update(cx, |own, cx| own.open_drums(true, cx))));
        div().absolute().right(px(52.0 * self.room.unit)).bottom(px(42.0 * self.room.unit)).occlude().opacity(seen).child(button)
    }

    pub(super) fn side(
        &self,
        open: f32,
        names: Vec<(SharedString, f32, bool)>,
        tile: &WallTile,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let unit = self.room.unit;
        let names = names.into_iter().map(|(name, seen, is_now)| {
            let way = if is_now { 1.0 } else { -1.0 };
            let row = div().absolute().right_0().bottom(px(-14.0 * unit * (1.0 - seen) * way));
            row.opacity(seen).child(self.side_name(&name))
        });
        div()
            .absolute()
            .right(px(self.right()))
            .bottom(px(UP * unit))
            .flex()
            .flex_col()
            .opacity(open)
            .child(div().relative().h(px(0.0)).mb(px(46.0 * unit)).children(names))
            .child(div().occlude().child(self.side_buttons(tile, window, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::lines;

    #[test]
    fn a_name_stands_in_two_even_lines() {
        assert_eq!(lines("Plum Pour"), ["Plum", "Pour"]);
        assert_eq!(lines("Deep Field 2"), ["Deep", "Field 2"]);
        assert_eq!(lines("A walk along the coast"), ["A walk along", "the coast"]);
        assert_eq!(lines("Noon"), ["Noon"]);
        assert_eq!(lines(""), [""]);
    }
}
