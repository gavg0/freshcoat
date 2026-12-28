//! An agent: a process like the one Claude Code starts, and lines.

use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    thread,
    time::Duration,
};

use async_channel::Receiver;
use freshcoat_agent::Agents;
use freshcoat_model::WallpaperModel;
use gpui::{AppContext, AsyncApp, Entity, FutureExt};
use serde_json::{Value, json};

use crate::desk::{Desk, laptop};

/// A library with a window that is open, and agents that may come in.
pub struct Room {
    pub desk: Desk,
    pub agents: Entity<Agents>,
}

impl Room {
    pub fn new(cx: &AsyncApp) -> Self {
        let room = Self::shut(cx);
        room.lets_in(true);
        room
    }

    pub fn shut(cx: &AsyncApp) -> Self {
        let desk = Desk::new(vec![laptop()], false, cx.clone());
        // As the app that has the library does.
        std::fs::write(desk.folder.root.join("running"), format!("{} ", std::process::id())).unwrap();
        desk.go(WallpaperModel::page_opened);
        let model = desk.model.clone();
        let agents = cx.clone().update(|cx| cx.new(|cx| Agents::new(model, cx)));
        Self { desk, agents }
    }

    /// On the shortest way, as a socket needs it.
    pub fn socket(&self) -> PathBuf {
        self.desk.folder.root.canonicalize().unwrap().join("agent").join("agent.sock")
    }

    pub fn lets_in(&self, does: bool) {
        self.desk.go(|model, cx| model.set_lets_agents_in(does, cx));
    }

    pub fn guests(&self) -> Vec<String> {
        self.desk.cx.read_entity(&self.agents, |agents, _| agents.guests().iter().map(ToString::to_string).collect())
    }

    pub fn last(&self) -> Option<String> {
        self.desk.cx.read_entity(&self.agents, |agents, _| agents.last().map(|deed| format!("{}: {}", deed.who, deed.what)))
    }

    pub async fn until_guests(&self, count: usize) {
        for _ in 0..2000 {
            if self.guests().len() == count {
                return;
            }
            self.desk.wait(5).await;
        }
        panic!("{:?} are there instead of {count}", self.guests());
    }
}

/// What a call came to.
#[derive(Debug, PartialEq)]
pub struct Got {
    pub text: String,
    pub pictures: Vec<String>,
    pub failed: bool,
}

impl Got {
    pub fn of(answer: &Value) -> Self {
        let content = answer["result"]["content"].as_array().unwrap_or_else(|| panic!("{answer}"));
        let all = |kind: &str, field: &str| {
            content.iter().filter(|one| one["type"] == kind).filter_map(|one| one[field].as_str()).map(str::to_owned).collect::<Vec<_>>()
        };
        Self { text: all("text", "text").join("\n"), pictures: all("image", "data"), failed: answer["result"]["isError"] == true }
    }

    #[track_caller]
    pub fn fine(self) -> Self {
        assert!(!self.failed, "{}", self.text);
        self
    }

    #[track_caller]
    pub fn says(self, what: &[&str]) -> Self {
        for what in what {
            assert!(self.text.contains(what), "no {what:?} in:\n{}", self.text);
        }
        self
    }

    /// The first word of every line that names something.
    pub fn ids(&self) -> Vec<String> {
        let ids = self.text.lines().filter(|line| line.contains("  \"")).filter_map(|line| line.split_whitespace().next());
        ids.map(str::to_owned).collect()
    }
}

pub struct Client {
    process: Child,
    input: Option<ChildStdin>,
    lines: Receiver<Value>,
    next: u64,
    cx: AsyncApp,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.process.kill().ok();
        self.process.wait().ok();
    }
}

impl Client {
    /// Not a word was said yet.
    pub fn silent(room: &Room) -> Self {
        let mut process = Command::new(std::env::current_exe().unwrap())
            .arg("--agent")
            .env("FRESHCOAT_SUPPORT_DIR", &room.desk.folder.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tell, lines) = async_channel::unbounded();
        let output = BufReader::new(process.stdout.take().unwrap());
        thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                // Anything else on stdout breaks the protocol.
                let value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("{line:?} isn't JSON"));
                if tell.send_blocking(value).is_err() {
                    return;
                }
            }
        });
        Self { input: process.stdin.take(), process, lines, next: 0, cx: room.desk.cx.clone() }
    }

    pub async fn named(name: &str, room: &Room) -> Self {
        let mut own = Self::silent(room);
        let params = json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": name, "version": "1" } });
        let answer = own.ask("initialize", params).await;
        assert_eq!(answer["result"]["protocolVersion"], "2025-11-25");
        own.say(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        own
    }

    pub async fn new(room: &Room) -> Self {
        Self::named("claude-code", room).await
    }

    pub fn raw(&mut self, bytes: &[u8]) {
        let input = self.input.as_mut().expect("it was hung up");
        input.write_all(bytes).unwrap();
        input.flush().unwrap();
    }

    pub fn say(&mut self, message: &Value) {
        self.raw(format!("{message}\n").as_bytes());
    }

    /// Hands a call in and gives its number.
    pub fn begin(&mut self, tool: &str, arguments: Value) -> u64 {
        self.next += 1;
        let params = json!({ "name": tool, "arguments": arguments });
        self.say(&json!({ "jsonrpc": "2.0", "id": self.next, "method": "tools/call", "params": params }));
        self.next
    }

    /// None: nothing came in this time.
    pub async fn hears(&self, within: Duration) -> Option<Value> {
        let executor = self.cx.background_executor().clone();
        self.lines.recv().with_timeout(within, &executor).await.ok()?.ok()
    }

    pub async fn next(&self) -> Value {
        self.hears(Duration::from_secs(60)).await.expect("no answer came")
    }

    pub async fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        self.say(&json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params }));
        let answer = self.next().await;
        assert_eq!(answer["id"], self.next, "{answer}");
        answer
    }

    pub async fn call(&mut self, tool: &str, arguments: Value) -> Got {
        let id = self.begin(tool, arguments);
        let answer = self.next().await;
        assert_eq!(answer["id"], id, "{answer}");
        Got::of(&answer)
    }

    pub fn hangs_up(&mut self) {
        self.input = None;
    }

    /// Hangs up, and says whether the process went by itself.
    pub async fn goes(&mut self) -> bool {
        self.hangs_up();
        for _ in 0..3000 {
            if self.process.try_wait().unwrap().is_some() {
                return true;
            }
            self.cx.background_executor().timer(Duration::from_millis(5)).await;
        }
        false
    }
}
