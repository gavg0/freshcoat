//! MCP as much as Freshcoat needs of it: requests on lines, answers on lines, tools. It speaks the revision without a handshake
//! and the ones before that begin with `initialize`, because both kinds of agents are out there.
//! <https://modelcontextprotocol.io/specification/2026-07-28>

use serde_json::{Value, json};

use crate::{
    tools,
    wire::{Answer, Line, Who},
};

pub const NAME: &str = "freshcoat";

/// Every request says its version itself.
const MODERN: [&str; 1] = ["2026-07-28"];
/// `initialize` settles it once. The newest first.
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Freshcoat draws this Mac's wallpapers. A picture is a recipe, not an image: one shape, five colours from dark to light, \
a few effects on top, grain and a seed. It is drawn anew for every display, so you never give a size. \
For several pictures of one look, or more like one that is there, give draw a style: it makes them, and you save the good ones by their numbers. \
How to get good ones of your own: call look_around once and look at its sheets. Draw 6 to 12 different ideas with draw, all on one sheet. \
Look at them like a critical designer: is there one clear movement, enough dark and calm room for desktop icons, no mud and no noise? \
Change or drop the weak ones and draw again. Only then keep them with save_pictures, and bring them together with save_collection. \
What looks strong as a wallpaper is usually dark, large and quiet: one or no effect, colours that sit close together with one bright accent. \
The person sees everything you save at once and can undo it. Put something on their desktop only when they asked for it.";

/// What has to happen because of a line.
#[derive(Debug, PartialEq)]
pub enum Act {
    /// Goes back as it is.
    Say(Value),
    /// Now it is known who is there.
    Meet(Who),
    Call {
        reply: Reply,
        tool: String,
        arguments: Value,
    },
    /// Nobody waits for the answer to this one any more.
    Cancel(Value),
}

/// Whom an answer goes to, and how they read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub id: Value,
    is_modern: bool,
}

impl Reply {
    pub fn done(&self, answer: &Answer) -> Value {
        self.result(json!({ "content": answer.content, "isError": answer.is_error }))
    }

    fn result(&self, mut result: Value) -> Value {
        if self.is_modern {
            result["resultType"] = "complete".into();
            result["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": info() });
        }
        json!({ "jsonrpc": "2.0", "id": self.id, "result": result })
    }

    fn error(&self, code: i32, message: &str) -> Value {
        json!({ "jsonrpc": "2.0", "id": self.id, "error": { "code": code, "message": message } })
    }
}

fn info() -> Value {
    json!({ "name": NAME, "title": "Freshcoat", "version": env!("CARGO_PKG_VERSION") })
}

#[derive(Default)]
pub struct Session {
    who: Option<Who>,
}

impl Session {
    pub fn hear(&mut self, line: Line) -> Vec<Act> {
        let nobody = Reply { id: Value::Null, is_modern: false };
        match line {
            Line::Whole(line) => match serde_json::from_str(&line) {
                // One of the older revisions sends several at once.
                Ok(Value::Array(all)) if !all.is_empty() => all.into_iter().take(100).flat_map(|one| self.message(one)).collect(),
                Ok(one) => self.message(one),
                Err(_) => vec![Act::Say(nobody.error(-32700, "That line isn't JSON."))],
            },
            Line::NotText => vec![Act::Say(nobody.error(-32700, "That line isn't UTF-8."))],
            Line::TooLong => vec![Act::Say(nobody.error(-32600, "That line is too long. Send fewer pictures at once."))],
            Line::End | Line::Stuck => Vec::new(),
        }
    }

    fn message(&mut self, message: Value) -> Vec<Act> {
        let Some(method) = message["method"].as_str() else {
            // An answer to something nobody asked.
            let is_answer = message.get("result").or(message.get("error")).is_some();
            let nobody = Reply { id: Value::Null, is_modern: false };
            return if is_answer { Vec::new() } else { vec![Act::Say(nobody.error(-32600, "That isn't a request."))] };
        };
        let (params, meta) = (&message["params"], &message["params"]["_meta"]);
        let Some(id) = message.get("id").filter(|id| id.is_string() || id.is_number()) else {
            return match method {
                "notifications/cancelled" => vec![Act::Cancel(params["requestId"].clone())],
                _ => Vec::new(),
            };
        };
        let version = meta["io.modelcontextprotocol/protocolVersion"].as_str();
        let reply = Reply { id: id.clone(), is_modern: version.is_some() };
        if let Some(wrong) = version.filter(|version| !MODERN.contains(version)) {
            let mut error = reply.error(-32022, "Freshcoat doesn't speak this version of MCP.");
            error["error"]["data"] = json!({ "supported": MODERN, "requested": wrong });
            return vec![Act::Say(error)];
        }
        let mut acts: Vec<Act> = self.meet(&meta["io.modelcontextprotocol/clientInfo"]).into_iter().collect();
        if method == "initialize" {
            acts.extend(self.meet(&params["clientInfo"]));
        }
        acts.push(match method {
            "initialize" => {
                let asked = params["protocolVersion"].as_str();
                let version = asked.filter(|asked| LEGACY.contains(asked)).unwrap_or(LEGACY[0]);
                Act::Say(reply.result(json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": info(),
                    "instructions": INSTRUCTIONS,
                })))
            }
            "server/discover" => {
                let known = [&MODERN[..], &LEGACY[..]].concat();
                Act::Say(reply.result(json!({
                    "supportedVersions": known,
                    "capabilities": { "tools": {} },
                    "instructions": INSTRUCTIONS,
                    "ttlMs": 3_600_000,
                    "cacheScope": "public",
                })))
            }
            "ping" => Act::Say(reply.result(json!({}))),
            "tools/list" => {
                let mut list = json!({ "tools": tools::list() });
                if reply.is_modern {
                    (list["ttlMs"], list["cacheScope"]) = (3_600_000.into(), "public".into());
                }
                Act::Say(reply.result(list))
            }
            "tools/call" => match params["name"].as_str() {
                Some(tool) if tools::is_known(tool) => {
                    let arguments = params.get("arguments").filter(|given| !given.is_null()).cloned().unwrap_or(json!({}));
                    Act::Call { reply, tool: tool.to_owned(), arguments }
                }
                tool => {
                    let known = tools::names().collect::<Vec<_>>().join(", ");
                    let what = tool.map_or("A tool needs a name.".to_owned(), |tool| format!("There is no tool {tool:?}."));
                    Act::Say(reply.error(-32602, &format!("{what} There are: {known}.")))
                }
            },
            _ => Act::Say(reply.error(-32601, "Freshcoat only has tools.")),
        });
        acts
    }

    /// Something only when it is news.
    fn meet(&mut self, info: &Value) -> Option<Act> {
        let name = info["title"].as_str().or(info["name"].as_str())?;
        let who = Who::named(name);
        if self.who.as_ref() == Some(&who) {
            return None;
        }
        self.who = Some(who.clone());
        Some(Act::Meet(who))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hear(session: &mut Session, message: Value) -> Vec<Act> {
        session.hear(Line::Whole(message.to_string()))
    }

    fn said(acts: Vec<Act>) -> Value {
        match acts.into_iter().next_back() {
            Some(Act::Say(said)) => said,
            other => panic!("{other:?}"),
        }
    }

    fn modern(id: u64, method: &str, version: &str, mut params: Value) -> Value {
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": version,
            "io.modelcontextprotocol/clientInfo": { "name": "some-agent", "version": "1" },
            "io.modelcontextprotocol/clientCapabilities": {},
        });
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
    }

    #[test]
    fn an_agent_that_shakes_hands() {
        let mut session = Session::default();
        for (asked, given) in [("2025-06-18", "2025-06-18"), ("1999-01-01", "2025-11-25"), ("2024-11-05", "2024-11-05")] {
            let params = json!({ "protocolVersion": asked, "capabilities": {}, "clientInfo": { "name": "claude-code", "version": "2" } });
            let acts = hear(&mut session, json!({ "jsonrpc": "2.0", "id": "a", "method": "initialize", "params": params }));
            let is_first = asked == "2025-06-18";
            assert_eq!(acts.contains(&Act::Meet(Who { name: "Claude Code".into() })), is_first);
            let said = said(acts);
            assert_eq!((&said["id"], &said["result"]["protocolVersion"]), (&json!("a"), &json!(given)));
            assert!(said["result"]["serverInfo"]["version"].is_string() && said["result"]["instructions"].is_string());
            assert!(said["result"].get("resultType").is_none());
        }
        assert!(hear(&mut session, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_empty());
        assert_eq!(said(hear(&mut session, json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" })))["result"], json!({}));
        let list = said(hear(&mut session, json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" })));
        assert!(list["result"]["tools"].as_array().unwrap().len() >= 8 && list["result"].get("ttlMs").is_none());
    }

    #[test]
    fn an_agent_that_doesnt() {
        let mut session = Session::default();
        let acts = hear(&mut session, modern(1, "server/discover", "2026-07-28", json!({})));
        assert_eq!(acts[0], Act::Meet(Who { name: "Some Agent".into() }));
        let result = &said(acts)["result"];
        assert_eq!((&result["resultType"], &result["supportedVersions"][0]), (&json!("complete"), &json!("2026-07-28")));
        assert_eq!(result["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "freshcoat");
        let list = said(hear(&mut session, modern(2, "tools/list", "2026-07-28", json!({}))));
        assert!(list["result"]["ttlMs"].is_number() && list["result"]["resultType"] == "complete");
        let error = said(hear(&mut session, modern(3, "tools/list", "2031-01-01", json!({}))));
        assert_eq!((&error["error"]["code"], &error["error"]["data"]["supported"]), (&json!(-32022), &json!(["2026-07-28"])));
    }

    #[test]
    fn calls_and_what_isnt_one() {
        let mut session = Session::default();
        let call = |name: &str| json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name } });
        let acts = hear(&mut session, call("library"));
        let [Act::Call { reply, tool, arguments }] = &acts[..] else { panic!("{acts:?}") };
        assert_eq!((tool.as_str(), arguments), ("library", &json!({})));
        let done = reply.done(&Answer::problem("No"));
        assert_eq!(done["result"], json!({ "content": [{ "type": "text", "text": "No" }], "isError": true }));
        let error = said(hear(&mut session, call("format_disk")));
        assert_eq!(error["error"]["code"], -32602);
        assert!(error["error"]["message"].as_str().unwrap().contains("look_around"));
        assert_eq!(said(hear(&mut session, json!({ "id": 1, "method": "resources/list" })))["error"]["code"], -32601);
        let cancel = json!({ "method": "notifications/cancelled", "params": { "requestId": 7 } });
        assert_eq!(hear(&mut session, cancel), vec![Act::Cancel(json!(7))]);
        for (line, code) in
            [(Line::Whole("{half".into()), -32700), (Line::NotText, -32700), (Line::TooLong, -32600), (Line::Whole("[]".into()), -32600)]
        {
            assert_eq!(said(session.hear(line))["error"]["code"], code);
        }
        assert!(hear(&mut session, json!({ "id": 4, "result": {} })).is_empty());
        let both = json!([{ "id": 1, "method": "ping" }, { "id": 2, "method": "ping" }]);
        assert_eq!(hear(&mut session, both).len(), 2);
    }
}
