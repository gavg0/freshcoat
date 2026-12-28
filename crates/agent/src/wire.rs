//! What goes through the socket: one JSON object a line, in both directions.

use std::{
    io::{self, ErrorKind, Read, Write},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// As long as a line to the app may be. A shape file has up to 64 KB.
pub const MOST_ASKED: usize = 1 << 20;
/// And one from it, with a picture in it.
pub const MOST_ANSWERED: usize = 24 << 20;
/// Who begins a line ends it within this.
pub const PATIENCE: Duration = Duration::from_secs(20);

/// Who asks, as they say themselves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Who {
    pub name: String,
}

impl Who {
    /// "claude-code" is "Claude Code". Whatever could make a line on screen say something else is left out.
    pub fn named(name: &str) -> Self {
        let is_plain = |c: char| c.is_alphanumeric() || matches!(c, '.' | '(' | ')' | '\'' | '+' | '&');
        let spaced: String = name.chars().take(200).map(|c| if is_plain(c) { c } else { ' ' }).collect();
        let is_written = name.contains(' ');
        let words = spaced.split_whitespace().map(|word| {
            let mut letters = word.chars();
            match letters.next() {
                Some(first) if !is_written => first.to_uppercase().chain(letters).collect(),
                _ => word.to_owned(),
            }
        });
        let name: String = words.collect::<Vec<_>>().join(" ").chars().take(32).collect();
        Self { name: if name.trim().is_empty() { "An agent".into() } else { name.trim_end().to_owned() } }
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "camelCase")]
pub enum Asked {
    Hello { who: Who },
    Call { id: u64, tool: String, arguments: Value },
    Cancel { id: u64 },
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "camelCase")]
pub enum Answered {
    /// You can ask.
    Welcome,
    /// You can't, and nothing else comes.
    Refused {
        why: String,
    },
    Done {
        id: u64,
        answer: Answer,
    },
}

/// What a tool gives back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub content: Vec<Content>,
    #[serde(default)]
    pub is_error: bool,
}

/// As MCP writes it, so it goes on as it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Content {
    Text {
        text: String,
    },
    #[serde(rename_all = "camelCase")]
    Image {
        data: String,
        mime_type: String,
    },
}

impl Answer {
    pub fn text(text: impl Into<String>) -> Self {
        Self { content: vec![Content::Text { text: text.into() }], is_error: false }
    }

    /// It didn't work, and this is what to do instead.
    pub fn problem(text: impl Into<String>) -> Self {
        Self { is_error: true, ..Self::text(text) }
    }

    pub fn with_picture(mut self, jpeg: &[u8]) -> Self {
        self.content.push(Content::Image { data: base64(jpeg), mime_type: "image/jpeg".into() });
        self
    }
}

pub fn send(to: &mut impl Write, what: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(what)?;
    line.push(b'\n');
    to.write_all(&line)?;
    to.flush()
}

#[derive(Debug, PartialEq)]
pub enum Line {
    Whole(String),
    /// Longer than allowed. What is left of it was thrown away.
    TooLong,
    NotText,
    End,
    /// Half of one came, and nothing more.
    Stuck,
}

/// Reads line by line and never keeps more than one that is allowed.
pub struct Lines<R> {
    from: R,
    kept: Vec<u8>,
    looked: usize,
    most: usize,
    began: Option<Instant>,
    /// Nothing was said so far, and an empty line doesn't count.
    expects: bool,
    skips: bool,
}

impl<R: Read> Lines<R> {
    pub fn new(from: R, most: usize) -> Self {
        Self { from, kept: Vec::new(), looked: 0, most, began: None, expects: false, skips: false }
    }

    /// Somebody who says nothing at all isn't waited for either.
    pub fn expecting(mut self) -> Self {
        (self.began, self.expects) = (Some(Instant::now()), true);
        self
    }

    /// With `patience`, `from` has to give up reading every now and then (`set_read_timeout`), or nobody looks at the clock.
    pub fn next(&mut self, patience: Option<Duration>) -> io::Result<Line> {
        loop {
            if let Some(end) = self.kept[self.looked..].iter().position(|byte| *byte == b'\n').map(|at| at + self.looked) {
                let rest = self.kept.split_off(end + 1);
                let mut line = std::mem::replace(&mut self.kept, rest);
                self.looked = 0;
                line.pop();
                let is_empty = !self.skips && line.iter().all(u8::is_ascii_whitespace);
                if !(is_empty && self.expects) {
                    (self.began, self.expects) = ((!self.kept.is_empty()).then(Instant::now), false);
                }
                if std::mem::take(&mut self.skips) {
                    return Ok(Line::TooLong);
                }
                if is_empty {
                    continue;
                }
                return Ok(String::from_utf8(line).map_or(Line::NotText, Line::Whole));
            }
            self.looked = self.kept.len();
            if self.kept.len() > self.most {
                self.skips = true;
            }
            if self.skips {
                (self.kept, self.looked) = (Vec::new(), 0);
            }
            if patience.is_some_and(|most| self.began.is_some_and(|began| began.elapsed() > most)) {
                return Ok(Line::Stuck);
            }
            let mut chunk = [0; 16 * 1024];
            match self.from.read(&mut chunk) {
                Ok(0) => return Ok(Line::End),
                Ok(count) => {
                    self.began.get_or_insert_with(Instant::now);
                    self.kept.extend_from_slice(&chunk[..count]);
                }
                Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(error) => return Err(error),
            }
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let whole = three.iter().fold(0u32, |sum, byte| sum << 8 | u32::from(*byte)) << (8 * (3 - three.len()));
        for at in 0..4 {
            text.push(if at <= three.len() { LETTERS[(whole >> (18 - 6 * at) & 63) as usize] as char } else { '=' });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives what it has piece by piece, and then nothing for ever.
    struct Slow(Vec<&'static [u8]>);

    impl Read for Slow {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            if self.0.is_empty() {
                std::thread::sleep(Duration::from_millis(5));
                return Err(ErrorKind::WouldBlock.into());
            }
            let piece = self.0.remove(0);
            into[..piece.len()].copy_from_slice(piece);
            Ok(piece.len())
        }
    }

    #[test]
    fn lines_come_in_pieces() {
        let mut lines = Lines::new(&b"one\n\n  \ntwo\nthree"[..], 100);
        for wanted in ["one", "two"] {
            assert_eq!(lines.next(None).unwrap(), Line::Whole(wanted.into()));
        }
        assert_eq!(lines.next(None).unwrap(), Line::End);
        let mut lines = Lines::new(Slow(vec![b"o", b"ne\ntw", b"o\n"]), 100);
        let patience = Some(Duration::from_millis(200));
        assert_eq!(lines.next(patience).unwrap(), Line::Whole("one".into()));
        assert_eq!(lines.next(patience).unwrap(), Line::Whole("two".into()));
    }

    #[test]
    fn half_a_line_isnt_waited_for_for_ever() {
        let mut lines = Lines::new(Slow(vec![b"one\nhal"]), 100);
        let patience = Some(Duration::from_millis(40));
        assert_eq!(lines.next(patience).unwrap(), Line::Whole("one".into()));
        assert_eq!(lines.next(patience).unwrap(), Line::Stuck);
    }

    #[test]
    fn an_empty_line_says_nothing() {
        let mut lines = Lines::new(Slow(vec![b"\n", b" \n"]), 100).expecting();
        assert_eq!(lines.next(Some(Duration::from_millis(40))).unwrap(), Line::Stuck);
    }

    #[test]
    fn a_line_without_an_end_takes_no_memory() {
        let long = [vec![b'x'; 200_000], b"\nnext\n".to_vec()].concat();
        let mut lines = Lines::new(&long[..], 1000);
        assert_eq!(lines.next(None).unwrap(), Line::TooLong);
        assert!(lines.kept.capacity() < 40_000);
        assert_eq!(lines.next(None).unwrap(), Line::Whole("next".into()));
        assert_eq!(Lines::new(&b"\xff\xfe\n"[..], 10).next(None).unwrap(), Line::NotText);
    }

    #[test]
    fn names_are_only_names() {
        for (said, shown) in [
            ("claude-code", "Claude Code"),
            ("Claude Desktop", "Claude Desktop"),
            ("codex_mcp_client", "Codex Mcp Client"),
            ("", "An agent"),
            ("\u{202e}\n\t", "An agent"),
            ("a\u{202e}b\nUpdate now", "a b Update now"),
        ] {
            assert_eq!(Who::named(said).name, shown);
        }
        assert_eq!(Who::named(&"x".repeat(10_000)).name.chars().count(), 32);
    }

    #[test]
    fn pictures_are_written_as_everybody_reads_them() {
        for (bytes, text) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
        assert_eq!(base64(&[255, 254, 253]), "//79");
    }

    #[test]
    fn content_is_written_as_mcp_has_it() {
        let answer = Answer::text("Hello").with_picture(b"foo");
        let text = serde_json::to_string(&answer.content).unwrap();
        assert_eq!(text, r#"[{"type":"text","text":"Hello"},{"type":"image","data":"Zm9v","mimeType":"image/jpeg"}]"#);
        assert_eq!(serde_json::from_str::<Vec<Content>>(&text).unwrap(), answer.content);
    }
}
