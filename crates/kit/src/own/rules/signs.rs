//! A pointer reaches everywhere, and `*` and `&` make one where there is nothing in front of them to work with. So the rules have
//! to be as sure as the compiler whether there is.

use super::{Kind, Mistake, Reader};
use crate::own::names::{CONTROL, LEADING, SCOPES, TEMPLATES};

impl Reader<'_> {
    pub(super) fn signs(&self) -> Result<(), Mistake> {
        const POINTER: &str = "Pointers don't work here. A function that changes a value takes it as \u{201c}thread float &x\u{201d}.";
        for (at, word) in self.words.iter().enumerate().filter(|(_, word)| word.kind == Kind::Sign) {
            let before = self.before(at);
            match word.text {
                "->" => return self.says(at, POINTER),
                "*" | "&" | "&&" if !self.follows_a_value(at) => {
                    let is_reference = word.is("&") && self.is_type(before) && self.is_name(at + 1);
                    if !is_reference {
                        let inside = before == ")" && self.partners[at - 1] + 2 == at - 1;
                        let says = if inside && !self.is_type(self.word(at - 2)) {
                            "Take the brackets around the one word before it away. They make it read like the name of a type."
                        } else {
                            POINTER
                        };
                        return self.says(at, says);
                    }
                }
                "[" if self.word(at + 1) == "[" => return self.says(at, "[[ \u{2026} ]] doesn't work here and isn't needed."),
                "::" if !(SCOPES.contains(&before) && self.is_name(at + 1)) => {
                    return self.says(at, format!("There is nothing named {before}:: here."));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Whether what stands in front of this place is a value.
    fn follows_a_value(&self, at: usize) -> bool {
        let Some(last) = at.checked_sub(1) else { return false };
        let word = self.word(last);
        match self.words[last].kind {
            Kind::Number => true,
            Kind::Name => !LEADING.contains(&word) && !CONTROL.contains(&word) && !self.is_type(word),
            Kind::Sign if word == ")" => {
                let open = self.partners[last];
                let before = self.before(open);
                // `if (a) *b`, `if constexpr (a) *b`
                let is_a_head = matches!(before, "if" | "for" | "while" | "switch")
                    || (LEADING.contains(&before) && !matches!(before, "return" | "case" | "else" | "do"));
                self.is_called(open) || (!is_a_head && !self.can_be_a_type(open, last))
            }
            Kind::Sign => word == "]",
        }
    }

    /// `sin(…)`, `float2(…)` and `as_type<uint>(…)`: what comes out of it is a value.
    fn is_called(&self, open: usize) -> bool {
        let Some(last) = open.checked_sub(1) else { return false };
        let word = self.word(last);
        if self.is_name(last) {
            return word == "sizeof" || !(LEADING.contains(&word) || CONTROL.contains(&word));
        }
        let start = (0..last).rev().take(12).find(|at| self.words[*at].is("<")).and_then(|at| at.checked_sub(1));
        word == ">" && start.is_some_and(|start| TEMPLATES.contains(&self.word(start)) && self.template(start) == Some(last))
    }

    /// `(float)` in front of a `*` turns what the pointer behind it shows into a number.
    fn can_be_a_type(&self, open: usize, close: usize) -> bool {
        let (first, last) = (self.word(open + 1), self.word(close - 1));
        let is_only_names = (open + 1..close).all(|at| self.is_name(at) || self.word(at) == "::");
        let begins_with_one = LEADING.contains(&first)
            || (self.is_type(first) && !matches!(self.word(open + 2), "(" | "{") && self.template(open + 1).is_none());
        is_only_names || begins_with_one || matches!(last, "*" | "&" | "&&" | ">" | ">>")
    }

    /// Where the `>` of `vec<float, 2>` is.
    pub(super) fn template(&self, name: usize) -> Option<usize> {
        if self.word(name + 1) != "<" {
            return None;
        }
        let mut at = name + 2;
        loop {
            match self.word(at) {
                ">" => return Some(at),
                "(" => at = self.partners[at] + 1,
                "" | ";" | "{" | "}" | ")" | "]" | "[" | "?" | "&&" | "||" | "<" | "=" => return None,
                _ => at += 1,
            }
        }
    }
}
