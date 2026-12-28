//! Agents can use Freshcoat. They start this program with `--agent` and talk to it over its stdin and stdout, as MCP asks for.
//! That process draws and writes nothing: it hands what they want to the Freshcoat that runs, through a socket in the library's
//! folder, and only as long as Settings says so. Nothing of it can be reached over the network.
//!
//! `mcp` knows the protocol, `outside` is that process, `wire` what goes through the socket, `door` the app's end of it,
//! `agents` who is there and what they wait for, and `tools` what they can ask for.

mod about;
mod agents;
mod door;
mod mcp;
mod outside;
mod spec;
mod tools;
mod wire;

use std::path::Path;

pub use agents::{Agents, Deed};
pub use mcp::NAME;
pub use outside::{ARGUMENT, answer};

/// What somebody pastes into a terminal to let Claude Code in.
pub fn line_for_claude_code(program: &Path) -> String {
    format!("claude mcp add --scope user {NAME} -- {} {ARGUMENT}", quoted(&program.to_string_lossy()))
}

/// What the settings of most other agents take.
pub fn lines_for_others(program: &Path) -> String {
    let program = serde_json::Value::from(program.to_string_lossy());
    let server = format!("{{\n      \"command\": {program},\n      \"args\": [\"{ARGUMENT}\"]\n    }}");
    format!("{{\n  \"mcpServers\": {{\n    \"{NAME}\": {server}\n  }}\n}}")
}

/// As a shell reads it.
fn quoted(text: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '_' | '+' | ',' | ':' | '@');
    if !text.is_empty() && text.chars().all(is_plain) { text.to_owned() } else { format!("'{}'", text.replace('\'', r"'\''")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_holds_any_path() {
        let line = |path: &str| line_for_claude_code(Path::new(path));
        assert_eq!(line("/Applications/A.app/a"), "claude mcp add --scope user freshcoat -- /Applications/A.app/a --agent");
        assert_eq!(line("/My Apps/it's $5/a"), r"claude mcp add --scope user freshcoat -- '/My Apps/it'\''s $5/a' --agent");
        let others: serde_json::Value = serde_json::from_str(&lines_for_others(Path::new("/My \"Apps\"/a"))).unwrap();
        assert_eq!(others["mcpServers"]["freshcoat"], serde_json::json!({ "command": "/My \"Apps\"/a", "args": ["--agent"] }));
    }
}
