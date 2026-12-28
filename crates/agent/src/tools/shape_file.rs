//! New shapes and effects, written by an agent as one text each.

use freshcoat_kit::{
    Base, EffectKind, Layer, Own, OwnFile, Palette, Param, ParamStyle, Recipe, ShapeKind, Tray, Values, WallpaperFolder, own::skeleton,
};
use freshcoat_render::{Cancel, Tried};
use gpui::AsyncApp;
use serde_json::{Value, json};

use super::{
    Desk,
    easel::{ONE, Sketch, Stops, drawn},
};
use crate::{
    spec::{Fields, Problem, is_own_photo, no_picture, slider_line, wanted},
    wire::Answer,
};

/// What the texts to begin with don't say themselves.
const RULES: &str = "\
A SHAPE is one text file: comment lines with its name and sliders, then one function in Metal that gives the colour of a place. \
Write it, look at it with check_shape_file, make it better, and save it with save_shape_file. Then draw and save pictures with it.

HEAD, one comment line each
// shape: Night Rain                         or  // effect: Slow Water
// by: your name                             who made it
// about: one line on how it looks
// slider: Length, 0.2 to 1.6, starts at 0.9, percent, shuffle 0.7 to 1.1
// slider: Folds, 2 to 9, starts at 4, whole           also: degrees. \"shuffle\" is where random pictures look good
// slider: Drawn as, Points or Lines, starts at Points
// colours: ember, cobalt                    palettes that suit it, the first one is where people begin
// ground: light                             only when the picture is mostly light
// grain: 0.2                                0 to 1
// tray: glass, print, bend or light         only for effects
Up to 8 sliders, 7 for an effect. Their values are q.a.x, q.a.y, q.a.z, q.a.w, q.b.x, q.b.y, q.b.z, q.b.w in this order, as numbers in the \
range you gave. In a picture they go by their name: \"sliders\": {\"length\": 0.8, \"drawn as\": \"Lines\"}. q.seed is mostly between 1 and 60.

AN EFFECT gets the picture so far instead of only a place. In uv and p, y points down (in a shape, u.y points up). px is the pixel. \
s.sample(S, uv) reads the picture at any place, softly between its pixels; outside of 0 to 1 it is mirrored. For a blur take 12 to 40 samples \
that h22(float2(px) + i) scatters: a few in a row look like ghosts.

WHAT IS ALLOWED
Functions, constants, if, for, while, switch, float, int, uint, bool with 2 to 4 parts, matrices, small structs, arrays with a fixed size (up to \
256 numbers in all of them together), all of Metal's maths. Functions of your own stand above the last one and get what they need as arguments. Already there: h21(p) and h22(p), one or two \
random numbers for a place; vn(p), soft noise from 0 to 1; fbm(p, 4), noise in 4 layers, mostly 0.2 to 0.7; ridged(p, 4), noise with sharp crests; \
rot(p, degrees); pal(q, t), the five colours; luma(c), how bright a colour is; bayer(px), the threshold for printing in few shades. \
Not allowed: #include and every other #, pointers, templates, auto, long, names that begin with two underscores, textures other than s, functions \
that call themselves. Every loop ends after a while, whatever it counts, because every place has a budget: about 800,000 simple operations. A look \
at the picture counts as 100 of them, a place in an array as 40, the remainder of a division (%) as 30. Good shapes need 1,000 to 20,000.

WHAT LOOKS GOOD
Light from one side makes folds and sheets look solid: take the slope of your surface, shade it, and add a narrow gloss with pow(x, 20 to 60). \
Keep two thirds of the picture dark and calm, there are icons on it. Colours are linear light, so multiply dark places by 0.05 to 0.3. \
Use smoothstep instead of hard edges, or the edges look like stairs. Bend the place with noise before you draw on it (domain warping) and nothing \
looks computed. Every slider should change what the picture is, not only its size. Put q.seed into every noise.

MOVEMENT, if you like: what stands in M( ... ) is there only while the picture moves on the lock screen. Whole turns of q.phase inside a sine, \
+ wave(q.phase, 1) inside a sine, or + ring(q.phase, 0, 0.1) on the place of a noise. Both are 0 when it starts.
";

pub fn read(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let Some(id) = Fields::of(given, "", &["id"])?.text("id")? else {
        let own: Vec<_> = Own::all().iter().map(|file| format!("{} ({:?})", file.own.id(), file.title)).collect();
        let own = if own.is_empty() { "There are none so far.".to_owned() } else { format!("There are: {}.", own.join(", ")) };
        let (shape, effect) = (skeleton(Tray::Shape, "My Shape"), skeleton(Tray::Glass, "My Effect"));
        return Ok(Answer::text(format!("{RULES}\nFILES. {own}\n\nA SHAPE THAT WORKS\n{shape}\nAN EFFECT THAT WORKS\n{effect}")));
    };
    let id = id.strip_prefix(Own::MARK).unwrap_or(id);
    desk.model.read_with(cx, |model, _| {
        let text = Own::checked(id).and_then(|_| model.shape_text(id)).ok_or_else(|| {
            if ShapeKind::named(id).is_some() || EffectKind::named(id).is_some() {
                format!("{id:?} comes with Freshcoat and has no file. Without an id you get two texts to begin with.")
            } else {
                format!("There is no shape file {id:?}. Without an id you see which there are.")
            }
        })?;
        let wrong: Vec<String> = model.shape_mistakes().get(id).into_iter().flatten().map(ToString::to_string).collect();
        let note = if wrong.is_empty() { String::new() } else { format!("\nThis can't be used as it is:\n{}", wrong.join("\n")) };
        Ok(Answer::text(text + &note))
    })
}

fn text<'a>(fields: &Fields<'a>) -> Result<&'a str, Problem> {
    fields.get("text").and_then(Value::as_str).filter(|text| !text.trim().is_empty()).ok_or("Give the whole file as \"text\".".into())
}

pub async fn check(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let fields = Fields::of(given, "", &["text", "colours", "large", "on"])?;
    let (text, is_large) = (text(&fields)?.to_owned(), fields.flag("large")?.unwrap_or(false));
    let colours = match fields.get("colours") {
        Some(colours) => {
            let stand_in = json!({ "shape": "pour", "colours": colours });
            Some(desk.model.read_with(cx, |model, _| wanted(&stand_in, "this", model))?.recipe.colors)
        }
        None => None,
    };
    let on = fields.text("on")?.map(|id| {
        desk.model.read_with(cx, |model, _| match model.picture(id) {
            None => Err(no_picture(id, model)),
            Some(own) if is_own_photo(&own.recipe) => {
                Err("That picture is made from a photo of the person, and those never leave Freshcoat.".into())
            }
            Some(own) => Ok(own.recipe.clone()),
        })
    });
    let on = on.transpose()?;
    let stops = Stops(Cancel::new());
    let _mine = desk.looks.mine().await;
    let tried = desk.model.update(cx, |model, cx| model.check_shape("look", text.clone(), &stops.0, cx)).await;
    let file = OwnFile::read("look", &text).ok().filter(|_| tried.works()).ok_or_else(|| wrong(&tried))?;
    let look = Own::look_at(tried.allow(file));
    let mut looks = looks(Own::LOOK, colours, on);
    if is_large {
        looks.truncate(1);
    }
    let looked = drawn(desk, looks, ONE, cx).await;
    drop(look);
    let (jpeg, problems) = looked?;
    let shown = if is_large {
        "This is how it starts, large."
    } else {
        "The first field is how it starts, the next two are other seeds, then every slider at both ends."
    };
    let mut said = vec![fine(&tried), shown.into()];
    said.extend(problems);
    Ok(Answer::text(said.join("\n")).with_picture(&jpeg))
}

pub async fn save(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let fields = Fields::of(given, "", &["text", "id"])?;
    let text = text(&fields)?.to_owned();
    let id = fields.text("id")?.map(|id| id.strip_prefix(Own::MARK).unwrap_or(id));
    if let Some(id) = id
        && desk.model.read_with(cx, |model, _| Own::checked(id).and_then(|_| model.shape_text(id))).is_none()
    {
        return Err(format!("There is no shape file {id:?} to change. Leave the id out to make a new one."));
    }
    let count = Own::all().len() + desk.model.read_with(cx, |model, _| model.shape_mistakes().len());
    if id.is_none() && count >= WallpaperFolder::MOST_SHAPES {
        return Err("The Shapes folder is full. Change one of the files that are there.".into());
    }
    let stops = Stops(Cancel::new());
    // One after the other, or two with the same title take the same file.
    let _mine = desk.looks.mine().await;
    let who = desk.who.clone();
    let saving = desk.model.update(cx, |model, cx| model.save_shape_by(Some(who), id.map(str::to_owned), text, &stops.0, cx));
    let (own, tried) = saving.await;
    let Some(own) = own else { return Err(format!("Nothing was saved. {}", wrong(&tried))) };
    let is_effect = own.file().is_some_and(|file| file.is_effect);
    let how =
        if is_effect { format!("\"effects\": [{{\"effect\": \"{}\"}}]", own.word()) } else { format!("\"shape\": \"{}\"", own.word()) };
    let sliders: Vec<_> = own.file().map(|file| file.params.iter().map(slider_line).collect()).unwrap_or_default();
    let sliders = if sliders.is_empty() { "It has no sliders".to_owned() } else { format!("Its sliders: {}", sliders.join("; ")) };
    Ok(Answer::text(format!(
        "{:?} is saved. Use it in a picture with {how}. {sliders}. To change it, save it again with \"id\": \"{}\".\n{}",
        own.title(),
        own.word(),
        fine(&tried)
    )))
}

fn wrong(tried: &Tried) -> Problem {
    let mistakes: Vec<_> = tried.mistakes.iter().map(ToString::to_string).collect();
    if mistakes.is_empty() { "It couldn't be tried. Try again.".into() } else { format!("It doesn't work yet.\n{}", mistakes.join("\n")) }
}

fn fine(tried: &Tried) -> String {
    let speed = match tried.speed {
        ms if ms <= 10.0 => "fast",
        ms if ms <= 60.0 => "fine",
        _ => "slow, a loop with fewer rounds would help",
    };
    let mut said = format!("It works. The dearest place needs {} operations of {}: {speed}.", tried.most, freshcoat_kit::own::LIMIT);
    for hint in &tried.hints {
        said += &format!("\nBetter: {hint}");
    }
    said
}

/// How it starts, two siblings, and both ends of every slider.
fn looks(own: Own, colours: Option<[freshcoat_kit::RGB; 5]>, on: Option<Recipe>) -> Vec<Sketch> {
    let Some(file) = own.file() else { return Vec::new() };
    let first = on.as_ref().map_or(7.0, |recipe| recipe.seed);
    let wanted = colours;
    let colours = colours.or_else(|| file.palettes.first().map(|palette| palette.colors)).unwrap_or(Palette::EMBER.colors);
    let with = |values: Values, seed: f32| {
        if let Some(mut recipe) = on.clone() {
            if file.is_effect {
                recipe.layers.push(Layer { values, ..Layer::new(EffectKind::Own(own)) });
            } else {
                recipe.base = Base::Shape(ShapeKind::Own(own), values);
            }
            recipe.colors = wanted.unwrap_or(recipe.colors);
            return recipe.with_seed(seed);
        }
        let recipe = if file.is_effect {
            Recipe::shaped(ShapeKind::Pour, [], colours)
                .with_layers([Layer { values, ..Layer::new(EffectKind::Own(own)) }])
                .with_grain(0.04)
        } else {
            let grain = ShapeKind::Own(own).standard_grain();
            Recipe::new(Base::Shape(ShapeKind::Own(own), values), colours).with_grain(grain)
        };
        recipe.with_seed(seed).with_vignette(ShapeKind::Own(own).standard_vignette())
    };
    let mut all = vec![Sketch::new(with(Values::new(), first), "start")];
    all.extend([23.4, 41.9].map(|seed| Sketch::new(with(Values::new(), seed), format!("seed {seed}"))));
    let ends = |param: &Param| [*param.range.start(), *param.range.end()];
    for param in file.params {
        let values = match param.style {
            ParamStyle::Choice(names) => (0..names.len().min(4)).map(|at| at as f32).collect(),
            _ => ends(param).to_vec(),
        };
        all.extend(
            values.into_iter().map(|value| {
                Sketch::new(with([(param.id.to_owned(), value)].into(), first), format!("{} {}", param.id, param.text(value)))
            }),
        );
    }
    all
}
