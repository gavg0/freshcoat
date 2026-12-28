//! The own mix: some shapes, what lies on top of them, and some colours. It pushes the wall down while it is open.

use std::{collections::BTreeSet, sync::Arc};

use freshcoat_kit::{
    Dice, RGB, Recipe, Style,
    styles::{MIX_SHAPES, MIX_TOPS, Wish, deal},
};
use freshcoat_model::{Detail, picture};
use freshcoat_ui::{FADE, Follow, HOVER, Many, clip, fg, look, muted, panel_title, picture_edge, tipped};
use gpui::{
    AnyElement, Context, HoverListenerMode, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window,
    div, px,
};

use crate::{opening::color, page::StylesPage};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Shapes,
    Tops,
    Colors,
}

/// So many sets of colours to choose from: one row out of the style it began with, and one of others.
const COLORS: usize = 14;
const ROW: usize = COLORS / 2;

pub struct Desk {
    pub is_open: bool,
    /// Which of each kind, by its place.
    pub on: [BTreeSet<usize>; 3],
    colors: Vec<[RGB; 5]>,
    seen: Follow,
    marks: Many<(Kind, usize)>,
    hover: Many<(Kind, usize)>,
    /// What stands for each shape and each thing on top.
    faces: [Vec<Option<Recipe>>; 2],
}

fn first(style: &Arc<Style>, wild: f32) -> Recipe {
    deal(style, 1, &mut Dice::new(4))[0].make(&Wish { hue: None, wild }).recipe
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            is_open: false,
            on: [[0, 2].into(), [1].into(), [0, 5, 7, 9].into()],
            colors: Style::mix_colors(),
            seen: Follow::new(0.0, FADE),
            marks: Many::new(FADE),
            hover: Many::new(HOVER),
            faces: Default::default(),
        }
    }
}

impl Desk {
    /// Goes on from what another style is made of: its colours, and of the rest as much as a mix has.
    pub fn begin_with(&mut self, style: &Style) {
        let (shapes, tops, colors) = style.made_of();
        self.colors.clear();
        for own in colors {
            if self.colors.len() < ROW && !self.colors.contains(own) {
                self.colors.push(*own);
            }
        }
        let own = self.colors.len();
        let others: Vec<_> = Style::mix_colors().into_iter().filter(|other| !self.colors.contains(other)).collect();
        let room = COLORS - own;
        self.colors.extend((0..room).map(|at| others[at * others.len() / room]));
        let or = |own: BTreeSet<usize>, plain: &[usize]| if own.is_empty() { plain.iter().copied().collect() } else { own };
        self.on = [
            or(MIX_SHAPES.iter().enumerate().filter(|(_, own)| shapes.contains(own)).map(|(at, _)| at).collect(), &[0]),
            or(MIX_TOPS.iter().enumerate().filter(|(_, own)| tops.contains(own)).map(|(at, _)| at).collect(), &[0]),
            (0..own).collect(),
        ];
    }

    /// What it makes, and a picture that stands for it.
    pub fn style(&self) -> Option<(Arc<Style>, Recipe)> {
        let shapes: Vec<_> = self.on[0].iter().filter_map(|at| MIX_SHAPES.get(*at).copied()).collect();
        let tops: Vec<_> = self.on[1].iter().filter_map(|at| MIX_TOPS.get(*at).copied()).collect();
        let colors: Vec<_> = self.on[2].iter().filter_map(|at| self.colors.get(*at).copied()).collect();
        let style = Arc::new(Style::mix(&shapes, &tops, &colors)?);
        let cover = first(&style, 0.2);
        Some((style, cover))
    }

    /// In or out. The last one of a kind has to stay, and this says so.
    pub fn turn(&mut self, kind: Kind, at: usize) -> Result<(), &'static str> {
        let on = &mut self.on[kind as usize];
        if on.len() == 1 && on.contains(&at) {
            return Err(if kind == Kind::Colors { "One set of colours has to stay" } else { "One of them has to stay" });
        }
        if !on.remove(&at) {
            on.insert(at);
        }
        Ok(())
    }

    fn prepare(&mut self) {
        if self.faces[0].is_empty() {
            let colors = [Style::mix_colors()[0]];
            let face = |shape, top| {
                let style = Arc::new(Style::mix(&[shape], &[top], &colors)?);
                Some(first(&style, 0.1).with_grain(0.0).with_vignette(0.0).with_seed(8.2))
            };
            self.faces = [
                MIX_SHAPES.iter().map(|shape| face(*shape, None)).collect(),
                MIX_TOPS.iter().map(|top| top.and_then(|top| face(MIX_SHAPES[0], Some(top)))).collect(),
            ];
        }
    }
}

fn title(kind: Kind, at: usize) -> String {
    match kind {
        Kind::Shapes => MIX_SHAPES[at].title().to_owned(),
        Kind::Tops => MIX_TOPS[at].map_or("Nothing", |top| top.title()).to_owned(),
        Kind::Colors => String::new(),
    }
}

impl StylesPage {
    pub(crate) fn turn_part(&mut self, kind: Kind, at: usize, cx: &mut Context<Self>) {
        match self.desk.turn(kind, at) {
            Ok(()) => self.renew_mix(cx),
            Err(words) => self.model.update(cx, |model, cx| model.show(words, cx)),
        }
    }

    /// None while there is nothing of it to see.
    pub(crate) fn desk(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.desk.seen.to(f32::from(self.desk.is_open));
        let seen = self.desk.seen.now(window);
        if seen == 0.0 && !self.desk.is_open {
            return None;
        }
        self.desk.prepare();
        let groups = [(Kind::Shapes, "Shapes", 4), (Kind::Tops, "On top", 4), (Kind::Colors, "Colours", 7)];
        let groups: Vec<AnyElement> =
            groups.map(|(kind, name, across)| self.group(kind, name, across, window, cx).into_any_element()).into();
        let row = div().absolute().top_0().left_0().right_0().h(px(self.sizes.desk)).pt(px(14.0)).px(px(self.sizes.side));
        Some(row.flex().justify_between().opacity(seen).children(groups).into_any_element())
    }

    fn group(
        &mut self,
        kind: Kind,
        name: &'static str,
        across: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (part, gap) = (self.sizes.part, 8.0);
        let width = across as f32 * part.0 + (across - 1) as f32 * gap;
        let count = if kind == Kind::Colors { COLORS } else { MIX_SHAPES.len() };
        let on = &self.desk.on[kind as usize];
        let said = match kind {
            Kind::Colors => format!("{} of {count}", on.len()),
            _ => on.iter().map(|at| title(kind, *at)).collect::<Vec<_>>().join(", "),
        };
        let head = div()
            .flex()
            .gap(px(8.0))
            .child(panel_title(name).flex_none())
            .child(freshcoat_ui::sans(freshcoat_ui::text::LABEL).flex_1().min_w_0().truncate().text_color(muted()).child(said));
        let parts: Vec<_> = (0..count).map(|at| self.part(kind, at, window, cx)).collect();
        div()
            .flex_none()
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(head)
            .child(div().flex().flex_wrap().gap(px(gap)).children(parts))
    }

    fn part(&mut self, kind: Kind, at: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let desk = &mut self.desk;
        let is_on = desk.on[kind as usize].contains(&at);
        desk.marks.to((kind, at), f32::from(is_on));
        let mark = desk.marks.now(&(kind, at), window).unwrap_or_default();
        let hover = desk.hover.now(&(kind, at), window).unwrap_or_default();
        let radius = look::STRIP_RADIUS;
        let face = match kind {
            Kind::Colors => {
                let stripes = desk.colors[at].map(|own| div().flex_1().h_full().bg(color(own)));
                clip(radius, div().size_full().flex().children(stripes)).into_any_element()
            }
            _ => match desk.faces[kind as usize][at].clone() {
                Some(face) => {
                    picture(("part", kind as usize * 100 + at), &self.model, face, Detail::Small).radius(radius).into_any_element()
                }
                None => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius))
                    .bg(freshcoat_ui::theme::panel())
                    .text_size(px(freshcoat_ui::text::META))
                    .child("None")
                    .into_any_element(),
            },
        };
        let own = div()
            .id(("mix", kind as usize * 100 + at))
            .relative()
            .flex_none()
            .w(px(self.sizes.part.0))
            .h(px(self.sizes.part.1))
            .text_color(fg())
            .child(div().size_full().opacity(0.5 + 0.5 * mark.max(hover)).child(face))
            .child(picture_edge(radius, mark))
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(move |own, on: &bool, _, cx| {
                match on {
                    true => own.desk.hover.enter((kind, at), 0.0, 1.0),
                    false => own.desk.hover.leave(&(kind, at), 0.0),
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |own, _, _, cx| own.turn_part(kind, at, cx)));
        let words = title(kind, at);
        if words.is_empty() { own.into_any_element() } else { tipped(own, words).into_any_element() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_of_each_kind_always_stays() {
        let mut desk = Desk::default();
        assert!(desk.turn(Kind::Tops, 1).is_err());
        assert!(desk.turn(Kind::Shapes, 0).is_ok() && desk.turn(Kind::Shapes, 2).is_err());
        assert!(desk.turn(Kind::Shapes, 5).is_ok() && desk.turn(Kind::Shapes, 2).is_ok());
        assert_eq!(desk.on[0], [5].into());
        let (style, cover) = desk.style().expect("a mix");
        assert_eq!((style.id.as_str(), cover.shape()), ("mix", Some(MIX_SHAPES[5])));
    }

    #[test]
    fn it_goes_on_from_every_style() {
        for style in Style::all() {
            let mut desk = Desk::default();
            desk.begin_with(style);
            assert!(desk.on.iter().all(|own| !own.is_empty()), "{}", style.name);
            assert_eq!((desk.on[2].len(), desk.colors.len()), (ROW, COLORS), "{}", style.name);
            let (mix, _) = desk.style().expect("a mix");
            assert!(mix.made_of().2.iter().all(|own| style.made_of().2.contains(own)));
        }
    }
}
