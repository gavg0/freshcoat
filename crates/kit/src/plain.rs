//! Names somebody else gave, without what could make a line say something else than it seems to.

/// Without marks that turn the direction of a line around.
pub fn straight(text: &str) -> String {
    let turns = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    text.chars().filter(|c| !c.is_control() && !turns(*c)).collect()
}

/// And without anything else that nobody sees. Emoji of several parts fall into those.
pub fn seen(text: &str) -> String {
    straight(text).chars().filter(|c| !matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}'..='\u{2065}' | '\u{feff}')).collect()
}
