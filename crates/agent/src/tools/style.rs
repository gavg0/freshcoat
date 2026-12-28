//! Pictures that are made instead of written: a look, a colour, how many. The same words for the preview and for keeping them.

use std::{collections::HashSet, sync::Arc};

use freshcoat_kit::{
    CollectionID, Dice, Hue, RandomNumberGenerator, Recipe, Style, Wish,
    styles::{Made, deal},
};
use freshcoat_model::WallpaperModel;
use serde_json::{Value, json};

use super::{MOST_DRAWN, MOST_SAVED, keep::collection};
use crate::spec::{Fields, Problem, Wanted, share};

const FIELDS: [&str; 6] = ["like", "colour", "count", "wild", "dice", "only"];
/// Fills one sheet well.
const COUNT: usize = 9;
/// Thrown ones are short, so an agent copies them without a mistake.
const HIGHEST_THROW: u64 = 999_999;
/// Above this some programs round a whole number.
const HIGHEST_DICE: u64 = (1 << 53) - 1;
/// Two together are every shape of one with everything on the other, and that many times that many is a lot.
const MOST_OF_TWO: usize = 100;

/// One of the two ways to say which pictures.
pub enum Asked {
    Pictures(Vec<Value>),
    Style(Value),
}

impl Asked {
    pub fn of(fields: &Fields) -> Result<Self, Problem> {
        match (fields.list("pictures").filter(|all| !all.is_empty()), fields.get("style")) {
            (Some(pictures), None) => Ok(Self::Pictures(pictures)),
            (None, Some(style)) => Ok(Self::Style(style.clone())),
            (Some(_), Some(_)) => Err("Give \"pictures\" or \"style\", not both. A style makes pictures of its own.".into()),
            (None, None) => Err("Give a \"style\" for pictures in one look, or \"pictures\" that you wrote yourself.".into()),
        }
    }
}

/// One that was made from a style.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// Its place on the sheet, from 1.
    pub number: usize,
    pub name: String,
    pub recipe: Recipe,
}

pub struct Samples {
    /// Those that were asked for.
    pub all: Vec<Sample>,
    pub dice: u64,
    /// What was understood in another way than it was written.
    notes: Vec<String>,
    /// The collections they take after.
    pub from: Vec<CollectionID>,
    /// The words that make the same pictures again.
    words: String,
}

impl Samples {
    /// `most`: so many in one go.
    pub fn of(given: &Value, most: usize, model: &WallpaperModel) -> Result<Self, Problem> {
        if !model.is_loaded() {
            return Err("Freshcoat is still opening its library. Try again in a moment.".into());
        }
        let Order { like, wish, dice, numbers, mut notes } = Order::of(given, most)?;
        let mut from = Vec::new();
        let mut style_of = |text: &str| found(text, like.len() > 1, model, &mut from, &mut notes);
        let style = match &like[..] {
            [one, other] => Arc::new(Style::both(&*style_of(one)?, &*style_of(other)?)),
            all => style_of(&all[0])?,
        };
        let there: HashSet<&str> = model.pictures().values().map(|own| own.name.as_str()).collect();
        let all = made(&style, &wish, dice, &numbers, |name| there.contains(name));
        Ok(Self { all, dice, notes, from, words: words(&like, &wish, dice) })
    }

    pub fn wanted(&self) -> Vec<Wanted> {
        let one = |own: &Sample| Wanted { recipe: own.recipe.clone(), name: Some(own.name.clone()), id: None, notes: Vec::new() };
        self.all.iter().map(one).collect()
    }

    /// The notes as a line, when there are some.
    pub fn said(&self) -> Option<String> {
        (!self.notes.is_empty()).then(|| format!("About the style: {}.", self.notes.join("; ")))
    }

    /// The style to give for these pictures and no others.
    pub fn again(&self) -> String {
        let numbers: Vec<_> = self.all.iter().map(|own| own.number).collect();
        format!("{{{}, \"only\": {}}}", self.words, json!(numbers))
    }
}

/// What stands in a style, before anybody looked whether there is something like it.
#[derive(Debug)]
struct Order {
    /// One or two.
    like: Vec<String>,
    wish: Wish,
    dice: u64,
    numbers: Vec<usize>,
    notes: Vec<String>,
}

impl Order {
    fn of(given: &Value, most: usize) -> Result<Self, Problem> {
        // Some put it into quotes, and some give only what it is like.
        let unpacked = given.as_str().map(|text| {
            serde_json::from_str(text).ok().filter(|value: &Value| value.is_object()).unwrap_or_else(|| json!({ "like": text }))
        });
        let fields = Fields::of(unpacked.as_ref().unwrap_or(given), "style", &FIELDS)?;
        let mut notes = Vec::new();
        let like: Option<Vec<String>> = fields.list("like").unwrap_or_default().iter().map(as_name).collect();
        let like = like
            .filter(|like| matches!(like.len(), 1 | 2))
            .ok_or_else(|| format!("style.like is what the pictures take after, or a list of two that go together. {}", what_there_is()))?;
        let hue = fields
            .text("colour")?
            .map(|text| Hue::named(text).ok_or_else(|| format!("style.colour: there is no {text:?}. There are {}.", colours().join(", "))));
        let wild = share(&fields, "wild", &mut notes)?.unwrap_or(Wish::MIDDLE);
        let count = match fields.get("count") {
            None => COUNT,
            Some(value) => {
                let count = whole(value).ok_or("style.count has to be a whole number.")?;
                if !(1..=most as u64).contains(&count) {
                    return Err(format!("style.count goes from 1 to {most} here, and this is {count}."));
                }
                count as usize
            }
        };
        let dice = fields.get("dice").map(|value| {
            whole(value).filter(|dice| *dice <= HIGHEST_DICE).ok_or("style.dice is a whole number from 0 up, the one an answer gave you.")
        });
        let dice = dice.transpose()?;
        let numbers = match fields.list("only") {
            None => (1..=count).collect(),
            // Thrown anew they would be other pictures than the ones somebody chose.
            Some(_) if dice.is_none() => return Err("style.only needs the \"dice\" that the answer of draw gave you.".into()),
            Some(only) => numbers(&only, most)?,
        };
        let dice = dice.unwrap_or_else(|| 1 + Dice::fresh().below(HIGHEST_THROW));
        Ok(Self { like, wish: Wish { hue: hue.transpose()?, wild }, dice, numbers, notes })
    }
}

fn as_name(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
}

fn whole(value: &Value) -> Option<u64> {
    let near = || value.as_f64().or_else(|| value.as_str()?.trim().parse().ok());
    let is_whole = |number: &f64| number.fract() == 0.0 && (0.0..=HIGHEST_DICE as f64).contains(number);
    value.as_u64().or_else(|| near().filter(is_whole).map(|number| number as u64))
}

fn numbers(only: &[Value], most: usize) -> Result<Vec<usize>, Problem> {
    let mut all = Vec::new();
    for value in only {
        let number = whole(value).filter(|number| (1..=MOST_SAVED as u64).contains(number));
        let number = number.ok_or_else(|| format!("style.only has the numbers on the sheet, from 1 to {MOST_SAVED}: [1, 4, 7]."))? as usize;
        if !all.contains(&number) {
            all.push(number);
        }
    }
    match all.len() {
        0 => Err("style.only is empty. Give the numbers you want, or leave it out.".into()),
        count if count > most => Err(format!("style.only can have up to {most} numbers here, and these are {count}.")),
        _ => Ok(all),
    }
}

/// The style of one that comes along, of a picture, or of a collection.
fn found(
    text: &str,
    is_of_two: bool,
    model: &WallpaperModel,
    from: &mut Vec<CollectionID>,
    notes: &mut Vec<String>,
) -> Result<Arc<Style>, Problem> {
    let own = collection(text, model).ok();
    let is_id = own.as_ref().is_some_and(|own| own.id == *text);
    if let Some(style) = Style::named(text).filter(|_| !is_id && model.picture(text).is_none()) {
        if let Some(own) = own {
            notes.push(format!("{:?} is the included style here; for the collection of that name give its id, {}", style.name, own.id));
        }
        return Ok(style);
    }
    let (id, name, recipes): (_, _, Vec<&Recipe>) = match (model.picture(text), &own) {
        (Some(picture), _) => (&picture.id, &picture.name, vec![&picture.recipe]),
        (None, Some(own)) => {
            from.push(own.id.clone());
            (&own.id, &own.name, own.pictures.iter().filter_map(|id| Some(&model.picture(id)?.recipe)).collect())
        }
        (None, None) if model.recently_deleted().iter().any(|gone| gone.id() == text) => {
            return Err(format!("style.like: {text} was deleted or taken back by the person. {}", what_there_is()));
        }
        (None, None) => return Err(format!("style.like: nothing is called {text:?}. {}", what_there_is())),
    };
    let mut recipes: Vec<Recipe> =
        recipes.into_iter().filter(|recipe| recipe.shape().is_some() && recipe.missing().is_none()).cloned().collect();
    if is_of_two {
        recipes = recipes.iter().step_by(recipes.len().div_ceil(MOST_OF_TWO).max(1)).cloned().collect();
    }
    Style::like(id.clone(), name, &recipes).map(Arc::new).ok_or_else(|| {
        format!(
            "style.like: there is nothing to take after in {name:?}. A style needs a shape, and here are only photos, or shapes whose file isn't there."
        )
    })
}

fn what_there_is() -> String {
    format!("The included styles are {}. Or give the id of a picture, or the id or the name of a collection, from the tool library.", ids())
}

fn ids() -> String {
    Style::all().iter().map(|style| style.id.as_str()).collect::<Vec<_>>().join(", ")
}

fn colours() -> Vec<String> {
    Hue::ALL.map(|hue| hue.title().to_lowercase()).to_vec()
}

/// The pictures with these numbers. A number is always the same picture, whichever others are asked for, and keeps its name for as
/// long as nothing in the library is called that.
fn made(style: &Arc<Style>, wish: &Wish, dice: u64, numbers: &[usize], is_there: impl Fn(&str) -> bool) -> Vec<Sample> {
    // All of the sheet: another name for one of them must not be the name of one that comes later.
    let count = numbers.iter().copied().max().unwrap_or(0).next_multiple_of(MOST_DRAWN);
    let all: Vec<Made> = deal(style, count, &mut Dice::new(dice)).iter().map(|card| card.make(wish)).collect();
    let mut taken = HashSet::new();
    let mut names = Vec::new();
    for made in &all {
        let name = made.name(|name| taken.contains(name));
        taken.insert(name.clone());
        names.push(name);
    }
    for (made, name) in all.iter().zip(&mut names).filter(|(_, name)| is_there(name)) {
        *name = made.name(|name| is_there(name) || taken.contains(name));
        taken.insert(name.clone());
    }
    let one = |number: &usize| Sample { number: *number, name: names[number - 1].clone(), recipe: all[number - 1].recipe.clone() };
    numbers.iter().map(one).collect()
}

fn words(like: &[String], wish: &Wish, dice: u64) -> String {
    let like = if let [one] = like { json!(one) } else { json!(like) };
    let mut words = vec![format!("\"like\": {like}")];
    words.extend(wish.hue.map(|hue| format!("\"colour\": {:?}", hue.title().to_lowercase())));
    if wish.wild != Wish::MIDDLE {
        words.push(format!("\"wild\": {}", wish.wild));
    }
    words.push(format!("\"dice\": {dice}"));
    words.join(", ")
}

/// How a style is written.
pub fn schema(most: usize) -> Value {
    let like = format!(
        "What the pictures take after: an included style ({}), the id of a picture, or the id or the name of a collection. Two of these in a \
         list go together: the shapes of one with what lies on the other.",
        ids()
    );
    json!({
        "type": "object",
        "description": "Instead of \"pictures\": a look, and Freshcoat makes the pictures and names them.",
        "properties": {
            "like": { "description": like, "anyOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 2 }] },
            "colour": { "type": "string", "enum": colours(), "description": "All of them in this colour. Without it they have the colours of what they take after." },
            "count": { "type": "integer", "minimum": 1, "maximum": most, "description": format!("How many. {COUNT} without it.") },
            "wild": { "type": "number", "minimum": 0, "maximum": 1, "description": format!("0 is calm, 1 is wild. {} without it.", Wish::MIDDLE) },
            "dice": { "type": "integer", "minimum": 0, "description": "The same number gives the same pictures, as long as what they take after stays as it is. Without one it is thrown, and the answer says which it was." },
            "only": { "type": "array", "items": { "type": "integer", "minimum": 1, "maximum": MOST_SAVED }, "minItems": 1, "maxItems": most, "description": "Only the pictures with these numbers on the sheet, [1, 4, 7], together with the dice of that sheet. Then count doesn't matter. Higher numbers than you have seen are more of the same." },
        },
        "required": ["like"],
        "additionalProperties": false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(given: Value) -> Result<Order, Problem> {
        Order::of(&given, 12)
    }

    fn some(numbers: &[usize], is_there: impl Fn(&str) -> bool) -> Vec<Sample> {
        made(&Style::all()[2], &Wish { hue: Some(Hue::Blue), ..Wish::default() }, 48_123, numbers, is_there)
    }

    #[test]
    fn a_number_is_always_the_same_picture_with_the_same_name() {
        let all = some(&(1..=60).collect::<Vec<_>>(), |_| false);
        assert_eq!(all.iter().map(|own| &own.name).collect::<HashSet<_>>().len(), 60);
        assert_eq!(some(&(1..=9).collect::<Vec<_>>(), |_| false), all[..9]);
        assert_eq!(some(&[7, 1, 4], |_| false), [6, 0, 3].map(|at| all[at].clone()));
        // Somebody kept the first one, and then wants another.
        assert_eq!(some(&[4], |name| name == all[0].name), all[3..4]);
        let next = some(&(1..=9).collect::<Vec<_>>(), |name| name == all[0].name);
        assert_ne!(next[0].name, all[0].name);
        assert_eq!(next.iter().map(|own| &own.name).collect::<HashSet<_>>().len(), 9);
        assert!(next.iter().zip(&all).all(|(one, other)| one.recipe == other.recipe));
    }

    #[test]
    fn what_a_style_can_say() {
        let plain = order(json!({ "like": "a" })).unwrap();
        assert_eq!((plain.like, plain.wish, plain.numbers.len()), (vec!["a".to_owned()], Wish::default(), COUNT));
        assert!((1..=HIGHEST_THROW).contains(&plain.dice));
        let full = json!({ "like": ["a", "b"], "color": "Blue", "wild": 40, "dice": 5.0, "count": "3", "only": [4, "2", 4] });
        let full = order(full).unwrap();
        assert_eq!((full.like.len(), full.wish, full.dice), (2, Wish { hue: Some(Hue::Blue), wild: 0.4 }, 5));
        assert_eq!((full.numbers, full.notes.len()), (vec![4, 2], 1));
        for short in [json!("a"), json!("{\"like\": \"a\"}"), json!({ "like": ["a"], "colour": null })] {
            assert_eq!(order(short).unwrap().like, ["a"]);
        }
    }

    #[test]
    fn what_a_style_cannot_say() {
        let cases = [
            (json!({}), "style.like is what the pictures take after"),
            (json!({ "like": [] }), "style.like is what"),
            (json!({ "like": ["a", "b", "c"] }), "a list of two"),
            (json!({ "like": 7 }), "style.like is what"),
            (json!({ "like": "a", "colour": "lava" }), "red, orange"),
            (json!({ "like": "a", "count": 13 }), "from 1 to 12 here, and this is 13"),
            (json!({ "like": "a", "count": 0 }), "from 1 to 12"),
            (json!({ "like": "a", "count": 2.5 }), "whole number"),
            (json!({ "like": "a", "dice": -1 }), "whole number from 0"),
            (json!({ "like": "a", "dice": 1e30 }), "whole number from 0"),
            (json!({ "like": "a", "only": [1] }), "needs the \"dice\""),
            (json!({ "like": "a", "dice": 1, "only": [] }), "is empty"),
            (json!({ "like": "a", "dice": 1, "only": [0] }), "from 1 to 60"),
            (json!({ "like": "a", "dice": 1, "only": [61] }), "from 1 to 60"),
            (json!({ "like": "a", "dice": 1, "only": (1..=13).collect::<Vec<_>>() }), "up to 12 numbers here, and these are 13"),
            (json!({ "like": "a", "seed": 1 }), "has no \"seed\""),
            (json!(7), "style has to be an object with like"),
        ];
        for (given, says) in cases {
            let problem = order(given.clone()).unwrap_err();
            assert!(problem.contains(says), "{given}: {problem}");
        }
    }

    #[test]
    fn the_words_for_it_make_the_same_again() {
        let given = json!({ "like": ["a \"b\"", "c"], "colour": "pink", "wild": 0.7, "dice": 12 });
        let one = order(given).unwrap();
        let words = words(&one.like, &one.wish, one.dice);
        assert_eq!(words, r#""like": ["a \"b\"","c"], "colour": "pink", "wild": 0.7, "dice": 12"#);
        let again = order(serde_json::from_str(&format!("{{{words}}}")).unwrap()).unwrap();
        assert_eq!((again.like, again.wish, again.dice), (one.like, one.wish, one.dice));
    }

    #[test]
    fn its_words_come_from_the_real_ones() {
        let schema = schema(12);
        assert_eq!(schema["properties"]["colour"]["enum"].as_array().unwrap().len(), Hue::ALL.len());
        let like = schema["properties"]["like"]["description"].as_str().unwrap();
        assert!(Style::all().iter().all(|style| like.contains(&style.id)));
        assert!(schema["properties"].as_object().unwrap().keys().all(|key| FIELDS.contains(&key.as_str())));
    }
}
