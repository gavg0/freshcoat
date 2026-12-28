//! About how much work every word is, in words of an ordinary line, and how much memory a pixel needs.

use std::{collections::HashMap, ops::Range};

use super::{Kind, Mistake, Reader};
use crate::own::names::{DEAR_MATHS, HELPERS, OF_A_PICTURE};

/// Of everything the functions make, in bytes. Every pixel that is drawn at the same time has its own.
const MOST_MEMORY: u32 = 1024;
/// As many bytes are one value for the graphics chip.
const VALUE: u32 = 16;

/// A value with a name.
struct Made {
    name: usize,
    /// In bytes, of one if there are several.
    size: u32,
    is_reference: bool,
}

impl<'a> Reader<'a> {
    /// About how much work it is.
    pub(super) fn cost(&self, range: Range<usize>) -> u32 {
        (self.costs[range.end] - self.costs[range.start]).max(1)
    }

    fn size(&self, name: &str) -> u32 {
        let side = |at: usize| name.as_bytes().get(name.len().wrapping_sub(at)).filter(|c| c.is_ascii_digit()).map(|c| u32::from(c - b'0'));
        match self.structs.iter().find(|(known, _)| *known == name) {
            Some((_, size)) => *size,
            None if name == "matrix" => 64,
            None if name == "vec" => VALUE,
            None => match (side(3), side(1)) {
                (Some(columns), Some(_)) => columns * VALUE,
                (_, Some(parts)) => parts.next_power_of_two() * 4,
                _ => 4,
            },
        }
    }

    /// What stands between the brackets of a struct.
    pub(super) fn struct_size(&self, inside: Range<usize>) -> u32 {
        let mut size: u32 = 0;
        for Made { name, size: one, .. } in self.made(inside) {
            size = size.saturating_add(one.saturating_mul(self.size_of_array(name + 1)));
        }
        size
    }

    /// How many are in `[4][2]`, 1 without brackets.
    fn size_of_array(&self, mut open: usize) -> u32 {
        let mut many: u32 = 1;
        while self.word(open) == "[" {
            many = many.saturating_mul(self.word(open + 1).trim_end_matches(['u', 'U']).parse().unwrap_or(1));
            open = self.partners[open] + 1;
        }
        // A thousand of the largest is far too much already, and the sum still fits.
        many.min(1 << 16)
    }

    /// Every name behind a type: `a` and `b` in `float2 a, b[4]`.
    fn made(&self, within: Range<usize>) -> Vec<Made> {
        let mut made = Vec::new();
        for at in within.clone().filter(|at| self.is_name(*at) && self.is_type(self.word(*at))) {
            let size = self.size(self.word(at));
            let mut name = self.template(at).unwrap_or(at) + 1;
            let is_reference = self.word(name) == "&";
            name += usize::from(is_reference);
            while name < within.end && self.is_name(name) && !self.is_type(self.word(name)) {
                made.push(Made { name, size, is_reference });
                let mut end = name + 1;
                while end < within.end && !matches!(self.word(end), "," | ";" | ")" | "]" | "}") {
                    end = self.partners[end].max(end) + 1;
                }
                if self.word(end) != "," {
                    break;
                }
                name = end + 1;
            }
        }
        made
    }

    /// What is one word to write can be a lot of work: a copy of a large value, a look into an array that has no room in the
    /// registers, a division of whole numbers.
    pub(super) fn weigh(&mut self) -> Result<(), Mistake> {
        let mut heavy: HashMap<&'a str, u32> = HashMap::new();
        let mut lists: HashMap<usize, u32> = HashMap::new();
        let mut memory: u32 = 0;
        let mut divides_many = false;
        for Made { name, size, is_reference } in self.made(0..self.words.len()) {
            let kind = self.kind_of(name);
            let work = self.work_of_copy(kind, size);
            if work > 0 {
                let known = heavy.entry(self.word(name)).or_default();
                *known = work.max(*known);
            }
            divides_many |= kind.ends_with(['2', '3', '4']) && !kind.contains(['x', 'f']) && !self.word(name).eq("px");
            let is_list = self.word(name + 1) == "[";
            let whole = size.saturating_mul(self.size_of_array(name + 1));
            if is_list {
                lists.insert(name, whole / 4);
            }
            let is_inside = || self.functions.iter().any(|function| function.body.contains(&name));
            if !is_reference && (size > 2 * VALUE || is_list) && is_inside() {
                memory = memory.saturating_add(whole);
            }
            if memory > MOST_MEMORY || whole > 16 * MOST_MEMORY {
                let says = format!("All arrays and structs in the functions together can hold up to {} numbers.", MOST_MEMORY / 4);
                return self.says(name, says);
            }
        }
        let mut sum: u32 = 0;
        let mut costs = Vec::with_capacity(self.words.len() + 1);
        costs.push(0);
        for at in 0..self.words.len() {
            sum = sum.saturating_add(self.work(at, &heavy, &lists, divides_many));
            costs.push(sum);
        }
        self.costs = costs;
        Ok(())
    }

    fn work(&self, at: usize, heavy: &HashMap<&str, u32>, lists: &HashMap<usize, u32>, divides_many: bool) -> u32 {
        let name = self.word(at);
        let is_call = self.word(at + 1) == "(";
        if self.words[at].kind == Kind::Name && is_call {
            if self.before(at) == "." && OF_A_PICTURE.contains(&name) {
                return 100;
            }
            if let Some(function) = self.functions.iter().find(|function| function.name == name) {
                return 3 + self.work_of_copy(function.gives, self.size(function.gives));
            }
            return HELPERS.iter().chain(&DEAR_MATHS).find(|(helper, _)| *helper == name).map_or(3, |(_, cost)| *cost);
        }
        let is_point = |at: usize| self.words.get(at).is_some_and(|word| word.kind == Kind::Number && word.text.contains('.'));
        match name {
            "%" | "%=" => 30,
            "/" | "/=" if !is_point(at + 1) && !is_point(at.wrapping_sub(1)) => {
                if divides_many {
                    30
                } else {
                    8
                }
            }
            "[" if !self.is_length(at + 1) => 40,
            _ if self.word(at + 1) == "." => 1,
            _ => 1 + heavy.get(name).copied().unwrap_or(0) + lists.get(&at).copied().unwrap_or(0),
        }
    }

    /// The type in front of a name something is made with.
    fn kind_of(&self, name: usize) -> &'a str {
        (0..name).rev().map(|at| self.word(at)).find(|word| self.is_type(word)).unwrap_or("")
    }

    /// Beyond the one for its name.
    fn work_of_copy(&self, kind: &str, size: u32) -> u32 {
        let is_struct = self.structs.iter().any(|(known, _)| *known == kind);
        match size {
            ..=VALUE => 0,
            // An array in it is looked into, so it lies in memory.
            _ if is_struct && size > 8 * VALUE => size / 2,
            _ => size / 4,
        }
    }
}
