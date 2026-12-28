use crate::{
    catalog::{CharacterRamp, Param, ParamStyle},
    effects::EffectKind,
    palette::{Palette, RGB},
    photo_base::PhotoBase,
    random::RandomNumberGenerator,
    recipe::{Base, Layer, Recipe, Values},
    shapes::ShapeKind,
    taste::Taste,
    text_block::PosterLayout,
};
use std::collections::BTreeSet;
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

/// Whether posters turn up.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShuffleText {
    Off,
    /// A few of the pictures.
    #[default]
    Some,
    Words(String),
}

/// What the Shuffle wall is allowed to change.
#[derive(Clone, Debug, PartialEq)]
pub struct ShuffleOptions {
    /// `None` shapes, colours or effects are free. A set one stays as it is.
    pub shape: Option<ShapeKind>,
    pub colors: Option<[RGB; 5]>,
    /// `None`: free. Empty: nothing on top. Otherwise one of these.
    pub effects: Option<Vec<EffectKind>>,
    pub text: ShuffleText,
    /// 0 calm … 1 wild: how far the settings may go and how many effects pile up.
    pub wild: f32,
}

impl Default for ShuffleOptions {
    fn default() -> Self {
        Self { shape: None, colors: None, effects: None, text: ShuffleText::Some, wild: 0.4 }
    }
}

/// Makes fresh pictures. The ranges come from looking at a few hundred of them.
/// The order of the throws is part of the result: another order gives other pictures for the same seed.
pub struct Shuffler;

const WORDS: [&str; 12] =
    ["Slow", "Echo", "Noon", "Night", "Field", "North", "Quiet", "Golden", "Halo", "Deep field", "Low tide", "Afterglow"];
const SIGNS: [&str; 6] = ["光", "夜", "波", "風", "木", "静"];
const PHOTO_EFFECTS: [EffectKind; 12] = [
    EffectKind::Reeded,
    EffectKind::Dither,
    EffectKind::Engraving,
    EffectKind::Ascii,
    EffectKind::Riso,
    EffectKind::Dots,
    EffectKind::Stipple,
    EffectKind::Lines,
    EffectKind::GlassBlocks,
    EffectKind::Streaks,
    EffectKind::Recolour,
    EffectKind::Stretch,
];

impl Shuffler {
    pub fn recipe(options: &ShuffleOptions, dice: &mut impl RandomNumberGenerator) -> Recipe {
        let shape = options.shape.unwrap_or_else(|| weighted(&ShapeKind::all(), dice));
        let colors = options.colors.unwrap_or_else(|| dice.element(&shape.palettes()).unwrap_or(&Palette::EMBER).colors);
        let first = match &options.effects {
            Some(wanted) => dice.element(wanted).copied(),
            None => dice.element(shape.effects()).copied().flatten(),
        };
        let mut effects: Vec<EffectKind> = first.into_iter().collect();
        if options.effects.is_none() && dice.float(0.0..=1.0) < (options.wild - 0.45) * 0.9 {
            let printed = first.is_some_and(EffectKind::is_print);
            let fits = |kind: &EffectKind| {
                !matches!(kind, EffectKind::Text | EffectKind::Ascii) && !effects.contains(kind) && kind.is_print() != printed
            };
            let more: Vec<_> = EffectKind::all().into_iter().filter(fits).collect();
            effects.extend(dice.element(&more));
        }
        // Bends first, print on top: a halftone that is swirled afterwards turns to mush.
        effects.sort_by_key(|kind| kind.is_print());
        let mut layers: Vec<Layer> = effects.iter().map(|kind| Self::layer(*kind, options.wild, dice)).collect();
        let printed = effects.iter().any(|kind| kind.is_print());
        if let Some(text) = text_layer(options, dice) {
            let breaks = effects.iter().any(|kind| kind.breaks_words());
            let bendable = text.text.as_ref().is_some_and(|text| matches!(text.layout, PosterLayout::Stacked | PosterLayout::Cropped));
            let is_glass = |kind: EffectKind| matches!(kind, EffectKind::Reeded | EffectKind::GlassBlocks);
            if bendable && !breaks && effects.iter().any(|kind| is_glass(*kind)) {
                // Words stay readable behind the glass.
                for layer in layers.iter_mut().filter(|layer| is_glass(layer.kind)) {
                    let amount = layer.values.get("amount").copied().unwrap_or(0.4);
                    layer.values.insert("amount".to_owned(), amount.min(0.4));
                }
                layers.insert(0, text);
            } else {
                layers.push(text);
            }
        }
        let base = Base::Shape(shape, random_values(shape.params(), options.wild, dice));
        Recipe::new(base, colors)
            .with_seed(seed(dice))
            .with_layers(layers)
            .with_grain(if printed { 0.04 } else { shape.standard_grain() })
            .with_vignette(shape.standard_vignette())
    }

    pub fn recipes(count: usize, options: &ShuffleOptions, dice: &mut impl RandomNumberGenerator) -> Vec<Recipe> {
        let mut made = Vec::with_capacity(count);
        let mut seen = BTreeSet::new();
        let mut tries = 0;
        // No two neighbours with the same shape and effect.
        while made.len() < count && tries < count * 8 {
            tries += 1;
            let recipe = Self::recipe(options, dice);
            let look = (recipe.shape(), recipe.layers.first().map(|layer| layer.kind));
            if tries < count * 6 && seen.contains(&look) {
                continue;
            }
            seen.insert(look);
            made.push(recipe);
        }
        while made.len() < count {
            made.push(Self::recipe(options, dice));
        }
        made
    }

    /// One more after `lately`, with a look that none of them has. `taste` loads the dice, but not for every picture: a taste
    /// that only ever meets itself learns nothing new. Without one they roll as always.
    pub fn another(options: &ShuffleOptions, taste: &Taste, lately: &[&Recipe], dice: &mut impl RandomNumberGenerator) -> Recipe {
        const BY_CHANCE: f32 = 0.25;
        const CHOICE: usize = 12;
        let look = |recipe: &Recipe| (recipe.shape(), recipe.layers.first().map(|layer| layer.kind));
        let is_new = |recipe: &Recipe| !lately.iter().any(|there| look(there) == look(recipe));
        let mut made = Self::recipe(options, dice);
        if taste.is_known() && dice.float(0.0..=1.0) >= BY_CHANCE {
            let mut choice = vec![made];
            choice.extend((1..CHOICE).map(|_| Self::recipe(options, dice)));
            if choice.iter().any(is_new) {
                choice.retain(is_new);
            }
            let weights: Vec<f32> = choice.iter().map(|recipe| taste.weight(recipe)).collect();
            let mut pick = dice.float_below(0.0..weights.iter().sum());
            let at = weights.iter().position(|weight| {
                pick -= weight;
                pick < 0.0
            });
            return choice.swap_remove(at.unwrap_or(0));
        }
        for _ in 0..12 {
            if is_new(&made) {
                break;
            }
            made = Self::recipe(options, dice);
        }
        made
    }

    // One part of a picture

    /// Another shape. Colours and layers stay. A photo keeps its photo and gets a new crop.
    pub fn new_shape(recipe: &Recipe, dice: &mut impl RandomNumberGenerator) -> Recipe {
        let mut copy = recipe.clone();
        if let Some(photo) = copy.photo_mut() {
            photo.zoom = dice.float(1.0..=1.8);
            photo.focus_x = dice.float(0.25..=0.75);
            photo.focus_y = dice.float(0.25..=0.75);
            return copy;
        }
        let own = recipe.shape().map(ShapeKind::as_listed);
        let others: Vec<_> = ShapeKind::all().into_iter().filter(|shape| Some(*shape) != own).collect();
        let shape = weighted(&others, dice);
        copy.base = Base::Shape(shape, random_values(shape.params(), 0.4, dice));
        copy.seed = seed(dice);
        copy
    }

    /// The same shape in another form. Shape, colours and layers stay; a photo is left as it is.
    pub fn new_form(recipe: &Recipe, dice: &mut impl RandomNumberGenerator) -> Recipe {
        let mut copy = recipe.clone();
        let Base::Shape(shape, old) = &recipe.base else { return copy };
        copy.base = Base::Shape(*shape, furthest(shape.params(), old, dice, |dice| random_values(shape.params(), 0.6, dice)));
        copy.seed = seed(dice);
        copy
    }

    /// Another pattern, and nothing else. Never the number it has.
    pub fn new_pattern(recipe: &Recipe, dice: &mut impl RandomNumberGenerator) -> Recipe {
        let mut copy = recipe.clone();
        while copy.pattern() == recipe.pattern() {
            copy.seed = seed(dice);
        }
        copy
    }

    /// Everything that the settings of one part say, thrown at once: those of the shape, or of that layer. The pattern stays.
    pub fn new_settings(recipe: &Recipe, layer: Option<Uuid>, dice: &mut impl RandomNumberGenerator) -> Recipe {
        let mut copy = recipe.clone();
        match (layer, &mut copy.base) {
            (None, Base::Shape(shape, values)) => {
                *values = furthest(shape.params(), values, dice, |dice| random_values(shape.params(), 0.6, dice));
            }
            (None, Base::Photo(_)) => {}
            (Some(id), _) => {
                if let Some(layer) = copy.layers.iter_mut().find(|layer| layer.id == id) {
                    let kind = layer.kind;
                    layer.values = furthest(kind.params(), &layer.values, dice, |dice| Self::layer(kind, 0.6, dice).values);
                }
            }
        }
        copy
    }

    pub fn new_colors(recipe: &Recipe, dice: &mut impl RandomNumberGenerator) -> Recipe {
        let others = |palettes: Vec<Palette>| -> Vec<Palette> { palettes.into_iter().filter(|p| p.colors != recipe.colors).collect() };
        let keeps_style = dice.flag();
        let suits = recipe.shape().filter(|_| keeps_style).map_or_else(|| Palette::ALL.to_vec(), |shape| shape.palettes());
        let colors = dice.element(&others(suits)).unwrap_or(&Palette::COBALT).colors;
        Recipe { colors, ..recipe.clone() }
    }

    /// New effects; text and what is under a photo stay.
    pub fn new_effects(recipe: &Recipe, dice: &mut impl RandomNumberGenerator) -> Recipe {
        let mut copy = recipe.clone();
        let old = recipe.layers.iter().map(|layer| layer.kind).find(|kind| *kind != EffectKind::Text);
        let suits: Vec<_> = recipe.shape().map_or(PHOTO_EFFECTS.to_vec(), |shape| shape.effects().iter().copied().flatten().collect());
        let pool: Vec<_> = suits.into_iter().filter(|kind| Some(*kind) != old).collect();
        let one = dice.element(&pool).copied().unwrap_or(EffectKind::Reeded);
        copy.layers.retain(|layer| layer.kind == EffectKind::Text);
        copy.layers.insert(0, Self::layer(one, 0.4, dice));
        copy.grain = if one.is_print() { 0.04 } else { recipe.shape().map_or(0.06, ShapeKind::standard_grain) };
        copy
    }

    // Photos

    /// One photo in twelve finishes, "As it is" first.
    pub fn finishes<D: RandomNumberGenerator>(photo: &PhotoBase, word: Option<&str>, dice: &mut D) -> Vec<(&'static str, Recipe)> {
        use EffectKind::*;
        let duo = dice.shuffled(&[Palette::EMBER, Palette::COBALT, Palette::PLUM, Palette::LAGOON, Palette::ORCHID, Palette::RUST]);
        let title = word.filter(|word| !word.is_empty()).unwrap_or("Slow");
        let standard = (0.04, 0.12);
        let make = |dice: &mut D, palette: Palette, layers: Vec<Layer>, (grain, vignette): (f32, f32)| {
            let recipe = Recipe::new(Base::Photo(photo.clone()), palette.colors).with_seed(dice.float(1.0..=60.0));
            recipe.with_layers(layers).with_grain(grain).with_vignette(vignette)
        };
        let code = Layer {
            characters: Some(CharacterRamp::ALL[1].characters.to_owned()),
            ..Layer::with(Ascii, [("rows", 60.0), ("outlines", 0.6)])
        };
        let poster = Layer::text(PosterLayout::Centre.block(Some(title), None));
        let recolour = |contrast| Layer::with(Recolour, [("contrast", contrast)]);
        let counted = |kind, count| Layer::with(kind, [("count", count)]);
        let two_inks = make(dice, duo[0], vec![recolour(0.35)], (0.14, 0.12));
        let engraved = make(dice, Palette::SUMI, vec![counted(Engraving, 110.0)], standard);
        let reeds = dice.int(12..=24) as f32;
        vec![
            ("As it is", Recipe::plain(photo.clone())),
            ("Two inks", two_inks),
            ("Engraved", engraved),
            ("Reeded", make(dice, Palette::BONE, vec![counted(Reeded, reeds)], (0.08, 0.12))),
            ("Characters", make(dice, Palette::BONE, vec![code], standard)),
            ("Dither", make(dice, duo[1], vec![counted(Dither, 220.0)], standard)),
            ("Riso", make(dice, Palette::SWISS, vec![Layer::new(Riso)], standard)),
            ("Poster", make(dice, Palette::BONE, vec![poster], (0.05, 0.2))),
            ("Stipple", make(dice, Palette::SUMI, vec![Layer::new(Stipple)], standard)),
            ("Dots", make(dice, duo[2], vec![recolour(0.3), counted(Dots, 90.0)], standard)),
            ("Streaks", make(dice, Palette::BONE, vec![counted(Streaks, 16.0)], (0.1, 0.12))),
            ("Blueprint", make(dice, Palette::COBALT, vec![recolour(0.5), counted(Lines, 100.0)], standard)),
        ]
    }

    // Parts

    /// One effect with settings that look good. `wild` is 0.4 where nobody chose.
    pub fn layer(kind: EffectKind, wild: f32, dice: &mut impl RandomNumberGenerator) -> Layer {
        if kind == EffectKind::Text {
            return Layer::text(dice.element(&PosterLayout::ALL).unwrap_or(&PosterLayout::Centre).block(None, None));
        }
        let mut layer = Layer { values: random_values(kind.params(), wild, dice), ..Layer::new(kind) };
        let mut set = |id: &str, value: f32| layer.values.insert(id.to_owned(), value);
        match kind {
            EffectKind::Ascii => {
                let ramps: Vec<_> = CharacterRamp::ALL.into_iter().filter(|ramp| ramp.id != "bits").collect();
                let characters = dice.element(&ramps).unwrap_or(&CharacterRamp::PLAIN).characters;
                set("ink", if dice.flag() { 0.0 } else { 1.0 });
                layer.characters = Some(characters.to_owned());
            }
            EffectKind::Streaks | EffectKind::Stretch => {
                set("angle", dice.element(&[0.0, 0.0, 90.0]).copied().unwrap_or(0.0));
            }
            EffectKind::Reeded if dice.flag() => {
                set("angle", 0.0);
            }
            _ => {}
        }
        layer
    }
}

fn seed(dice: &mut impl RandomNumberGenerator) -> f32 {
    (dice.float(1.0..=60.0) * 100.0).round() / 100.0
}

fn distance(a: &Values, b: &Values, params: &[Param]) -> f32 {
    params.iter().fold(0.0, |sum, param| {
        let span = (param.lucky.end() - param.lucky.start()).max(0.001);
        let value = |values: &Values| values.get(param.id).copied().unwrap_or(param.standard);
        sum + (value(a) - value(b)).abs() / span
    })
}

/// A part with few settings can land next to where it was, so the furthest of a few throws counts.
fn furthest<D: RandomNumberGenerator>(params: &[Param], old: &Values, dice: &mut D, throw: impl Fn(&mut D) -> Values) -> Values {
    let mut furthest = throw(dice);
    for _ in 1..4 {
        let next = throw(dice);
        if distance(&furthest, old, params) < distance(&next, old, params) {
            furthest = next;
        }
    }
    furthest
}

fn random_values(params: &[Param], wild: f32, dice: &mut impl RandomNumberGenerator) -> Values {
    let mut out = Values::new();
    for param in params {
        if let ParamStyle::Choice(names) = param.style {
            out.insert(param.id.to_owned(), dice.int(0..=names.len() as i64 - 1) as f32);
            continue;
        }
        // Calm keeps to the middle of the good range, wild leaves it.
        let reach = 0.55 + wild * 0.9;
        let middle = (param.lucky.start() + param.lucky.end()) / 2.0;
        let half = (param.lucky.end() - param.lucky.start()) / 2.0 * reach;
        let value = param.snapped(if half == 0.0 { middle } else { dice.float((middle - half)..=(middle + half)) });
        let is_fine = matches!(param.style, ParamStyle::Number | ParamStyle::Percent);
        out.insert(param.id.to_owned(), if is_fine { (value * 1000.0).round() / 1000.0 } else { value });
    }
    out
}

fn text_layer(options: &ShuffleOptions, dice: &mut impl RandomNumberGenerator) -> Option<Layer> {
    let (chance, own) = match &options.text {
        ShuffleText::Off => return None,
        ShuffleText::Some => (0.22, None),
        ShuffleText::Words(text) => (0.75, Some(text.as_str()).filter(|text| !text.is_empty())),
    };
    if dice.float(0.0..=1.0) >= chance {
        return None;
    }
    let layout = *dice.element(&PosterLayout::ALL)?;
    let word = match own {
        Some(own) => own,
        None => dice.element(&WORDS)?,
    };
    let block = match layout {
        PosterLayout::Window => match own {
            Some(own) => layout.block(own.graphemes(true).next().map(str::to_uppercase).as_deref(), Some(word)),
            None => layout.block(dice.element(&SIGNS).copied(), Some(word)),
        },
        PosterLayout::Upright | PosterLayout::Disc => layout.block(own, Some(word)),
        PosterLayout::Captions => layout.block(Some(word), if own.is_none() { Some("One picture\nsix lights") } else { None }),
        PosterLayout::Stacked => layout.block(Some(&word.replace(' ', "\n")), None),
        _ => layout.block(Some(word), None),
    };
    Some(Layer::text(block))
}

fn weighted(shapes: &[ShapeKind], dice: &mut impl RandomNumberGenerator) -> ShapeKind {
    let mut pick = dice.float_below(0.0..shapes.iter().fold(0.0, |sum, shape| sum + shape.weight()));
    for shape in shapes {
        pick -= shape.weight();
        if pick < 0.0 {
            return *shape;
        }
    }
    shapes.first().copied().unwrap_or(ShapeKind::Pools)
}
