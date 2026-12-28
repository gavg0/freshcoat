//! What there is, and what it would look like.

use freshcoat_kit::{Base, EffectKind, Layer, Palette, Param, Recipe, ShapeKind, Style, Tray};
use gpui::AsyncApp;
use serde_json::Value;

use super::{
    Desk, MOST_DRAWN,
    easel::{OF_FOUR, ONE, Sketch, drawn},
    style::{Asked, Samples},
};
use crate::{
    about,
    spec::{Fields, Problem, Wanted, is_own_photo, slider_line, wanted},
    wire::{Answer, Content},
};

/// Of the ones from files. Somebody may have hundreds.
const MOST_SHOWN: usize = 36;
pub const PARTS: [&str; 4] = ["styles", "shapes", "effects", "palettes"];

pub async fn look_around(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let what = Fields::of(given, "", &["what"])?.text("what")?;
    let parts: Vec<&str> = match what {
        None => PARTS.to_vec(),
        Some(one) if PARTS.contains(&one) => vec![one],
        Some(odd) => return Err(format!("\"what\" is styles, shapes, effects or palettes, not {odd:?}.")),
    };
    let most = if parts.len() == 1 { ONE } else { OF_FOUR };
    let mut answer = Answer::default();
    for part in parts {
        let (text, sketches) = match part {
            "styles" => styles(),
            "shapes" => shapes(),
            "effects" => effects(),
            _ => palettes(),
        };
        let (jpeg, _) = drawn(desk, sketches, most, cx).await?;
        answer.content.push(Content::Text { text });
        answer = answer.with_picture(&jpeg);
    }
    Ok(answer)
}

fn sliders(params: &[Param]) -> String {
    if params.is_empty() { "No sliders.".into() } else { params.iter().map(slider_line).collect::<Vec<_>>().join("; ") + "." }
}

fn styles() -> (String, Vec<Sketch>) {
    let mut text = String::from(
        "STYLES, in the order of the sheet: the word to use, its name, how it looks. Each makes as many different pictures as you want, in any \
         colour: give the word as \"like\" in the \"style\" of draw or save_pictures.\n",
    );
    let mut sketches = Vec::new();
    for (at, style) in Style::all().iter().enumerate() {
        text += &format!("{}. {}, {:?}: {}.\n", at + 1, style.id, style.name, style.line);
        sketches.push(Sketch { recipe: style.covers.first().cloned(), words: format!("{} {}", at + 1, style.id) });
    }
    (text, sketches)
}

fn shapes() -> (String, Vec<Sketch>) {
    let all: Vec<_> = ShapeKind::all().into_iter().take(ShapeKind::ALL.len() + MOST_SHOWN).collect();
    let mut text = String::from(
        "SHAPES, in the order of the sheet: the word to use, how it looks, its sliders with their range and (start value). Where a slider \
         says count = Sheets, count is the word to use. The first palettes that suit a shape are named at the end.\n",
    );
    let mut sketches = Vec::new();
    for (at, kind) in all.into_iter().enumerate() {
        let suits: Vec<_> = kind.palettes().iter().map(|palette| palette.id).take(4).collect();
        let suits = if suits.iter().all(|id| Palette::ALL.iter().any(|own| own.id == *id)) { suits.join(", ") } else { "its own".into() };
        let word = kind.raw_value();
        text += &format!("{}. {word}: {}. {} Suits {suits}.\n", at + 1, about::shape(kind), sliders(kind.params()));
        let colours = kind.palettes().first().map_or(Palette::COBALT.colors, |palette| palette.colors);
        let recipe = Recipe::shaped(kind, [], colours).with_grain(kind.standard_grain()).with_vignette(kind.standard_vignette());
        sketches.push(Sketch::new(recipe.with_seed(7.0), format!("{} {word}", at + 1)));
    }
    (text, sketches)
}

fn effects() -> (String, Vec<Sketch>) {
    let all = Tray::ALL.into_iter().filter(|tray| *tray != Tray::Text).flat_map(Tray::effects);
    let all: Vec<_> = all.take(EffectKind::ALL.len() + MOST_SHOWN).collect();
    let under = || Recipe::shaped(ShapeKind::Pour, [], Palette::PLUM.colors).with_seed(7.0).with_grain(0.04);
    let mut text = String::from(
        "EFFECTS, in the order of the sheet, all on the same picture. The first field of it is that picture without any. They lie on top of a \
         shape and can be combined; one is mostly enough. Where a slider says count = Reeds, count is the word to use.\n",
    );
    let mut sketches = vec![Sketch::new(under(), "none")];
    for (at, kind) in all.into_iter().enumerate() {
        let word = kind.raw_value();
        text += &format!("{}. {word}: {}. {}\n", at + 1, about::effect(kind), sliders(kind.params()));
        sketches.push(Sketch::new(under().with_layers([Layer::new(kind)]), format!("{} {word}", at + 1)));
    }
    (text, sketches)
}

fn palettes() -> (String, Vec<Sketch>) {
    let mut text =
        String::from("PALETTES, in the order of the sheet, all on the same picture. Five colours from dark to light, or your own five.\n");
    let mut sketches = Vec::new();
    for (at, palette) in Palette::ALL.iter().enumerate() {
        let colours: Vec<_> = palette.colors.iter().map(|colour| format!("#{}", colour.hex())).collect();
        text += &format!("{}. {}: {}\n", at + 1, palette.id, colours.join(" "));
        let recipe = Recipe::shaped(ShapeKind::Pour, [], palette.colors).with_seed(7.0).with_grain(0.04);
        sketches.push(Sketch::new(recipe, format!("{} {}", at + 1, palette.id)));
    }
    (text, sketches)
}

pub async fn draw(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let pictures = match Asked::of(&Fields::of(given, "", &["pictures", "style"])?)? {
        Asked::Pictures(pictures) => pictures,
        Asked::Style(style) => return draw_style(desk, &style, cx).await,
    };
    if pictures.len() > MOST_DRAWN {
        return Err(format!("One sheet has room for {MOST_DRAWN} pictures, and these are {}. Draw them in several goes.", pictures.len()));
    }
    let read: Vec<_> = desk.model.read_with(cx, |model, _| {
        let one = |(at, value)| wanted(value, &format!("pictures[{at}]"), model);
        pictures.iter().enumerate().map(one).collect()
    });
    let names: Vec<Option<String>> = desk.model.read_with(cx, |model, _| {
        let known = |own: &Wanted| own.id.as_ref().and_then(|id| model.picture(id)).map(|picture| picture.name.clone());
        read.iter().map(|own| own.as_ref().ok().and_then(|own| own.name.clone().or_else(|| known(own)))).collect()
    });
    if read.iter().all(Result::is_err) {
        return Err(read.into_iter().filter_map(Result::err).collect::<Vec<_>>().join("\n"));
    }
    let (count, mut lines, mut sketches) = (read.len(), Vec::new(), Vec::new());
    for (at, (own, name)) in read.into_iter().zip(names).enumerate() {
        let number = if count > 1 { format!("{} ", at + 1) } else { String::new() };
        match own {
            Err(problem) => {
                lines.push(format!("{number}isn't drawn. {problem}"));
                sketches.push(Sketch { recipe: None, words: format!("{number}not drawn") });
            }
            Ok(own) => {
                let name = name.unwrap_or_else(|| title(&own.recipe));
                let (said, sketch) = shown(&own.recipe, &format!("{number}{name}"));
                let mut line = format!("{number}{name}: seed {}", own.recipe.seed);
                for note in own.notes.iter().chain(&said) {
                    line += &format!("; {note}");
                }
                lines.push(line + ".");
                sketches.push(sketch);
            }
        }
    }
    let (jpeg, problems) = drawn(desk, sketches, ONE, cx).await?;
    lines.extend(problems);
    let how = if count > 1 { "The numbers are the ones on the sheet. Nothing is saved.\n" } else { "Nothing is saved.\n" };
    Ok(Answer::text(format!("{how}{}", lines.join("\n"))).with_picture(&jpeg))
}

async fn draw_style(desk: &Desk, given: &Value, cx: &mut AsyncApp) -> Result<Answer, Problem> {
    let samples = desk.model.read_with(cx, |model, _| Samples::of(given, MOST_DRAWN, model))?;
    let words = samples.all.iter().map(|own| format!("{} {}", own.number, own.name));
    let mut lines: Vec<String> = words.clone().collect();
    let sketches = samples.all.iter().zip(words).map(|(own, words)| Sketch::new(own.recipe.clone(), words)).collect();
    let (jpeg, problems) = drawn(desk, sketches, ONE, cx).await?;
    lines.extend(problems);
    lines.extend(samples.said());
    lines.push(format!("To save them give save_pictures this \"style\", with only the numbers you like: {}", samples.again()));
    let how = if samples.all.len() > 1 { "The numbers are the ones on the sheet. Nothing is saved." } else { "Nothing is saved." };
    Ok(Answer::text(format!("{how}\n{}", lines.join("\n"))).with_picture(&jpeg))
}

/// The person's own photos stay in Freshcoat, whoever asks.
pub fn shown(recipe: &Recipe, words: &str) -> (Option<String>, Sketch) {
    if is_own_photo(recipe) {
        let said = "it is made from a photo of the person, and those never leave Freshcoat, so you can't see it";
        return (Some(said.into()), Sketch { recipe: None, words: format!("{words} (own photo)") });
    }
    let said = recipe.missing().map(|own| format!("the file of {} isn't there, so this is how it looked last", own.title()));
    (said, Sketch::new(recipe.clone(), words))
}

fn title(recipe: &Recipe) -> String {
    match &recipe.base {
        Base::Shape(kind, _) => kind.title().to_owned(),
        Base::Photo(_) => "Photo".to_owned(),
    }
}
