//! Cuts a shape file into words, so `rules` can look at it and `bounded` can change it. Comments are blanked out first: what is
//! read here is exactly what the compiler reads.

use std::ops::Range;

use super::Mistake;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Name,
    Number,
    Sign,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Word<'a> {
    pub text: &'a str,
    pub kind: Kind,
    pub at: usize,
    pub line: u32,
}

impl Word<'_> {
    pub fn is(&self, text: &str) -> bool {
        self.text == text
    }
}

/// The longer ones first.
const SIGNS: [&str; 22] =
    ["<<=", ">>=", "->", "::", "&&", "||", "<<", ">>", "<=", ">=", "==", "!=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "++", "--"];

/// Other ways to write `#`, `{` and `[`, which nobody uses by hand.
const DISGUISES: [&str; 6] = ["<:", ":>", "<%", "%>", "%:", "??"];

/// The same text with every comment as spaces. Lines and places stay.
pub fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    // None: code. Some(true): until the end of the line.
    let mut comment: Option<bool> = None;
    while let Some((at, c)) = chars.next() {
        let rest = &text[at..];
        match comment {
            None if rest.starts_with("//") => comment = Some(true),
            None if rest.starts_with("/*") => {
                comment = Some(false);
                chars.next();
                out.push(' ');
            }
            Some(true) if c == '\n' => comment = None,
            Some(false) if rest.starts_with("*/") => {
                comment = None;
                chars.next();
                out.push_str("  ");
                continue;
            }
            _ => {}
        }
        match comment {
            Some(_) if c != '\n' => out.extend(std::iter::repeat_n(' ', c.len_utf8())),
            _ => out.push(c),
        }
    }
    out
}

/// `M(…)` is there while the picture moves and gone while it stands still. The compiler gets either text, so both have to keep to
/// the rules. None: nothing in it moves.
pub fn versions(code: String) -> Result<(String, Option<String>), Mistake> {
    let words = words(&code)?;
    let partners = partners(&words)?;
    let (mut without, mut with) = (Vec::new(), Vec::new());
    for (at, word) in words.iter().enumerate().filter(|(_, word)| word.is("M")) {
        if !words.get(at + 1).is_some_and(|word| word.is("(")) {
            return Err(Mistake::at(word.line, "M needs its brackets: M(\u{2026}) holds what only belongs to the movement."));
        }
        let (open, close) = (words[at + 1].at, words[partners[at + 1]].at);
        without.push(word.at..close + 1);
        with.extend([word.at..word.at + 1, open..open + 1, close..close + 1]);
    }
    if with.is_empty() {
        return Ok((code, None));
    }
    let blanked = |cuts: &[Range<usize>]| {
        let mut bytes = code.clone().into_bytes();
        for cut in cuts {
            bytes[cut.clone()].iter_mut().filter(|byte| **byte != b'\n').for_each(|byte| *byte = b' ');
        }
        String::from_utf8_lossy(&bytes).into_owned()
    };
    Ok((blanked(&without), Some(blanked(&with))))
}

/// `code` is without comments.
pub fn words(code: &str) -> Result<Vec<Word<'_>>, Mistake> {
    let mut words = Vec::new();
    let (mut at, mut line) = (0, 1);
    while let Some(c) = code[at..].chars().next() {
        let rest = &code[at..];
        if c == '\n' {
            line += 1;
        }
        if c.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        let reach = |is_in: fn(char) -> bool| rest.find(|c: char| !is_in(c)).unwrap_or(rest.len());
        let (kind, length) = match c {
            'a'..='z' | 'A'..='Z' | '_' => (Kind::Name, reach(|c| c.is_ascii_alphanumeric() || c == '_')),
            '0'..='9' => (Kind::Number, number(rest)),
            '.' if rest[1..].starts_with(|c: char| c.is_ascii_digit()) => (Kind::Number, number(rest)),
            '#' => {
                return Err(Mistake::at(
                    line,
                    "Lines with # don't work here. What a shape needs is there already, and a number of your own is written as: constant float NAME = 1.0;",
                ));
            }
            '"' | '\'' => return Err(Mistake::at(line, "Text in quotes doesn't work here.")),
            _ if DISGUISES.iter().any(|sign| rest.starts_with(sign)) => {
                return Err(Mistake::at(
                    line,
                    format!("\u{201c}{}\u{201d} can't be used here. Put a space between the two signs.", &rest[..2]),
                ));
            }
            _ if SIGNS.iter().any(|sign| rest.starts_with(sign)) => {
                (Kind::Sign, SIGNS.iter().find(|sign| rest.starts_with(**sign)).map_or(1, |sign| sign.len()))
            }
            '+' | '-' | '*' | '/' | '%' | '=' | '<' | '>' | '!' | '&' | '|' | '^' | '~' | '?' | ':' | ';' | ',' | '.' | '(' | ')' | '['
            | ']' | '{' | '}' => (Kind::Sign, 1),
            _ => return Err(Mistake::at(line, format!("\u{201c}{c}\u{201d} can't stand in a shape."))),
        };
        words.push(Word { text: &rest[..length], kind, at, line });
        at += length;
    }
    Ok(words)
}

fn number(text: &str) -> usize {
    let mut last = ' ';
    let is_hex = text.starts_with("0x") || text.starts_with("0X");
    let end = text.find(|c: char| {
        let is_in = c.is_ascii_alphanumeric() || c == '.' || (matches!(c, '+' | '-') && matches!(last, 'e' | 'E') && !is_hex);
        last = c;
        !is_in
    });
    end.unwrap_or(text.len())
}

/// For every bracket the place of its partner; for all others their own.
pub fn partners(words: &[Word]) -> Result<Vec<usize>, Mistake> {
    let mut partners: Vec<usize> = (0..words.len()).collect();
    let mut open: Vec<usize> = Vec::new();
    for (index, word) in words.iter().enumerate().filter(|(_, word)| word.kind == Kind::Sign) {
        match word.text {
            "(" | "[" | "{" => open.push(index),
            ")" | "]" | "}" => {
                let partner = open.pop().filter(|at| matches!((words[*at].text, word.text), ("(", ")") | ("[", "]") | ("{", "}")));
                let none = || Mistake::at(word.line, format!("This \u{201c}{}\u{201d} closes nothing.", word.text));
                let partner = partner.ok_or_else(none)?;
                (partners[index], partners[partner]) = (partner, index);
            }
            _ => {}
        }
    }
    match open.first() {
        Some(at) => Err(Mistake::at(words[*at].line, format!("This \u{201c}{}\u{201d} is never closed.", words[*at].text))),
        None => Ok(partners),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(text: &str) -> Vec<String> {
        let code = without_comments(text);
        words(&code).expect("words").iter().map(|word| word.text.to_owned()).collect()
    }

    #[test]
    fn a_text_is_cut_as_the_compiler_does_it() {
        assert_eq!(cut("float a=.5e-3*b;"), ["float", "a", "=", ".5e-3", "*", "b", ";"]);
        assert_eq!(cut("p.x+=1.-q.a.x;i++"), ["p", ".", "x", "+=", "1.", "-", "q", ".", "a", ".", "x", ";", "i", "++"]);
        assert_eq!(cut("0x1e+2"), ["0x1e", "+", "2"]);
        assert_eq!(cut("a>>=2"), ["a", ">>=", "2"]);
    }

    #[test]
    fn comments_leave_their_places_behind() {
        let text = "a/* für\n b */c // d \\\ne";
        let code = without_comments(text);
        assert_eq!((code.len(), code.lines().count()), (text.len(), 3));
        let found: Vec<_> = words(&code).expect("words").iter().map(|word| (word.text.to_owned(), word.line)).collect();
        assert_eq!(found, [("a".into(), 1), ("c".into(), 2), ("e".into(), 3)]);
        assert_eq!(cut("a /*/ b */ c"), ["a", "c"]);
    }

    #[test]
    fn what_moves_is_there_or_gone() {
        let still = |text: &str| versions(text.to_owned()).expect("two of them").0;
        assert_eq!(still("a M(+b(1)\n+c) d"), "a        \n    d");
        assert_eq!(versions("aM M(x M(y))z".into()).expect("two"), ("aM          z".into(), Some("aM   x   y  z".into())));
        assert_eq!(versions("aM(b)".into()).expect("one"), ("aM(b)".into(), None));
        for text in ["\nM", "\nM;(a)", "\nfloat M=1;", "\nM(a M)"] {
            assert_eq!(versions(text.into()).expect_err(text).line, Some(2), "{text}");
        }
    }

    #[test]
    fn what_hides_something_is_named_with_its_line() {
        for text in ["\n#define X", "\n%:define X", "\na<:0:>", "\nx ??/ y", "\n\\", "\n\"a\"", "\nä", "\n`"] {
            assert_eq!(words(text).expect_err(text).line, Some(2), "{text}");
        }
    }

    #[test]
    fn brackets_find_each_other() {
        let words = words("a(b[c]){d}").expect("words");
        assert_eq!(partners(&words).expect("pairs"), [0, 6, 2, 5, 4, 3, 1, 9, 8, 7]);
        for text in ["(]", ")", "{(}", "M({)"] {
            assert!(partners(&super::words(text).expect("words")).is_err(), "{text}");
        }
    }
}
