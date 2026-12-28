//! What a shape file may do, and where it is changed so that it always comes to an end.
//!
//! A file can come from a stranger, so nothing in it can reach outside of its own values: no pointers, no index past an end, no
//! function that calls itself. What is left can still take for ever, so every loop and every function asks `own_go` whether it
//! may go on, and says what the next round costs.

use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
};

mod changes;
mod signs;
mod weights;

use super::{
    Mistake,
    names::{CONTROL, HELPERS, LEADING, MATHS, OF_A_PICTURE, TEMPLATES, is_type, refused},
    words::{Kind, Word, partners, words},
};

/// What the compiler gets, before it is put together.
pub struct Rules {
    /// Without comments.
    pub code: String,
    /// What is put in, by its place in `code`.
    pub added: Added,
    /// Structs and constant values, in `code`.
    pub outside: Vec<Range<usize>>,
    /// `static` and `inline` in front of functions.
    pub dropped: Vec<Range<usize>>,
    pub main: String,
}

#[derive(Default)]
pub struct Added {
    texts: BTreeMap<usize, String>,
    bytes: usize,
}

impl Added {
    fn put(&mut self, at: usize, text: &str) {
        self.bytes += text.len();
        self.texts.entry(at).or_default().push_str(text);
    }

    /// Before what is there already.
    fn put_first(&mut self, at: usize, text: &str) {
        self.bytes += text.len();
        self.texts.entry(at).or_default().insert_str(0, text);
    }

    /// `code[range]` with everything that was put into it, but not what stands right at its end.
    pub fn write(&self, code: &str, range: Range<usize>) -> String {
        self.written(code, range, 0)
    }

    /// Without what stands in front of it, which belongs to what is around it.
    fn write_inner(&self, code: &str, range: Range<usize>) -> String {
        self.written(code, range, 1)
    }

    fn written(&self, code: &str, range: Range<usize>, skipped: usize) -> String {
        let mut out = String::with_capacity(range.len() * 2);
        let mut from = range.start;
        for (at, text) in self.texts.range(range.start + skipped..range.end.max(range.start + skipped)) {
            out.push_str(&code[from..*at]);
            out.push_str(text);
            from = *at;
        }
        out.push_str(&code[from..range.end]);
        out
    }
}

struct Function<'a> {
    name: &'a str,
    line: u32,
    gives: &'a str,
    /// Between the brackets, by the words' numbers.
    takes: Range<usize>,
    /// With its brackets.
    body: Range<usize>,
}

struct Reader<'a> {
    code: &'a str,
    words: Vec<Word<'a>>,
    partners: Vec<usize>,
    /// With how many bytes each of them has.
    structs: Vec<(&'a str, u32)>,
    functions: Vec<Function<'a>>,
    /// What all words before the one with this number cost.
    costs: Vec<u32>,
    added: Added,
}

const SHAPE: &str = "static float4 rain(float2 u, constant P &q) { \u{2026} }";
const EFFECT: &str = "static float3 glass(float3 c, float2 uv, float2 p, uint2 px, texture2d<float> s, constant P &q) { \u{2026} }";
/// An array lies in the memory every single pixel gets.
const LONGEST_ARRAY: u32 = 256;
/// In bytes. Handing one on copies all of it.
const LARGEST_STRUCT: u32 = 512;
const MOST_FUNCTIONS: usize = 100;
/// Brackets inside of brackets are written more than once.
const MOST_ADDED: usize = 256 * 1024;

/// `code` is what the compiler reads: without comments, and with every `M(…)` decided.
pub fn read(code: String, is_effect: bool) -> Result<Rules, Mistake> {
    let words = words(&code)?;
    let partners = partners(&words)?;
    let (structs, functions, costs) = Default::default();
    let mut reader = Reader { code: &code, words, partners, structs, functions, costs, added: Added::default() };
    let [outside, dropped] = reader.items()?;
    reader.names()?;
    reader.signs()?;
    let main = reader.main(is_effect)?;
    reader.calls()?;
    reader.weigh()?;
    reader.loops()?;
    reader.places()?;
    for at in 0..reader.functions.len() {
        let Function { gives, line, ref body, .. } = reader.functions[at];
        let cost = reader.cost(body.clone());
        let back = if gives == "void" { "return;".to_owned() } else { format!("return {gives}{{}};") };
        let start = reader.words[body.start].at + 1;
        reader.added.put_first(start, &format!("if(!own_go({cost},{line})){back}"));
    }
    let Reader { added, .. } = reader;
    Ok(Rules { added, outside, dropped, main, code })
}

impl<'a> Reader<'a> {
    fn word(&self, at: usize) -> &'a str {
        self.words.get(at).map_or("", |word| word.text)
    }

    fn before(&self, at: usize) -> &'a str {
        at.checked_sub(1).map_or("", |at| self.word(at))
    }

    fn is_name(&self, at: usize) -> bool {
        self.words.get(at).is_some_and(|word| word.kind == Kind::Name)
    }

    fn is_type(&self, name: &str) -> bool {
        is_type(name) || self.structs.iter().any(|(known, _)| *known == name)
    }

    fn says<T>(&self, at: usize, says: impl Into<String>) -> Result<T, Mistake> {
        let line = self.words.get(at).or(self.words.last()).map_or(1, |word| word.line);
        Err(Mistake::at(line, says))
    }

    fn bytes(&self, words: Range<usize>) -> Range<usize> {
        let end = self.words[words.end - 1];
        self.words[words.start].at..end.at + end.text.len()
    }

    /// Finds the structs, constant values and functions, one after the other.
    fn items(&mut self) -> Result<[Vec<Range<usize>>; 2], Mistake> {
        const ONLY: &str = "Only functions, constant values and structs can stand here.";
        let (mut outside, mut dropped) = (Vec::new(), Vec::new());
        let mut at = 0;
        while at < self.words.len() {
            let start = at;
            if self.word(at) == "struct" {
                let (name, open) = (self.word(at + 1), at + 2);
                if !self.is_name(at + 1) || self.word(open) != "{" || self.word(self.partners[open] + 1) != ";" {
                    return self.says(at, "A struct looks like this: struct Name { float2 at; float size; };");
                }
                if self.is_type(name) {
                    return self.says(at, format!("There is something named {name} already. Take another name."));
                }
                let close = self.partners[open];
                for inside in open + 1..close {
                    if !self.is_name(inside) && !matches!(self.word(inside), ";" | "," | "[" | "]") && !self.is_length(inside) {
                        return self.says(inside, "A struct only holds values here, no functions and nothing they start with.");
                    }
                    if self.word(inside) == "[" {
                        self.length(inside)?;
                    }
                }
                self.structs.push((name, self.struct_size(open + 1..close)));
                if self.structs.last().is_some_and(|(_, size)| *size > LARGEST_STRUCT) {
                    return self.says(at, format!("A struct can hold up to {} numbers.", LARGEST_STRUCT / 4));
                }
                at = close + 2;
                outside.push(self.bytes(start..at));
                continue;
            }
            while matches!(self.word(at), "static" | "inline") {
                dropped.push(self.bytes(at..at + 1));
                at += 1;
            }
            if matches!(self.word(at), "constant" | "constexpr") {
                dropped.truncate(dropped.len() - (at - start));
                let mut end = at;
                while !matches!(self.word(end), ";" | "") {
                    if end > at && matches!(self.word(end), "{" | "(") && self.before(end) == ")" {
                        return self.says(at, "A function can't be constexpr here. Take that word out.");
                    }
                    if self.word(end) == "[" {
                        if !self.is_made_here(end) {
                            return self.says(end, "A constant value can't look into another one.");
                        }
                        self.length(end)?;
                    }
                    end = if matches!(self.word(end), "(" | "[" | "{") { self.partners[end] + 1 } else { end + 1 };
                }
                if self.word(end).is_empty() {
                    return self.says(at, "A constant value ends with a semicolon.");
                }
                at = end + 1;
                outside.push(self.bytes(start..at));
                continue;
            }
            let (gives, name, open) = (self.word(at), self.word(at + 1), at + 2);
            if !self.is_name(at) || !self.is_name(at + 1) || self.word(open) != "(" {
                let is_value = self.is_name(at) && self.is_name(at + 1);
                return self.says(at, if is_value { "A value out here needs \u{201c}constant\u{201d} in front of it." } else { ONLY });
            }
            let close = self.partners[open];
            match self.word(close + 1) {
                "{" => {}
                ";" => return self.says(at, "This line isn't needed: functions can stand in any order."),
                _ => return self.says(close, ONLY),
            }
            if !self.is_type(gives) || matches!(gives, "P" | "sampler" | "texture2d") {
                return self.says(at, format!("{name} has to say what it gives back, like float or float3. {gives} isn't one of them."));
            }
            if matches!(name, "fbm" | "ridged") || self.is_type(name) {
                return self.says(at, format!("There is something named {name} already. Take another name."));
            }
            if (open..close).any(|at| self.word(at) == "[") {
                return self.says(open, "An array can't be handed to a function here. Hand over its values, or a struct that holds it.");
            }
            if self.functions.len() == MOST_FUNCTIONS {
                return self.says(at, format!("There is room for {MOST_FUNCTIONS} functions."));
            }
            let end = self.partners[close + 1];
            self.functions.push(Function { name, line: self.words[at].line, gives, takes: open + 1..close, body: close + 1..end + 1 });
            at = end + 1;
        }
        Ok([outside, dropped])
    }

    /// Whether it is the number between two brackets.
    fn is_length(&self, at: usize) -> bool {
        self.words[at].kind == Kind::Number && self.before(at) == "["
    }

    /// `[4]` where something is made. `[]` takes its length from what stands in it.
    fn length(&self, open: usize) -> Result<(), Mistake> {
        let close = self.partners[open];
        let number = self.word(open + 1).trim_end_matches(['u', 'U']).parse::<u32>();
        match close - open {
            1 => Ok(()),
            2 if number.as_ref().is_ok_and(|number| (1..=LONGEST_ARRAY).contains(number)) => Ok(()),
            _ => self.says(open, format!("An array needs a plain number between its brackets, up to {LONGEST_ARRAY}.")),
        }
    }

    fn names(&self) -> Result<(), Mistake> {
        for (at, word) in self.words.iter().enumerate().filter(|(_, word)| word.kind == Kind::Name) {
            if let Some(why) = refused(word.text) {
                return self.says(at, format!("\u{201c}{}\u{201d} {why}", word.text));
            }
            let is_leading = LEADING.contains(&word.text) || self.is_type(word.text);
            if self.is_name(at + 1) && !is_leading && !CONTROL.contains(&word.text) {
                return self.says(at, format!("There is no type named {}. There are float, float2, float3, float4, int, uint, bool, half and float2x2 up to float4x4, and your own structs.", word.text));
            }
            let is_inside = || self.functions.iter().any(|function| function.body.contains(&at));
            let why = match word.text {
                "else" if !matches!(self.before(at), ";" | "}") => "An else stands right behind what belongs to its if.",
                "thread" if !(self.is_name(at + 1) && self.word(at + 2) == "&") => {
                    "\u{201c}thread\u{201d} only belongs in front of a value a function changes: thread float &x."
                }
                "struct" if is_inside() => "A struct stands above the functions, not in one of them.",
                "P" if self.word(at + 1) != "&" => "There is one P, and every function that needs it takes it as: constant P &q.",
                "texture2d" if is_inside() => "A picture only comes into an effect from outside: texture2d<float> s.",
                "sampler" if is_inside() && self.before(at) != "constexpr" => {
                    "A sampler of your own looks like this: constexpr sampler N(filter::nearest); and S is there already."
                }
                _ => continue,
            };
            return self.says(at, why);
        }
        Ok(())
    }

    /// The function the picture comes from: the last one that takes what it has to.
    fn main(&self, is_effect: bool) -> Result<String, Mistake> {
        let (takes, gives, example) = match is_effect {
            true => (&["float3", "float2", "float2", "uint2", "texture2d<float>", "constantP&"][..], "float3", EFFECT),
            false => (&["float2", "constantP&"][..], "float4", SHAPE),
        };
        let found = self.functions.iter().rev().find(|function| {
            let inside =
                self.words[function.takes.clone()].iter().map(|word| word.text).filter(|word| *word != "const").collect::<Vec<_>>();
            let parts = inside.split(|word| *word == ",").map(|part| part[..part.len().saturating_sub(1)].concat());
            parts.eq(takes.iter().copied())
        });
        match found {
            Some(function) if function.gives == gives => Ok(function.name.to_owned()),
            Some(function) => Err(Mistake::at(function.line, format!("{} has to give back a {gives}: {example}", function.name))),
            None => {
                let line = self.functions.last().map_or(self.words.last().map_or(1, |word| word.line), |function| function.line);
                Err(Mistake::at(line, format!("The function the picture comes from is missing. It looks like this: {example}")))
            }
        }
    }

    fn calls(&self) -> Result<(), Mistake> {
        let mut calls: HashMap<&str, Vec<(&str, usize)>> = HashMap::new();
        let is_own = |name: &str| self.functions.iter().any(|function| function.name == name);
        for (at, word) in self.words.iter().enumerate().filter(|(_, word)| word.kind == Kind::Name) {
            let (name, before) = (word.text, self.before(at));
            let of = self.functions.iter().find(|function| function.body.contains(&at));
            let is_call = self.word(at + 1) == "(" || self.template(at).is_some_and(|end| self.word(end + 1) == "(");
            if before == "." {
                if is_call && !OF_A_PICTURE.contains(&name) {
                    return self.says(at, format!("There is no .{name}() here. A picture has .sample(S, place) and .read(pixel)."));
                }
                continue;
            }
            if self.is_heading(at) {
                continue;
            }
            if before == "::" {
                if is_call && !(self.before(at - 1) == "metal" && (MATHS.contains(&name) || self.is_type(name))) {
                    return self.says(at, format!("There is no function named {name}."));
                }
                continue;
            }
            if is_own(name) {
                if !is_call {
                    return self.says(at, format!("{name} is a function here. Call it with brackets, or give the value another name."));
                }
                if self.is_type(before) {
                    return self.says(at, format!("There is a function named {name}. Give the value another name."));
                }
                match of {
                    Some(function) => calls.entry(function.name).or_default().push((name, at)),
                    None => return self.says(at, "A constant value can't come from a function of your own."),
                }
                continue;
            }
            let is_known = CONTROL.contains(&name)
                || self.is_type(name)
                || HELPERS.iter().any(|(known, _)| *known == name)
                || MATHS.contains(&name)
                || TEMPLATES.contains(&name);
            // `float2 at(1, 2);` makes a value.
            if is_call && !is_known && !(of.is_some() && self.is_type(before)) {
                let helpers = HELPERS.map(|(name, _)| name).join(", ");
                return self.says(at, format!("There is no function named {name}. Freshcoat has {helpers}, and Metal its maths, like mix, smoothstep, length and sin."));
            }
        }
        // Whoever calls somebody who calls them again never comes back.
        for function in &self.functions {
            let mut next: Vec<_> = calls.get(function.name).into_iter().flatten().copied().collect();
            let mut seen: Vec<&str> = Vec::new();
            while let Some((name, at)) = next.pop() {
                if name == function.name {
                    return self.says(at, format!("{name} calls itself, straight or through others. Write it as a loop."));
                }
                if !seen.contains(&name) {
                    seen.push(name);
                    next.extend(calls.get(name).into_iter().flatten().copied());
                }
            }
        }
        Ok(())
    }

    /// Where a function is written, not called.
    fn is_heading(&self, at: usize) -> bool {
        self.functions.iter().any(|function| function.takes.start == at + 2)
    }
}
