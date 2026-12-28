//! Where the text is changed: loops that ask whether they may go on, and an index that stays inside.

use std::{collections::HashMap, ops::Range};

use super::{MOST_ADDED, Mistake, Reader};

impl Reader<'_> {
    /// Every round of a loop asks whether it may go on.
    pub(super) fn loops(&mut self) -> Result<(), Mistake> {
        let mut tails: HashMap<usize, u32> = HashMap::new();
        for at in 0..self.words.len() {
            let line = self.words[at].line;
            let open = at + 1;
            match self.word(at) {
                "do" => {
                    let end = self.statement(at + 1, 0)?;
                    if self.word(end) != "while" {
                        return self.says(at, "A do needs its while.");
                    }
                    if self.word(end + 1) != "(" {
                        return self.says(end, "A loop needs its brackets.");
                    }
                    tails.insert(end, self.cost(at + 1..self.partners[end + 1] + 1));
                }
                "for" if self.word(open) == "(" => {
                    let close = self.partners[open];
                    let mut ends = Vec::new();
                    let mut inside = open + 1;
                    while inside < close {
                        if self.word(inside) == ";" {
                            ends.push(inside);
                        }
                        inside = if matches!(self.word(inside), "(" | "[" | "{") { self.partners[inside] + 1 } else { inside + 1 };
                    }
                    let &[first, second] = ends.as_slice() else {
                        return self.says(at, "A for loop looks like this: for (int i = 0; i < 8; i++) { \u{2026} }");
                    };
                    let cost = self.cost(open..self.statement(close + 1, 0)?);
                    self.ask(first + 1..second, cost, line);
                }
                "while" if self.word(open) == "(" => {
                    let close = self.partners[open];
                    let cost = match tails.get(&at) {
                        Some(cost) => *cost,
                        None => self.cost(open..self.statement(close + 1, 0)?),
                    };
                    self.ask(open + 1..close, cost, line);
                }
                "for" | "while" => return self.says(at, "A loop needs its brackets."),
                _ => {}
            }
        }
        Ok(())
    }

    fn ask(&mut self, condition: Range<usize>, cost: u32, line: u32) {
        let end = self.words[condition.end].at;
        if condition.is_empty() {
            self.added.put(end, &format!("own_go({cost},{line})"));
        } else {
            self.added.put(self.words[condition.start].at, "(");
            self.added.put(end, &format!(")&&own_go({cost},{line})"));
        }
    }

    /// The number of the word after the statement that starts here.
    fn statement(&self, at: usize, depth: usize) -> Result<usize, Mistake> {
        if depth > 60 {
            return self.says(at, "This goes too deep: put some of it into a function of its own.");
        }
        let next = |at: usize| self.statement(at, depth + 1);
        let after_brackets = |at: usize| match self.word(at) {
            "(" => Ok(self.partners[at] + 1),
            _ => self.says(at, "Here brackets are missing."),
        };
        match self.word(at) {
            "{" => Ok(self.partners[at] + 1),
            "for" | "while" | "switch" => next(after_brackets(at + 1)?),
            "if" => {
                let end = next(after_brackets(at + 1)?)?;
                if self.word(end) == "else" { next(end + 1) } else { Ok(end) }
            }
            "do" => Ok(after_brackets(next(at + 1)? + 1)? + 1),
            _ => {
                let mut end = at;
                loop {
                    match self.word(end) {
                        ";" => return Ok(end + 1),
                        "(" | "[" | "{" => end = self.partners[end] + 1,
                        "" | ")" | "]" | "}" => return self.says(at, "Something is missing here, a semicolon or what a loop repeats."),
                        _ => end += 1,
                    }
                }
            }
        }
    }

    /// Every index stays inside of what it looks into.
    pub(super) fn places(&mut self) -> Result<(), Mistake> {
        for body in self.functions.iter().map(|function| function.body.clone()).collect::<Vec<_>>() {
            for open in body.filter(|at| self.words[*at].is("[")).collect::<Vec<_>>() {
                if self.is_made_here(open) {
                    self.length(open)?;
                    continue;
                }
                // Back to where the thing starts that is looked into: `q.pal`, `a[i]`.
                let (mut start, mut depth) = (open, 0);
                loop {
                    let last = start - 1;
                    match self.word(last) {
                        "]" => {
                            start = self.partners[last];
                            depth += 1;
                            continue;
                        }
                        _ if self.is_name(last) => start = last,
                        _ => return self.says(open, "Put what stands before the [ into a value of its own first."),
                    }
                    if self.before(start) != "." {
                        break;
                    }
                    start -= 1;
                }
                if depth > 2 || self.word(open + 1) == "]" {
                    return self.says(open, "Up to three pairs of brackets with a number in each can stand behind each other.");
                }
                let from = self.words[start].at..self.words[open].at;
                let what = self.added.write_inner(self.code, from).replace('\n', " ");
                self.added.put_first(self.words[open].at + 1, &format!("own_ix({what},"));
                let close = self.partners[open];
                self.added.put(self.words[close].at, ")");
                if self.added.bytes > MOST_ADDED {
                    return self.says(open, "There are too many brackets inside of brackets. Put some of it into values of their own.");
                }
            }
        }
        Ok(())
    }

    /// `float a[4]`, also further back in `float a, b[4]`, and the second pair of `float a[4][2]`.
    pub(super) fn is_made_here(&self, open: usize) -> bool {
        let mut at = open;
        while self.before(at) == "]" {
            at = self.partners[at - 1];
        }
        let Some(name) = at.checked_sub(1).filter(|at| self.is_name(*at)) else { return false };
        if self.is_type(self.before(name)) {
            return true;
        }
        if self.before(name) != "," {
            return false;
        }
        let mut start = name;
        while start > 0 && !matches!(self.before(start), ";" | "{" | "(" | "[") {
            let last = start - 1;
            // `} float a, b[4]` starts after the bracket; `= {1, 2}, b[4]` goes on before it.
            if self.word(last) == "}" && !matches!(self.word(start), ",") {
                break;
            }
            start = self.partners[last].min(last);
        }
        let start = start + usize::from(matches!(self.word(start), "const" | "constant"));
        matches!(self.before(start), ";" | "{" | "}" | "const" | "constant") && self.is_type(self.word(start)) && self.is_name(start + 1)
    }
}
