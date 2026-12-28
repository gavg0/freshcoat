//! What is new, as the page on GitHub has it, in plain lines. No links and no pictures: it is only there to be read.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Line {
    Title(String),
    Item(String),
    Text(String),
}

/// Lines, and letters in each of them.
const MOST: (usize, usize) = (40, 400);

pub fn read(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let (mut in_comment, mut in_code) = (false, false);
    for line in text.lines() {
        let line = without_comments(line, &mut in_comment);
        let line = line.trim();
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        let rest = line.trim_start_matches('#');
        let (is_title, line) = (rest.len() < line.len() && rest.starts_with(' '), if rest.starts_with(' ') { rest } else { line });
        let item = ["- ", "* ", "+ "].iter().find_map(|mark| line.strip_prefix(mark));
        let words = plain(item.unwrap_or(line));
        // GitHub adds a line with nothing but a link to all changes.
        if in_code || !words.chars().any(char::is_alphanumeric) || words.starts_with("Full Changelog") {
            continue;
        }
        lines.push(match item {
            _ if is_title => Line::Title(words),
            Some(_) => Line::Item(words),
            None => Line::Text(words),
        });
        if lines.len() == MOST.0 {
            break;
        }
    }
    lines
}

fn without_comments(line: &str, inside: &mut bool) -> String {
    let (mut kept, mut rest) = (String::new(), line);
    loop {
        let mark = if *inside { "-->" } else { "<!--" };
        let Some(at) = rest.find(mark) else { break };
        if !*inside {
            kept.push_str(&rest[..at]);
        }
        rest = &rest[at + mark.len()..];
        *inside = !*inside;
    }
    if !*inside {
        kept.push_str(rest);
    }
    kept
}

/// `**Bold** and [a link](https://…)` without its marks.
fn plain(line: &str) -> String {
    let mut words = String::new();
    let mut rest = line;
    while let Some(at) = rest.find('[') {
        let label = rest[at..].find("](").map(|end| (&rest[at + 1..at + end], &rest[at + end + 2..]));
        let Some((label, end)) = label.and_then(|(label, after)| Some((label, &after[after.find(')')? + 1..]))) else { break };
        let before = &rest[..at];
        words.push_str(before.strip_suffix('!').unwrap_or(before));
        if !before.ends_with('!') {
            words.push_str(label);
        }
        rest = end;
    }
    words.push_str(rest);
    let words = words.replace("**", "").replace("__", "").replace('`', "");
    let words: String = words.chars().filter(|letter| !is_hidden(*letter)).collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    match words.char_indices().nth(MOST.1) {
        Some((at, _)) => format!("{}…", words[..at].trim_end()),
        None => words,
    }
}

/// Letters that turn the direction of the others, or can't be seen.
fn is_hidden(letter: char) -> bool {
    letter.is_control() && !letter.is_whitespace()
        || matches!(letter, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_without_the_marks() {
        let text = "## What is new\r\n\r\n- **Shuffle** remembers `more`\r\n* See [the page](https://example.com/a_b) for it\r\n<!-- for\r\nmyself -->\r\n\
                    Thanks to everybody!\r\n![A picture](https://example.com/a.png)\r\n---\r\n```sh\r\nrm -rf /\r\n```\r\n\
                    **Full Changelog**: https://github.com/gavg0/freshcoat/compare/v0.5.0...v0.5.1";
        assert_eq!(
            read(text),
            [
                Line::Title("What is new".into()),
                Line::Item("Shuffle remembers more".into()),
                Line::Item("See the page for it".into()),
                Line::Text("Thanks to everybody!".into()),
            ]
        );
    }

    #[test]
    fn whatever_stands_there_it_stays_readable() {
        assert_eq!(read(""), []);
        assert_eq!(read("#1 is fixed"), [Line::Text("#1 is fixed".into())]);
        assert_eq!(read("a [b] c [d](e"), [Line::Text("a [b] c [d](e".into())]);
        assert_eq!(read("ab\u{202E}cd\u{7}"), [Line::Text("abcd".into())]);
        assert_eq!(read(&"- one\n".repeat(500)).len(), MOST.0);
        let Line::Text(long) = &read(&"ä".repeat(5000))[0] else { panic!() };
        assert_eq!(long.chars().count(), MOST.1 + 1);
    }
}
