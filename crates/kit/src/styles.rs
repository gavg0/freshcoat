//! A style is anything with a look: one that Freshcoat brings, a collection, a picture, or two of them together. It says which
//! shapes, what lies on top of them, which colours, and how far each slider may go. New pictures come from it for as long as
//! somebody wants more.

mod colour;
mod included;
mod make;
mod names;
#[cfg(test)]
mod tests;

use std::sync::{Arc, LazyLock};

pub use self::{
    colour::{Hue, order},
    make::{Card, Made, Wish, deal},
};
use crate::{
    catalog::Param,
    collection::SunLight,
    effects::EffectKind,
    palette::RGB,
    recipe::{Base, Layer, Recipe, Values},
    shapes::ShapeKind,
};

/// How far a slider goes in this style. One that isn't named has its `lucky` range.
pub(crate) type Span = (&'static str, f32, f32);

/// The shape of a picture, and what it was finished with.
#[derive(Clone, Debug, PartialEq)]
struct Body {
    shape: ShapeKind,
    /// How often, next to the others.
    weight: f32,
    spans: Vec<Span>,
    /// Nothing ever lies on top of it.
    is_bare: bool,
    grain: f32,
    vignette: f32,
    light: Option<SunLight>,
}

#[derive(Clone, Debug, PartialEq)]
struct Glass {
    kind: EffectKind,
    spans: Vec<Span>,
    characters: Option<String>,
}

/// All that lies on top of one picture, the first at the bottom.
#[derive(Clone, Debug, PartialEq)]
struct Top {
    layers: Vec<Glass>,
    weight: f32,
}

#[derive(Clone, Debug, PartialEq)]
enum Parts {
    /// Any shape with anything on top.
    Free(Vec<Body>, Vec<Top>),
    /// Each shape has what lies on it.
    Pairs(Vec<(Body, Top)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub id: String,
    pub name: String,
    /// What it looks like, in a few words. Empty for one that isn't Freshcoat's own.
    pub line: &'static str,
    /// What its pictures are called after their colour: "Cobalt Rain". Without one each is called by its shape.
    noun: String,
    parts: Parts,
    colors: Vec<[RGB; 5]>,
    /// How far each picture's colours may be turned, in degrees.
    drift: f32,
    /// What stands for it: one picture, or one for each of the two it is made of.
    pub covers: Vec<Recipe>,
}

/// The parts an own mix can be made of, each a picture of its own.
pub const MIX_SHAPES: [ShapeKind; 8] = [
    ShapeKind::Pour,
    ShapeKind::Cloth,
    ShapeKind::Sheets,
    ShapeKind::Foil,
    ShapeKind::Flame,
    ShapeKind::Pools,
    ShapeKind::Terrain,
    ShapeKind::Drops,
];
/// The first is nothing.
pub const MIX_TOPS: [Option<EffectKind>; 8] = [
    None,
    Some(EffectKind::Reeded),
    Some(EffectKind::GlassBlocks),
    Some(EffectKind::Frost),
    Some(EffectKind::Streaks),
    Some(EffectKind::Bloom),
    Some(EffectKind::Stipple),
    Some(EffectKind::Slices),
];

impl Style {
    /// Those that Freshcoat brings, in the order of the paint card: their colours run from one to the next.
    pub fn all() -> &'static [Arc<Self>] {
        static ALL: LazyLock<Vec<Arc<Style>>> = LazyLock::new(|| included::all().map(Arc::new).collect());
        &ALL
    }

    /// One of them by its id or its name.
    pub fn named(text: &str) -> Option<Arc<Self>> {
        let plain = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let wanted = plain(text);
        Self::all().iter().find(|style| plain(&style.id) == wanted || plain(&style.name) == wanted).cloned()
    }

    /// The style of one picture or of a whole collection: each new one takes after one of them. None when there is nothing to
    /// take after: only photos, or shapes whose file isn't here.
    pub fn like(id: impl Into<String>, name: &str, recipes: &[Recipe]) -> Option<Self> {
        /// How far from its sliders, as a share of their range.
        const NEAR_ONE: f32 = 0.22;
        const NEAR_MANY: f32 = 0.16;
        let known: Vec<_> = recipes.iter().filter(|recipe| recipe.shape().is_some() && recipe.missing().is_none()).collect();
        let first = *known.first()?;
        let is_one = known.len() == 1;
        let reach = if is_one { NEAR_ONE } else { NEAR_MANY };
        let mut colors: Vec<_> = known.iter().map(|recipe| recipe.colors).collect();
        if is_one {
            // Around one set of colours lie the same ones, turned a little further each time.
            colors.extend([0.0, 0.0, -11.0, 11.0, -22.0, 22.0].map(|by| colour::turned(&first.colors, by, 1.0)));
        }
        let pairs = known.iter().filter_map(|recipe| pair(recipe, reach)).collect();
        Some(Self {
            id: id.into(),
            name: name.to_owned(),
            line: "",
            noun: names::noun(name).unwrap_or_default(),
            parts: Parts::Pairs(pairs),
            colors,
            drift: if is_one { 5.0 } else { 9.0 },
            covers: vec![first.clone().without_words()],
        })
    }

    /// Two together: the shape of one, and what lies on top of the other.
    pub fn both(one: &Self, other: &Self) -> Self {
        let (a, b) = (one.halves(), other.halves());
        let cross = |bodies: &[Body], tops: &[Top]| -> Vec<(Body, Top)> {
            bodies.iter().flat_map(|body| tops.iter().map(|top| held(body.clone(), top.clone()))).collect()
        };
        // A glow alone doesn't carry a style, glass does.
        let glass = |tops: &[Top]| -> Vec<Top> {
            tops.iter().filter(|top| top.layers.iter().any(|layer| layer.kind != EffectKind::Bloom)).cloned().collect()
        };
        let mut pairs = [cross(&a.0, &glass(&b.1)), cross(&b.0, &glass(&a.1))].concat();
        if pairs.is_empty() {
            pairs = cross(&[a.0, b.0].concat(), &[Top { layers: Vec::new(), weight: 1.0 }]);
        }
        Self {
            id: format!("{}+{}", one.id, other.id),
            name: format!("{} + {}", one.name, other.name),
            line: "",
            noun: other.noun.clone(),
            parts: Parts::Pairs(pairs),
            colors: [one.colors.clone(), other.colors.clone()].concat(),
            drift: 6.0,
            covers: one.covers.iter().take(1).chain(other.covers.iter().take(1)).cloned().collect(),
        }
    }

    /// One of somebody's own, out of some of `MIX_SHAPES`, `MIX_TOPS` and `mix_colors`. Without a shape there is none.
    pub fn mix(shapes: &[ShapeKind], tops: &[Option<EffectKind>], colors: &[[RGB; 5]]) -> Option<Self> {
        shapes.first()?;
        let plain = [None];
        let tops = if tops.is_empty() { &plain } else { tops };
        let colors = if colors.is_empty() { included::mix_colors() } else { colors.to_vec() };
        let top = |kind: &Option<EffectKind>| Top {
            layers: kind.iter().map(|kind| Glass { kind: *kind, spans: included::mix_spans_of(*kind), characters: None }).collect(),
            weight: 1.0,
        };
        let body = |shape: &ShapeKind| Body::new(*shape, 1.0, included::mix_spans(*shape));
        Some(Self {
            id: "mix".into(),
            name: "Your mix".into(),
            line: "",
            noun: String::new(),
            parts: Parts::Pairs(shapes.iter().flat_map(|shape| tops.iter().map(move |kind| held(body(shape), top(kind)))).collect()),
            colors,
            drift: 3.0,
            covers: Vec::new(),
        })
    }

    /// The colours an own mix can have.
    pub fn mix_colors() -> Vec<[RGB; 5]> {
        included::mix_colors()
    }

    /// Its shapes, what lies on top of them, and its colours: what an own mix can begin with.
    pub fn made_of(&self) -> (Vec<ShapeKind>, Vec<Option<EffectKind>>, &[[RGB; 5]]) {
        let (bodies, tops) = self.halves();
        let first = |top: &Top| top.layers.first().map(|layer| layer.kind);
        (bodies.iter().map(|body| body.shape).collect(), tops.iter().map(first).collect(), &self.colors)
    }

    fn halves(&self) -> (Vec<Body>, Vec<Top>) {
        match &self.parts {
            Parts::Free(bodies, tops) => (bodies.clone(), tops.clone()),
            Parts::Pairs(pairs) => pairs.iter().cloned().unzip(),
        }
    }
}

impl Body {
    fn new(shape: ShapeKind, weight: f32, spans: impl Into<Vec<Span>>) -> Self {
        Self { shape, weight, spans: spans.into(), is_bare: false, grain: 0.1, vignette: 0.2, light: None }
    }
}

/// Folds, metal and thin lines are busy enough by themselves. Glass that wasn't made for them bends less there.
fn held(mut body: Body, mut top: Top) -> (Body, Top) {
    let hold = |spans: &mut Vec<Span>, by: &[Span]| {
        spans.retain(|(id, ..)| by.iter().all(|(other, ..)| other != id));
        spans.extend(by);
    };
    for glass in &mut top.layers {
        let (on_glass, under) = included::held(body.shape, glass.kind);
        hold(&mut glass.spans, on_glass);
        hold(&mut body.spans, under);
    }
    (body, top)
}

/// What a picture is made of, with some room around each slider.
fn pair(recipe: &Recipe, reach: f32) -> Option<(Body, Top)> {
    let Base::Shape(shape, values) = &recipe.base else { return None };
    let layers = recipe.layers.iter().filter(|layer| layer.is_on && layer.kind != EffectKind::Text);
    let glass = |layer: &Layer| Glass {
        kind: layer.kind,
        spans: near(layer.kind.params(), &layer.values, reach),
        characters: layer.characters.clone(),
    };
    let body = Body {
        grain: recipe.grain,
        vignette: recipe.vignette,
        light: recipe.light,
        ..Body::new(*shape, 1.0, near(shape.params(), values, reach))
    };
    Some((body, Top { layers: layers.map(glass).collect(), weight: 1.0 }))
}

fn near(params: &'static [Param], values: &Values, reach: f32) -> Vec<Span> {
    let span = |param: &'static Param| {
        let own = values.get(param.id).copied().unwrap_or(param.standard);
        let room = (param.lucky.end() - param.lucky.start()) * reach;
        (param.id, (own - room).max(*param.range.start()), (own + room).min(*param.range.end()))
    };
    params.iter().map(span).collect()
}
