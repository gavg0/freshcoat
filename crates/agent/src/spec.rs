//! A picture as an agent writes it, and as one is written for an agent: the same words both ways, all of them from the real
//! shapes, effects and palettes.

use std::{
    collections::BTreeMap,
    hash::{Hash, Hasher},
};

use freshcoat_kit::{
    Base, CharacterRamp, EffectKind, Layer, Own, Palette, Param, ParamStyle, PhotoBaseSource, Picture, PosterLayout, RGB, Recipe,
    ShapeKind, SunLight, Values, plain::straight,
};
use freshcoat_model::WallpaperModel;
use serde_json::{Map, Value, json};

/// What went wrong, and what to do instead.
pub type Problem = String;

pub const LONGEST_NAME: usize = 60;
const MOST_EFFECTS: usize = 6;
const LONGEST_WORDS: usize = 200;

/// What stands between the brackets of one object, and where that is.
pub struct Fields<'a> {
    values: &'a Map<String, Value>,
    /// "pictures[2]"
    at: String,
}

impl<'a> Fields<'a> {
    /// `known` are all there can be. Something else is a mistake: whoever wrote it thinks that it does something.
    pub fn of(value: &'a Value, at: &str, known: &[&str]) -> Result<Self, Problem> {
        let Some(values) = value.as_object() else { return Err(format!("{} has to be an object with {}.", whole(at), known.join(", "))) };
        if let Some(odd) = values.keys().find(|key| !known.contains(&spelled(key))) {
            return Err(format!("{} has no {odd:?}. There is {}.", whole(at), known.join(", ")));
        }
        Ok(Self { values, at: at.to_owned() })
    }

    pub fn get(&self, key: &str) -> Option<&'a Value> {
        let found = self.values.get(key).or_else(|| self.values.iter().find(|(own, _)| spelled(own) == key).map(|(_, value)| value));
        found.filter(|value| !value.is_null())
    }

    pub fn at(&self, key: &str) -> String {
        if self.at.is_empty() { key.to_owned() } else { format!("{}.{key}", self.at) }
    }

    pub fn text(&self, key: &str) -> Result<Option<&'a str>, Problem> {
        let as_text = |value: &'a Value| value.as_str().ok_or_else(|| format!("{} has to be text.", self.at(key)));
        Ok(self.get(key).map(as_text).transpose()?.map(str::trim).filter(|text| !text.is_empty()))
    }

    pub fn number(&self, key: &str) -> Result<Option<f32>, Problem> {
        self.get(key).map(|value| number(value).ok_or_else(|| format!("{} has to be a number.", self.at(key)))).transpose()
    }

    pub fn flag(&self, key: &str) -> Result<Option<bool>, Problem> {
        let as_flag = |value: &Value| value.as_bool().or_else(|| value.as_str().and_then(|text| text.parse().ok()));
        self.get(key).map(|value| as_flag(value).ok_or_else(|| format!("{} has to be true or false.", self.at(key)))).transpose()
    }

    /// Some agents put a list into quotes, and one thing instead of a list of one.
    pub fn list(&self, key: &str) -> Option<Vec<Value>> {
        let value = self.get(key)?;
        let unpacked = value.as_str().and_then(|text| serde_json::from_str(text).ok()).filter(Value::is_array);
        Some(match unpacked.unwrap_or_else(|| value.clone()) {
            Value::Array(all) => all,
            one => vec![one],
        })
    }

    pub fn ids(&self, key: &str) -> Result<Option<Vec<String>>, Problem> {
        let as_id = |value: Value| value.as_str().map(str::to_owned).ok_or_else(|| format!("{} has to be a list of ids.", self.at(key)));
        self.list(key).map(|all| all.into_iter().map(as_id).collect()).transpose()
    }
}

fn whole(at: &str) -> String {
    if at.is_empty() { "This tool".into() } else { at.to_owned() }
}

/// American spelling is as good.
fn spelled(key: &str) -> &str {
    match key {
        "colors" => "colours",
        "color" => "colour",
        other => other,
    }
}

fn number(value: &Value) -> Option<f32> {
    let number = value.as_f64().or_else(|| value.as_str()?.trim().trim_end_matches(['%', '°']).trim().parse().ok())?;
    Some(number as f32).filter(|number| number.is_finite())
}

pub fn name(text: &str) -> Result<String, Problem> {
    let name = straight(&text.split_whitespace().collect::<Vec<_>>().join(" "));
    match name.chars().count() {
        0 => Err("A name can't be empty.".into()),
        1..=LONGEST_NAME => Ok(name),
        count => Err(format!("A name can have up to {LONGEST_NAME} letters, and this one has {count}: two or three words are best.")),
    }
}

/// What a picture is written with.
pub const FIELDS: [&str; 12] =
    ["name", "shape", "sliders", "colours", "effects", "words", "seed", "grain", "vignette", "light", "id", "like"];

/// One picture an agent wants.
#[derive(Debug)]
pub struct Wanted {
    pub recipe: Recipe,
    pub name: Option<String>,
    /// The picture of the library it changes.
    pub id: Option<String>,
    /// What was understood in another way than it was written.
    pub notes: Vec<String>,
}

pub fn wanted(value: &Value, at: &str, model: &WallpaperModel) -> Result<Wanted, Problem> {
    let of = |id: &str| model.picture(id).ok_or_else(|| no_picture(id, model));
    // An id alone is that picture.
    if let Some(id) = value.as_str() {
        let own = of(id)?;
        return Ok(Wanted { recipe: own.recipe.clone(), name: None, id: Some(own.id.clone()), notes: Vec::new() });
    }
    let fields = Fields::of(value, at, &FIELDS)?;
    let mut notes = Vec::new();
    let (id, like) = (fields.text("id")?, fields.text("like")?);
    if id.is_some() && like.is_some() {
        return Err(format!("{at}: \"id\" changes that picture and \"like\" begins a new one from it. Give one of them."));
    }
    let before = id.or(like).map(of).transpose()?;
    let shape =
        fields.text("shape")?.map(|text| shape(text).map_err(|problem| format!("{}: {problem}", fields.at("shape")))).transpose()?;
    let mut recipe = match (before, shape) {
        (Some(before), None) => before.recipe.clone(),
        (Some(before), Some(shape)) if before.recipe.shape().map(ShapeKind::as_listed) == Some(shape.as_listed()) => before.recipe.clone(),
        (Some(before), Some(shape)) => Recipe { base: Base::Shape(shape, Values::new()), ..before.recipe.clone() },
        (None, Some(shape)) => fresh(shape),
        (None, None) => return Err(format!("{at} needs a \"shape\", or the \"id\" of a picture to change.")),
    };
    if let Some(given) = fields.get("sliders") {
        let Base::Shape(kind, values) = &mut recipe.base else {
            return Err(format!("{at} is made from a photo, and a photo has no sliders. Leave them out or choose a shape."));
        };
        sliders(given, kind.params(), &format!("the shape {}", kind.title()), &fields.at("sliders"), values, &mut notes)?;
    }
    if let Some(given) = fields.get("colours") {
        let given = colours(given, &fields.at("colours"))?;
        if hex(&given) != hex(&recipe.colors) {
            recipe.colors = given;
        }
    }
    if let Some(given) = fields.list("effects") {
        effects(given, &fields.at("effects"), &mut recipe, &mut notes)?;
        if before.is_none() && recipe.layers.iter().any(|layer| layer.kind.is_print()) {
            recipe.grain = 0.04;
        }
    }
    if let Some(given) = fields.get("words") {
        words(given, &fields.at("words"), &mut recipe)?;
    }
    if let Some(grain) = share(&fields, "grain", &mut notes)? {
        change(&mut recipe.grain, grain);
    }
    if let Some(vignette) = share(&fields, "vignette", &mut notes)? {
        change(&mut recipe.vignette, vignette);
    }
    if let Some(given) = fields.text("light")? {
        recipe.light = light(given)?;
    }
    match fields.number("seed")? {
        Some(seed) => change(&mut recipe.seed, seed.clamp(-10_000.0, 10_000.0)),
        None if before.is_some() => {}
        None => recipe.seed = dice(&recipe),
    }
    Ok(Wanted { recipe, name: fields.text("name")?.map(name).transpose()?, id: id.map(str::to_owned), notes })
}

/// As numbers are written for an agent.
fn rounded(value: f32) -> f64 {
    (f64::from(value) * 1000.0).round() / 1000.0
}

/// What was written, and comes back as it is, changes nothing.
fn change(own: &mut f32, given: f32) {
    if rounded(*own) != rounded(given) {
        *own = given;
    }
}

pub fn no_picture(id: &str, model: &WallpaperModel) -> Problem {
    if model.recently_deleted().iter().any(|gone| gone.id() == id) {
        return format!("The picture {id} was deleted or taken back by the person. Make a new one if it is still wanted.");
    }
    format!("There is no picture with the id {id:?}. If there was one, the person took it back. The tool library knows all there are.")
}

fn fresh(shape: ShapeKind) -> Recipe {
    let colours = shape.palettes().first().map_or(Palette::COBALT.colors, |palette| palette.colors);
    Recipe::shaped(shape, [], colours).with_grain(shape.standard_grain()).with_vignette(shape.standard_vignette())
}

/// The same picture gets the same one, so what is saved is what was drawn.
fn dice(recipe: &Recipe) -> f32 {
    #[derive(Default)]
    struct Fnv(u64);
    impl Hasher for Fnv {
        fn write(&mut self, bytes: &[u8]) {
            self.0 = bytes.iter().fold(self.0, |sum, byte| (sum ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3));
        }
        fn finish(&self) -> u64 {
            self.0
        }
    }
    let mut sum = Fnv(0xcbf2_9ce4_8422_2325);
    (&recipe.base, &recipe.colors, recipe.layers.iter().map(|layer| layer.kind).collect::<Vec<_>>()).hash(&mut sum);
    (100 + sum.finish() % 5900) as f32 / 100.0
}

pub fn share(fields: &Fields, key: &str, notes: &mut Vec<String>) -> Result<Option<f32>, Problem> {
    let Some(given) = fields.number(key)? else { return Ok(None) };
    let as_share = if (2.0..=100.0).contains(&given) { given / 100.0 } else { given };
    let held = as_share.clamp(0.0, 1.0);
    if held != given {
        notes.push(format!("{key} goes from 0 to 1, so it is {held} now"));
    }
    Ok(Some(held))
}

fn is_same(one: &str, other: &str) -> bool {
    let plain = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    plain(one) == plain(other)
}

pub fn shape(text: &str) -> Result<ShapeKind, Problem> {
    let all = ShapeKind::all();
    let is_it = |kind: &&ShapeKind| {
        is_same(kind.raw_value(), text) || is_same(kind.title(), text) || kind.own().is_some_and(|own| is_same(own.id(), text))
    };
    // A file that came in isn't listed, but pictures may still name it.
    let by_file = || ShapeKind::named(text).filter(|kind| kind.own().is_some_and(Own::is_here));
    all.iter().find(is_it).copied().or_else(by_file).ok_or_else(|| {
        let known: Vec<_> = all.iter().map(|kind| kind.raw_value()).collect();
        format!("There is no shape {text:?}. There are {}. You can write a new one, see read_shape_file.", known.join(", "))
    })
}

pub fn effect(text: &str) -> Result<EffectKind, Problem> {
    let all: Vec<_> = EffectKind::all().into_iter().filter(|kind| *kind != EffectKind::Text).collect();
    if is_same(text, "text") {
        return Err("Words on a picture aren't an effect here. Use \"words\".".into());
    }
    let is_it = |kind: &&EffectKind| {
        is_same(kind.raw_value(), text) || is_same(kind.title(), text) || kind.own().is_some_and(|own| is_same(own.id(), text))
    };
    all.iter().find(is_it).copied().ok_or_else(|| {
        let known: Vec<_> = all.iter().map(|kind| kind.raw_value()).collect();
        format!("There is no effect {text:?}. There are {}.", known.join(", "))
    })
}

fn colours(value: &Value, at: &str) -> Result<[RGB; 5], Problem> {
    let unpacked = value.as_str().and_then(|text| serde_json::from_str::<Value>(text).ok()).filter(Value::is_array);
    let value = unpacked.as_ref().unwrap_or(value);
    if let Some(text) = value.as_str() {
        let found = Palette::ALL.iter().find(|palette| is_same(palette.id, text) || is_same(palette.title, text));
        let known = || Palette::ALL.map(|palette| palette.id).join(", ");
        return found.map(|palette| palette.colors).ok_or_else(|| {
            format!("{at}: there is no palette {text:?}. There are {}. Or give five colours of your own, from dark to light.", known())
        });
    }
    let own: Option<Vec<RGB>> = value.as_array().and_then(|all| all.iter().map(|one| one.as_str().and_then(RGB::from_hex)).collect());
    own.and_then(|own| own.try_into().ok()).ok_or_else(|| {
        format!("{at}: give the name of a palette, or five colours from dark to light like {}.", hex(&Palette::EMBER.colors))
    })
}

fn hex(colours: &[RGB; 5]) -> Value {
    colours.iter().map(|colour| format!("#{}", colour.hex())).collect()
}

fn sliders(given: &Value, params: &[Param], of: &str, at: &str, values: &mut Values, notes: &mut Vec<String>) -> Result<(), Problem> {
    let unpacked = given.as_str().and_then(|text| serde_json::from_str::<Value>(text).ok());
    let given = unpacked.as_ref().unwrap_or(given);
    let Some(given) = given.as_object() else { return Err(format!("{at} has to be an object like {{\"{}\": …}}.", example(params))) };
    for (key, value) in given {
        let Some(param) = params.iter().find(|param| is_same(param.id, key) || is_same(param.title, key)) else {
            let known: Vec<_> = params.iter().map(slider_line).collect();
            let known = if known.is_empty() { "none, only a seed".to_owned() } else { known.join("; ") };
            return Err(format!("{at}: {of} has no slider {key:?}. It has {known}."));
        };
        let named = |names: &[&str]| value.as_str().and_then(|text| names.iter().position(|name| is_same(name, text))).map(|at| at as f32);
        let wanted = match param.style {
            ParamStyle::Choice(names) => named(names).or_else(|| number(value)),
            _ => number(value),
        };
        let Some(mut wanted) = wanted else { return Err(format!("{at}.{}: that isn't a value for {}.", param.id, slider_line(param))) };
        let (from, to) = (*param.range.start(), *param.range.end());
        if rounded(values.get(param.id).copied().unwrap_or(param.standard)) == rounded(wanted) {
            continue;
        }
        // Somebody who read "65 %" somewhere.
        if param.style == ParamStyle::Percent && wanted > to.max(2.0) && (from..=to).contains(&(wanted / 100.0)) {
            wanted /= 100.0;
            notes.push(format!("{} is {wanted}, not percent", param.id));
        }
        let held = param.snapped(wanted);
        if !(from..=to).contains(&wanted) {
            notes.push(format!("{} goes from {from} to {to}, so it is {held} now", param.id));
        }
        values.insert(param.id.to_owned(), held);
    }
    Ok(())
}

fn example(params: &[Param]) -> &'static str {
    params.first().map_or("count", |param| param.id)
}

/// "count 4–16 (9), whole numbers"
pub fn slider_line(param: &Param) -> String {
    let (from, to) = (param.range.start(), param.range.end());
    match param.style {
        ParamStyle::Choice(names) => {
            let start = names.get(param.standard as usize).copied().unwrap_or_default();
            format!("{} {} ({start})", param.id, names.iter().map(|name| format!("{name:?}")).collect::<Vec<_>>().join(" or "))
        }
        style => {
            let unit = match style {
                ParamStyle::Whole => ", whole",
                ParamStyle::Degrees => "°",
                _ => "",
            };
            let title = if is_same(param.id, param.title) { String::new() } else { format!(" = {}", param.title) };
            format!("{}{title} {from} to {to}{unit} ({})", param.id, param.standard)
        }
    }
}

fn effects(given: Vec<Value>, at: &str, recipe: &mut Recipe, notes: &mut Vec<String>) -> Result<(), Problem> {
    if given.len() > MOST_EFFECTS {
        return Err(format!("{at}: up to {MOST_EFFECTS} effects lie on a picture. One or two look best."));
    }
    let mut made = Vec::new();
    for (index, value) in given.iter().enumerate() {
        let at = format!("{at}[{index}]");
        let plain;
        let value = if value.is_string() {
            plain = json!({ "effect": value });
            &plain
        } else {
            value
        };
        let fields = Fields::of(value, &at, &["effect", "sliders", "characters"])?;
        let kind = fields.text("effect")?.ok_or_else(|| format!("{at} needs an \"effect\"."))?;
        let kind = effect(kind).map_err(|problem| format!("{at}: {problem}"))?;
        // A changed one stays the same layer, so its movement and the Studio know it again.
        let known = recipe.layers.iter().find(|layer| layer.kind == kind && made.iter().all(|own: &Layer| own.id != layer.id));
        let mut layer = Layer { is_on: true, ..known.cloned().unwrap_or(Layer::new(kind)) };
        if let Some(given) = fields.get("sliders") {
            sliders(given, kind.params(), &format!("the effect {}", kind.title()), &format!("{at}.sliders"), &mut layer.values, notes)?;
        }
        if let Some(given) = fields.text("characters")? {
            layer.characters = Some(characters(given, kind, &at)?);
        }
        made.push(layer);
    }
    let is_seen = |layer: &&mut Layer| layer.is_on && layer.kind != EffectKind::Text;
    if recipe.layers.iter_mut().filter(is_seen).map(|layer| &layer.id).eq(made.iter().map(|layer| &layer.id)) {
        recipe.layers.iter_mut().filter(is_seen).zip(made).for_each(|(layer, next)| *layer = next);
        return Ok(());
    }
    let words: Vec<_> = recipe.layers.drain(..).filter(|layer| layer.kind == EffectKind::Text).collect();
    recipe.layers = made.into_iter().chain(words).collect();
    Ok(())
}

fn characters(given: &str, kind: EffectKind, at: &str) -> Result<String, Problem> {
    if kind != EffectKind::Ascii {
        return Err(format!("{at}: only the effect ascii has characters."));
    }
    if let Some(ramp) = CharacterRamp::ALL.iter().find(|ramp| is_same(ramp.id, given)) {
        return Ok(ramp.characters.to_owned());
    }
    if (2..=40).contains(&given.chars().count()) && !given.chars().any(char::is_control) {
        return Ok(format!(" {}", given.trim_start()));
    }
    let known = CharacterRamp::ALL.map(|ramp| ramp.id).join(", ");
    Err(format!("{at}: give 2 to 40 characters from dark to light, or one of {known}."))
}

fn words(value: &Value, at: &str, recipe: &mut Recipe) -> Result<(), Problem> {
    let known = || PosterLayout::ALL.map(|layout| title_id(layout.title())).join(", ");
    let (text, caption, layout) = if let Some(text) = value.as_str() {
        (Some(text.trim()), None, None)
    } else {
        let fields = Fields::of(value, at, &["text", "caption", "layout"])?;
        (fields.text("text")?, fields.text("caption")?, fields.text("layout")?)
    };
    if text.is_none_or(str::is_empty) && caption.is_none_or(str::is_empty) && layout.is_none() {
        recipe.layers.retain(|layer| layer.kind != EffectKind::Text);
        return Ok(());
    }
    if text.unwrap_or("").chars().chain(caption.unwrap_or("").chars()).count() > LONGEST_WORDS {
        return Err(format!("{at}: a poster has few words, {LONGEST_WORDS} letters at most."));
    }
    let find = |text: &str| PosterLayout::ALL.into_iter().find(|layout| is_same(layout.title(), text));
    let layout = layout.map(|text| find(text).ok_or_else(|| format!("{at}: there is no layout {text:?}. There are {}.", known())));
    let layout = layout.transpose()?;
    let known = recipe.layers.iter_mut().filter(|layer| layer.is_on).find_map(|layer| layer.text.as_mut());
    let Some(known) = known else {
        recipe.layers.push(Layer::text(layout.unwrap_or(PosterLayout::Centre).block(text, caption)));
        return Ok(());
    };
    let (text, caption) = (text.unwrap_or(&known.words).to_owned(), caption.unwrap_or(&known.caption).to_owned());
    match layout.filter(|layout| *layout != known.layout) {
        Some(layout) => *known = layout.block(Some(&text), Some(&caption)),
        None => (known.words, known.caption) = (text, caption),
    }
    Ok(())
}

fn title_id(title: &str) -> String {
    title.to_lowercase()
}

fn light(text: &str) -> Result<Option<SunLight>, Problem> {
    if is_same(text, "none") {
        return Ok(None);
    }
    let id = |light: SunLight| serde_json::to_value(light).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default();
    let found = SunLight::ALL.into_iter().find(|light| is_same(&id(*light), text) || is_same(light.title(), text));
    found.map(Some).ok_or_else(|| format!("There is no light {text:?}. There are {}, or none.", SunLight::ALL.map(id).join(", ")))
}

pub fn is_own_photo(recipe: &Recipe) -> bool {
    recipe.photo().is_some_and(|photo| matches!(photo.source, PhotoBaseSource::File(_)))
}

/// A picture as `wanted` reads it. Only what an agent can't write is left out.
pub fn written(picture: &Picture) -> Value {
    let recipe = &picture.recipe;
    let set = |params: &[Param], values: &Values| -> Value {
        let one = |param: &Param| {
            let value = values.get(param.id).copied().unwrap_or(param.standard);
            let value = match param.style {
                ParamStyle::Choice(names) => names.get(value.max(0.0) as usize).map_or(json!(value), |name| json!(name)),
                _ => json!(rounded(value)),
            };
            (param.id.to_owned(), value)
        };
        params.iter().map(one).collect::<BTreeMap<_, _>>().into_iter().collect::<Map<_, _>>().into()
    };
    let mut out = Map::new();
    out.insert("id".into(), json!(picture.id));
    out.insert("name".into(), json!(picture.name));
    match &recipe.base {
        Base::Shape(kind, values) => {
            out.insert("shape".into(), json!(kind.raw_value()));
            if !kind.params().is_empty() {
                out.insert("sliders".into(), set(kind.params(), values));
            }
        }
        Base::Photo(photo) => {
            let from =
                if matches!(photo.source, PhotoBaseSource::File(_)) { "one of the person's own" } else { "one of macOS's wallpapers" };
            out.insert("photo".into(), json!(from));
        }
    }
    let palette = Palette::ALL.iter().find(|palette| palette.colors.map(|c| c.hex()) == recipe.colors.map(|c| c.hex()));
    out.insert("colours".into(), palette.map_or_else(|| hex(&recipe.colors), |palette| json!(palette.id)));
    let (texts, layers): (Vec<&Layer>, Vec<&Layer>) =
        recipe.layers.iter().filter(|layer| layer.is_on).partition(|layer| layer.kind == EffectKind::Text);
    if !layers.is_empty() {
        let one = |layer: &&Layer| {
            let mut one = json!({ "effect": layer.kind.raw_value(), "sliders": set(layer.kind.params(), &layer.values) });
            if let Some(characters) = &layer.characters {
                one["characters"] = json!(characters);
            }
            one
        };
        out.insert("effects".into(), layers.iter().map(one).collect());
    }
    if let Some(block) = texts.iter().find_map(|layer| layer.text.as_ref()) {
        let mut words = json!({ "text": block.words, "layout": title_id(block.layout.title()) });
        if !block.caption.is_empty() {
            words["caption"] = json!(block.caption);
        }
        out.insert("words".into(), words);
    }
    for (key, value) in [("seed", recipe.seed), ("grain", recipe.grain), ("vignette", recipe.vignette)] {
        out.insert(key.into(), json!(rounded(value)));
    }
    if let Some(light) = recipe.light {
        out.insert("light".into(), json!(light));
    }
    out.into()
}
