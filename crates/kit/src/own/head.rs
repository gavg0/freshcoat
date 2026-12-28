//! What stands above the function: the name, the sliders and a few things worth knowing, each in a comment line of its own.

use super::Mistake;
use crate::{
    catalog::{Param, ParamStyle},
    effects::Tray,
    palette::Palette,
    plain::seen,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ground {
    #[default]
    Dark,
    Light,
}

/// A slider before its names are kept for good.
#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    pub id: String,
    pub title: String,
    pub range: [f32; 2],
    pub standard: f32,
    pub style: Style,
    pub lucky: [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Style {
    Plain(ParamStyle),
    Choice(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct Head {
    pub is_effect: bool,
    pub title: String,
    pub by: Option<String>,
    pub about: Option<String>,
    pub params: Vec<Slider>,
    pub palettes: Vec<Palette>,
    pub ground: Ground,
    pub grain: Option<f32>,
    pub tray: Tray,
}

const FIRST: &str = "The file has to say what it is, in a line of its own at the top: \u{201c}// shape: Night Rain\u{201d} or \u{201c}// effect: Wet Glass\u{201d}.";
const SLIDER: &str = "A slider looks like this: \u{201c}// slider: Length, 0.2 to 1.6, starts at 0.9, percent\u{201d}. The last part can be percent, whole or degrees, or be left out. One with names: \u{201c}// slider: Drawn as, Points or Lines, starts at Points\u{201d}.";

pub fn read(text: &str) -> Result<Head, Vec<Mistake>> {
    let mut head = Head {
        is_effect: false,
        title: String::new(),
        by: None,
        about: None,
        params: Vec::new(),
        palettes: Vec::new(),
        ground: Ground::Dark,
        grain: None,
        tray: Tray::Glass,
    };
    let mut mistakes = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let at = index as u32 + 1;
        let line = line.trim();
        let Some(comment) = line.strip_prefix("//") else {
            // What stands between the functions is for people.
            if line.is_empty() || line.starts_with("/*") || line.starts_with('*') { continue } else { break }
        };
        let Some((key, value)) = comment.trim_start_matches('/').split_once(':') else { continue };
        let (key, value) = (key.trim().to_lowercase(), value.trim());
        let read = match key.as_str() {
            "shape" | "effect" => title(value).map(|title| (head.is_effect, head.title) = (key == "effect", title)),
            "by" => short(value, 80, "by").map(|by| head.by = by),
            "about" => short(value, 240, "about").map(|about| head.about = about),
            "slider" => slider(value, &head.params).map(|slider| head.params.push(slider)),
            "colours" | "colors" | "palettes" => palettes(value).map(|palettes| head.palettes = palettes),
            "ground" => ground(value).map(|ground| head.ground = ground),
            "grain" => grain(value).map(|grain| head.grain = Some(grain)),
            "tray" => tray(value).map(|tray| head.tray = tray),
            _ => continue,
        };
        if let Err(says) = read {
            mistakes.push(Mistake::at(at, says));
        }
    }
    if head.title.is_empty() && mistakes.is_empty() {
        mistakes.push(Mistake::at(1, FIRST));
    }
    let most = if head.is_effect { 7 } else { 8 };
    if head.params.len() > most {
        mistakes.push(Mistake::whole(format!("There is room for {most} sliders.")));
    }
    if mistakes.is_empty() { Ok(head) } else { Err(mistakes) }
}

fn title(value: &str) -> Result<String, String> {
    Ok(short(value, 40, "the name")?.ok_or("It needs a name.")?)
}

/// One line without anything a page would stumble over.
fn short(value: &str, most: usize, what: &str) -> Result<Option<String>, String> {
    if value.chars().count() > most {
        return Err(format!("There is room for {most} letters in \u{201c}{what}\u{201d}."));
    }
    Ok(Some(seen(value).trim().to_owned()).filter(|clean| !clean.is_empty()))
}

/// "0.4", "40 %", "40%", "90°".
fn number(text: &str) -> Option<f32> {
    let text = text.trim();
    let (plain, scale) = match text.strip_suffix('%') {
        Some(share) => (share, 0.01),
        None => (text.strip_suffix('\u{b0}').unwrap_or(text), 1.0),
    };
    let value: f32 = plain.trim().parse().ok()?;
    let value = value * scale;
    (value.is_finite() && value.abs() <= 1e5).then_some(value)
}

fn span(text: &str) -> Option<[f32; 2]> {
    let (low, high) = text.split_once(" to ")?;
    let (low, high) = (number(low)?, number(high)?);
    Some([low.min(high), low.max(high)])
}

fn slider(value: &str, others: &[Slider]) -> Result<Slider, String> {
    let wrong = || SLIDER.to_owned();
    let mut parts = value.split(',').map(str::trim);
    let title = short(parts.next().unwrap_or_default(), 24, "the name of a slider")?.ok_or_else(wrong)?;
    let letters = title.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' });
    let id = letters.collect::<String>().split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    if id.is_empty() {
        return Err("The name of a slider needs letters or numbers.".into());
    }
    if others.iter().any(|other| other.id == id) {
        return Err(format!("There are two sliders with the name \u{201c}{title}\u{201d}."));
    }
    let what = parts.next().ok_or_else(wrong)?;
    let (mut style, mut standard, mut lucky) = (ParamStyle::Number, None, None);
    let names = what.split(" or ").map(str::trim).collect::<Vec<_>>();
    let range = span(what);
    for part in parts {
        let lower = part.to_lowercase();
        if let Some(start) = lower.strip_prefix("starts at ") {
            let name = || names.iter().position(|name| name.eq_ignore_ascii_case(start.trim())).map(|at| at as f32);
            standard = Some(if range.is_some() { number(start) } else { name() }.ok_or_else(wrong)?);
        } else if let Some(range) = lower.strip_prefix("shuffle ") {
            lucky = Some(span(range).ok_or_else(wrong)?);
        } else {
            style = match lower.as_str() {
                "percent" | "%" => ParamStyle::Percent,
                "whole" | "count" => ParamStyle::Whole,
                "degrees" | "\u{b0}" => ParamStyle::Degrees,
                "number" | "" => ParamStyle::Number,
                _ => return Err(format!("\u{201c}{part}\u{201d} says nothing here. {SLIDER}")),
            };
        }
    }
    let (range, style) = match range {
        Some(range) => (range, Style::Plain(style)),
        None if (2..=8).contains(&names.len()) && names.iter().all(|name| (1..=20).contains(&name.chars().count())) => {
            ([0.0, names.len() as f32 - 1.0], Style::Choice(names.iter().map(|name| (*name).to_owned()).collect()))
        }
        None => return Err(wrong()),
    };
    if range[0] == range[1] {
        return Err("A slider needs two different ends.".into());
    }
    let is_in = |value: f32| (range[0]..=range[1]).contains(&value);
    let standard = standard.unwrap_or((range[0] + range[1]) / 2.0);
    if !is_in(standard) {
        return Err("The slider starts outside of its own ends.".into());
    }
    let lucky = lucky.unwrap_or(range);
    if !is_in(lucky[0]) || !is_in(lucky[1]) {
        return Err("What Shuffle may pick lies outside of the slider's ends.".into());
    }
    Ok(Slider { id, title, range, standard, style, lucky })
}

fn palettes(value: &str) -> Result<Vec<Palette>, String> {
    let find = |name: &str| Palette::ALL.into_iter().find(|palette| palette.id.eq_ignore_ascii_case(name));
    let all = || Palette::ALL.map(|palette| palette.id).join(", ");
    let names = value.split(',').map(str::trim).filter(|name| !name.is_empty());
    names
        .take(24)
        .map(|name| find(name).ok_or_else(|| format!("There are no colours named \u{201c}{name}\u{201d}. There are: {}.", all())))
        .collect()
}

fn ground(value: &str) -> Result<Ground, String> {
    match value.to_lowercase().as_str() {
        "light" => Ok(Ground::Light),
        "dark" => Ok(Ground::Dark),
        _ => Err("The ground is \u{201c}light\u{201d} or \u{201c}dark\u{201d}.".into()),
    }
}

fn grain(value: &str) -> Result<f32, String> {
    let grain = number(value).filter(|grain| (0.0..=1.0).contains(grain));
    grain.ok_or_else(|| "Grain goes from 0 to 1, or from 0 % to 100 %.".into())
}

fn tray(value: &str) -> Result<Tray, String> {
    match value.to_lowercase().as_str() {
        "glass" => Ok(Tray::Glass),
        "print" => Ok(Tray::Print),
        "bend" => Ok(Tray::Bend),
        "light" => Ok(Tray::Light),
        _ => Err("The tray is glass, print, bend or light.".into()),
    }
}

impl Slider {
    /// `slot` is its place in the shader. The names are kept by who asks, for good.
    pub fn param(
        &self,
        slot: usize,
        held: impl Fn(&str) -> &'static str,
        names: impl Fn(Vec<&'static str>) -> &'static [&'static str],
    ) -> Param {
        let style = match &self.style {
            Style::Plain(style) => *style,
            Style::Choice(choices) => ParamStyle::Choice(names(choices.iter().map(|name| held(name)).collect())),
        };
        let [low, high] = self.range;
        Param {
            id: held(&self.id),
            title: held(&self.title),
            range: low..=high,
            standard: self.standard,
            style,
            slot,
            lucky: self.lucky[0]..=self.lucky[1],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(line: &str) -> Result<Slider, String> {
        slider(line, &[])
    }

    #[test]
    fn a_head_is_read_like_a_person_writes_it() {
        let head = read(
            "// shape: Night Rain\n// By: Somebody\n// a line without a key\n// about: Long drops: they fall\n\n//slider: Length, 20 % to 160%, starts at 0.9, percent, shuffle 0.7 to 1.1\n// slider: Drawn as, Points or Lines, starts at lines\n// colours: Ring, plum\n// ground: light\n// grain: 20 %\nstatic float4 f(float2 u){}\n// slider: Not, one\n",
        )
        .expect("a head");
        assert_eq!((head.title.as_str(), head.is_effect, head.by.as_deref()), ("Night Rain", false, Some("Somebody")));
        assert_eq!(head.about.as_deref(), Some("Long drops: they fall"));
        assert_eq!((head.palettes.as_slice(), head.ground), ([Palette::RING, Palette::PLUM].as_slice(), Ground::Light));
        assert!((head.grain.expect("grain") - 0.2).abs() < 1e-6);
        let [length, drawn] = head.params.as_slice() else { panic!("two sliders") };
        assert!((length.range[0] - 0.2).abs() < 1e-6 && (length.range[1] - 1.6).abs() < 1e-6 && length.standard == 0.9);
        assert_eq!((length.id.as_str(), length.style.clone()), ("length", Style::Plain(ParamStyle::Percent)));
        assert_eq!((drawn.id.as_str(), drawn.standard, drawn.range), ("drawn-as", 1.0, [0.0, 1.0]));
        assert_eq!(drawn.style, Style::Choice(vec!["Points".into(), "Lines".into()]));
    }

    #[test]
    fn a_slider_that_makes_no_sense_says_why() {
        assert_eq!(one("Turn, -90 to 90, starts at 0, degrees").expect("a slider").range, [-90.0, 90.0]);
        assert_eq!(one("Turn, 0 to 10").expect("a slider").standard, 5.0);
        for wrong in [
            "",
            "Turn",
            "Turn, 1",
            "Turn, 1 to 1",
            "Turn, 0 to 1, starts at 3",
            "Turn, 0 to 1, starts at x",
            "Turn, 0 to nan",
            "Turn, 0 to 1e30",
            "Turn, 0 to 1, quickly",
            "Turn, 0 to 1, shuffle 0 to 4",
            "Turn, A or B, starts at C",
            "!!!, 0 to 1",
            "A name that is much too long for a slider, 0 to 1",
        ] {
            assert!(one(wrong).is_err(), "{wrong}");
        }
        assert!(slider("turn, 0 to 1", &[one("Turn, 0 to 1").expect("a slider")]).is_err());
    }

    #[test]
    fn every_mistake_is_named_with_its_line() {
        let lines = |text: &str| read(text).expect_err("mistakes").iter().map(|mistake| mistake.line).collect::<Vec<_>>();
        assert_eq!(lines("// shape:\n// slider: A\n// ground: green\n"), [Some(1), Some(2), Some(3)]);
        assert_eq!(lines("float4 f(){}"), [Some(1)]);
        assert_eq!(lines(""), [Some(1)]);
        assert!(read("// shape: A\n// colours: mud").expect_err("a mistake")[0].says.contains("ember, cobalt"));
        let nine = (0..9).map(|at| format!("// slider: S{at}, 0 to 1\n")).collect::<String>();
        assert_eq!(lines(&format!("// shape: A\n{nine}")), [None]);
    }

    #[test]
    fn a_name_cannot_turn_a_line_around() {
        assert_eq!(read("// shape: A\u{202e}b\u{200b}c\u{7}").expect("a head").title, "Abc");
    }
}
