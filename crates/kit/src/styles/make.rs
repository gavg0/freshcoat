//! From a style to a picture.

use std::sync::Arc;

use uuid::Builder;

use super::{
    Body, Glass, Hue, Parts, Span, Style, Top,
    colour::{apart, around, hue_of, on_dark, tinted, turned},
    names,
};
use crate::{
    catalog::{Param, ParamStyle},
    effects::EffectKind,
    palette::RGB,
    random::{Dice, RandomNumberGenerator},
    recipe::{Base, Layer, Recipe, Values},
    shapes::ShapeKind,
};

/// What stays the same about a picture while its colour or how wild it is changes: where the dice begin, and its colours.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub style: Arc<Style>,
    dice: u64,
    pub(super) own: [RGB; 5],
}

/// What somebody asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    pub hue: Option<Hue>,
    /// 0 is calm, 1 is wild.
    pub wild: f32,
}

impl Default for Wish {
    fn default() -> Self {
        Self { hue: None, wild: Self::MIDDLE }
    }
}

impl Wish {
    /// Here every slider has just the range its style gives it.
    pub const MIDDLE: f32 = 0.35;
    /// From here on the calm shapes start to turn.
    const TURNS: f32 = 0.66;
}

/// A picture nobody has kept yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub recipe: Recipe,
    noun: String,
    lot: f32,
}

impl Made {
    /// The first name for it that isn't taken.
    pub fn name(&self, is_taken: impl Fn(&str) -> bool) -> String {
        names::name(&self.recipe, &self.noun, self.lot, is_taken)
    }
}

/// So many cards. No colours come again until all of the style have been there.
pub fn deal(style: &Arc<Style>, count: usize, dice: &mut Dice) -> Vec<Card> {
    let mut bag = Vec::new();
    let mut card = || {
        if bag.is_empty() {
            bag = dice.shuffled(&style.colors);
        }
        Card { style: style.clone(), dice: dice.next(), own: bag.pop().unwrap_or(crate::Palette::BONE.colors) }
    };
    (0..count).map(|_| card()).collect()
}

impl Card {
    /// The same throw of the dice in another style, `at` the place it has among the others.
    pub fn restyled(&self, style: &Arc<Style>, at: usize) -> Self {
        let own = if style.colors.contains(&self.own) { self.own } else { style.colors[at % style.colors.len()] };
        Self { style: style.clone(), dice: self.dice, own }
    }

    /// The same card and the same wish always give the same picture.
    pub fn make(&self, wish: &Wish) -> Made {
        // Everything is thrown in one order whatever was wished for, so a wish changes only what it is about.
        let mut dice = Dice::new(self.dice);
        let (body, top) = self.parts(&mut dice);
        let wild = wish.wild.clamp(0.0, 1.0);
        let values = throw(body.shape.params(), &body.spans, wild, &mut dice);
        let seed = (dice.float(1.0..=60.0) * 100.0).round() / 100.0;
        let bends = dice.float(0.0..=1.0);
        let side = if dice.flag() { 1.0 } else { -1.0 };
        let lot = dice.float(0.0..=0.999);
        let mut layer = |glass: &Glass| Layer {
            id: Builder::from_random_bytes(((u128::from(dice.next()) << 64) | u128::from(dice.next())).to_le_bytes()).into_uuid(),
            values: throw(glass.kind.params(), &glass.spans, wild, &mut dice),
            characters: glass.characters.clone(),
            ..Layer::new(glass.kind)
        };
        // The one that isn't always there comes first, or the others would be thrown differently without it.
        let turn = layer(&Glass { kind: EffectKind::Swirl, spans: Vec::new(), characters: None });
        let mut layers: Vec<_> = top.layers.iter().map(&mut layer).collect();
        let has_turn = layers.iter().any(|layer| layer.kind == EffectKind::Swirl);
        if wild > Wish::TURNS && bends < 0.7 && body.shape != ShapeKind::Terrain && !has_turn {
            let values = [
                ("amount", side * (wild - Wish::TURNS) * 2.2),
                ("size", 0.5 + bends * 0.7),
                ("x", (bends - 0.35) * 1.6),
                ("y", (lot - 0.5) * 0.7),
            ];
            layers.insert(0, Layer { values: crate::recipe::values(values), ..turn });
        }
        let colors = self.colors(wish.hue, wild, &mut dice);
        let colors = if is_seen(body.shape, &values, &colors) { colors } else { on_dark(&colors) };
        let is_print = layers.iter().any(|layer| layer.kind.is_print());
        let recipe = Recipe { light: body.light.filter(|_| wish.hue.is_none()), ..Recipe::new(Base::Shape(body.shape, values), colors) };
        let recipe = recipe.with_seed(seed).with_layers(layers).with_vignette(body.vignette);
        let recipe = recipe.with_grain(if is_print { body.grain.min(0.04) } else { body.grain });
        let noun = match self.style.noun.as_str() {
            "" => names::noun(body.shape.title()).unwrap_or_else(|| "Picture".to_owned()),
            own => own.to_owned(),
        };
        Made { recipe, noun, lot }
    }

    fn parts(&self, dice: &mut Dice) -> (Body, Top) {
        let lots = (dice.float(0.0..=1.0), dice.float(0.0..=1.0));
        match &self.style.parts {
            Parts::Pairs(pairs) => pairs[((lots.0 * pairs.len() as f32) as usize).min(pairs.len() - 1)].clone(),
            Parts::Free(bodies, tops) => {
                let body = weighted(bodies, |body| body.weight, lots.0).clone();
                let top = weighted(tops, |top| top.weight, lots.1).clone();
                let top = if body.is_bare { Top { layers: Vec::new(), ..top } } else { top };
                (body, top)
            }
        }
    }

    /// One of the style's own sets, or that turned to the colour somebody asks for: every style comes in every colour.
    fn colors(&self, hue: Option<Hue>, wild: f32, dice: &mut Dice) -> [RGB; 5] {
        /// So far from a colour a set still counts as it.
        const FITS: f32 = 30.0;
        let (off, other) = (dice.float(-1.0..=1.0), dice.float(0.0..=0.999));
        let Some(hue) = hue else { return turned(&self.own, off * self.style.drift * (0.5 + wild * 1.5), 1.0) };
        let wanted = hue.degrees();
        let is_it = |colors: &&[RGB; 5]| match (hue_of(colors), wanted) {
            (None, None) => true,
            (Some(own), Some(wanted)) => apart(own, wanted) < FITS,
            _ => false,
        };
        let fits: Vec<_> = self.style.colors.iter().filter(is_it).collect();
        let from = fits.get((other * fits.len() as f32) as usize).map_or(&self.own, |found| *found);
        match (wanted, hue_of(from)) {
            (None, None) => *from,
            (None, Some(_)) => turned(from, 0.0, 0.1),
            (Some(_), Some(own)) => around(from, own, hue, off * (6.0 + wild * 14.0)),
            // Grey ones get a breath of it.
            (Some(wanted), None) => tinted(from, wanted),
        }
    }
}

/// Thin lines and points are gone on a ground that is as light as they are, and points only ever make it lighter.
fn is_seen(shape: ShapeKind, values: &Values, colors: &[RGB; 5]) -> bool {
    let [ground, _, low, middle, high] = colors.map(|color| color.lab()[0]);
    match shape {
        ShapeKind::Terrain => {
            let apart = (low + middle + high) / 3.0 - ground;
            let is_drawn_in_points = values.get("draw").is_none_or(|draw| *draw < 0.5);
            if is_drawn_in_points { ground < 0.42 && apart > 0.2 } else { apart.abs() > 0.22 }
        }
        ShapeKind::Lines => (high - ground).abs() > 0.3,
        _ => true,
    }
}

fn weighted<T>(all: &[T], weight: impl Fn(&T) -> f32, lot: f32) -> &T {
    let mut left = lot * all.iter().map(&weight).sum::<f32>();
    all.iter()
        .find(|one| {
            left -= weight(one);
            left <= 0.0
        })
        .unwrap_or(&all[0])
}

/// Calm keeps to the quiet end of every range, wild goes to the other one and a little past it.
fn throw(params: &'static [Param], spans: &[Span], wild: f32, dice: &mut Dice) -> Values {
    let one = |param: &'static Param| {
        let (_, from, to) =
            spans.iter().find(|(id, ..)| *id == param.id).copied().unwrap_or((param.id, *param.lucky.start(), *param.lucky.end()));
        // An angle or a kind has no wild end.
        let is_free = matches!(param.style, ParamStyle::Degrees | ParamStyle::Choice(_));
        let lot = dice.float(0.0..=1.0);
        let share = if is_free { lot } else { lot * 0.8 + 0.1 + (wild - Wish::MIDDLE) * 0.8 };
        (param.id.to_owned(), param.snapped(from + (to - from) * share))
    };
    params.iter().map(one).collect()
}
