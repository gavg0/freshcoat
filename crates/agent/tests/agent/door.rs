//! Who comes in, who doesn't, and what happens when somebody goes.

use std::{
    fs,
    io::{BufRead, Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixListener, net::UnixStream},
    time::Duration,
};

use gpui::{AppContext, AsyncApp};
use serde_json::{Value, json};

use crate::{
    client::{Client, Got, Room},
    tests,
};

tests![
    off_means_nobody_listens,
    a_client_stays_while_the_switch_moves,
    only_this_user_can_open_it,
    what_a_crash_left_is_no_obstacle,
    something_else_in_its_place_stays,
    an_agent_without_a_handshake,
    odd_lines_and_nothing_breaks,
    a_stranger_at_the_socket,
    one_that_asks_and_never_reads,
    everybody_gets_an_answer_to_everything,
    two_at_once_and_a_ninth,
    freshcoat_goes_in_the_middle,
    a_call_that_is_taken_back,
    they_go_when_nobody_talks_to_them_any_more,
    a_script_that_only_says_what_it_wants,
];

fn many() -> Value {
    let one = |seed: usize| json!({ "shape": "terrain", "seed": seed });
    json!({ "pictures": (0..12).map(one).collect::<Vec<_>>() })
}

async fn off_means_nobody_listens(cx: AsyncApp) {
    let room = Room::shut(&cx);
    let folder = room.desk.folder.root.join("agent");
    assert!(!folder.exists());
    let mut agent = Client::new(&room).await;
    agent.call("library", json!({})).await.says(&["agents aren't let in", "Connect an agent"]);
    fs::remove_file(room.desk.folder.root.join("running")).unwrap();
    let got = agent.call("library", json!({})).await.says(&["Freshcoat isn't open"]);
    assert!(got.failed && room.guests().is_empty() && !folder.exists());
}

async fn a_client_stays_while_the_switch_moves(cx: AsyncApp) {
    let room = Room::shut(&cx);
    let mut agent = Client::new(&room).await;
    assert!(agent.call("library", json!({})).await.failed);
    room.lets_in(true);
    agent.call("library", json!({})).await.fine().says(&["Collections", "On the desktop"]);
    assert_eq!(room.guests(), ["Claude Code"]);
    assert_eq!(room.last().as_deref(), Some("Claude Code: Looked around"));
    room.lets_in(false);
    assert!(room.guests().is_empty() && !room.desk.folder.root.join("agent").exists());
    assert!(agent.call("library", json!({})).await.failed);
    room.lets_in(true);
    agent.call("library", json!({})).await.fine();
}

async fn only_this_user_can_open_it(cx: AsyncApp) {
    let room = Room::new(&cx);
    let folder = room.desk.folder.root.join("agent");
    let mode = |file: &std::path::Path| fs::metadata(file).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&folder), mode(&folder.join("agent.sock"))), (0o700, 0o600));
}

async fn what_a_crash_left_is_no_obstacle(cx: AsyncApp) {
    let room = Room::shut(&cx);
    fs::create_dir(room.socket().parent().unwrap()).unwrap();
    // Nobody listens there any more.
    drop(UnixListener::bind(room.socket()).unwrap());
    let mut agent = Client::new(&room).await;
    agent.call("library", json!({})).await.says(&["agents aren't let in"]);
    room.lets_in(true);
    agent.call("library", json!({})).await.fine();
}

async fn something_else_in_its_place_stays(cx: AsyncApp) {
    let room = Room::shut(&cx);
    let file = room.socket();
    fs::create_dir(file.parent().unwrap()).unwrap();
    fs::write(&file, "mine").unwrap();
    room.lets_in(true);
    let problem = room.desk.cx.read_entity(&room.agents, |agents, _| (agents.is_open(), agents.problem().cloned()));
    assert!(!problem.0 && problem.1.is_some());
    assert_eq!(fs::read(&file).unwrap(), b"mine");
}

async fn an_agent_without_a_handshake(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::silent(&room);
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { "name": "codex", "version": "1" },
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    let found = agent.ask("server/discover", json!({ "_meta": meta })).await;
    assert_eq!(found["result"]["resultType"], "complete");
    let answer = agent.ask("tools/call", json!({ "_meta": meta, "name": "library", "arguments": {} })).await;
    assert_eq!(answer["result"]["resultType"], "complete");
    Got::of(&answer).fine();
    assert_eq!(room.guests(), ["Codex"]);
}

async fn odd_lines_and_nothing_breaks(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    for (line, code) in [(&b"{\"half\n"[..], -32700), (b"\xff\xfe\n", -32700), (b"[]\n", -32600), (b"7\n", -32600)] {
        agent.raw(line);
        assert_eq!(agent.next().await["error"]["code"], code);
    }
    let long = vec![b'x'; 5_000_000];
    agent.raw(&long);
    agent.raw(b"\n");
    assert_eq!(agent.next().await["error"]["code"], -32600);
    // Longer than the app takes, and short enough for the process between them.
    let got = agent.call("draw", json!({ "pictures": [{ "shape": "x".repeat(2_000_000) }] })).await;
    assert!(got.failed, "{}", got.text);
    // A line in two pieces with a pause.
    agent.raw(b"{\"jsonrpc\":\"2.0\",\"id\":\"slow\",\"met");
    room.desk.wait(300).await;
    agent.raw(b"hod\":\"ping\"}\n");
    assert_eq!(agent.next().await["id"], "slow");
    agent.call("library", json!({})).await.fine();
}

async fn a_stranger_at_the_socket(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let file = room.socket();
    let mut ends = Vec::new();
    for said in [
        "hello\n".to_owned(),
        "{\"say\":\"call\",\"id\":1,\"tool\":\"library\",\"arguments\":{}}\n".into(),
        format!("{}\n", "x".repeat(3_000_000)),
        "x".repeat(3_000_000),
    ] {
        let mut stream = UnixStream::connect(&file).unwrap();
        stream.set_write_timeout(Some(Duration::from_secs(5))).unwrap();
        ends.push(std::thread::spawn(move || {
            stream.write_all(said.as_bytes()).ok();
            stream.shutdown(std::net::Shutdown::Write).ok();
            stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).map(|_| answer)
        }));
    }
    // One that never says anything.
    let _silent = UnixStream::connect(&file).unwrap();
    agent.call("library", json!({})).await.fine();
    for end in ends {
        while !end.is_finished() {
            room.desk.wait(5).await;
        }
        // Closed, and nothing of the library was said.
        if let Ok(answer) = end.join().unwrap() {
            assert!(!answer.contains("Collections") && !answer.contains("elcome"), "{answer}");
        }
    }
    assert_eq!(room.guests(), ["Claude Code"]);
}

/// Somebody who came in without the process between.
fn inside(room: &Room) -> UnixStream {
    let mut stream = UnixStream::connect(room.socket()).unwrap();
    stream.write_all(b"{\"say\":\"hello\",\"who\":{\"name\":\"Flood\"}}\n").unwrap();
    stream
}

fn call(id: usize) -> String {
    format!("{{\"say\":\"call\",\"id\":{id},\"tool\":\"library\",\"arguments\":{{}}}}\n")
}

/// It has to wait itself then, and nobody else does.
async fn one_that_asks_and_never_reads(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let mut stream = inside(&room);
    stream.set_write_timeout(Some(Duration::from_secs(1))).unwrap();
    let flood = std::thread::spawn(move || {
        let is_stopped = (0..2_000_000).any(|id| stream.write_all(call(id).as_bytes()).is_err());
        (is_stopped, stream)
    });
    while !flood.is_finished() {
        let asked = std::time::Instant::now();
        agent.call("library", json!({})).await.fine();
        assert!(asked.elapsed() < Duration::from_secs(2), "{:?}", asked.elapsed());
    }
    assert!(flood.join().unwrap().0, "everything it said is kept somewhere");
}

async fn everybody_gets_an_answer_to_everything(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut stream = inside(&room);
    stream.write_all((1..=60).map(call).collect::<String>().as_bytes()).unwrap();
    let heard = std::thread::spawn(move || {
        let lines = std::io::BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
        let answers: Vec<Value> = lines.take(61).map(|line| serde_json::from_str(&line).unwrap()).collect();
        // The same number twice at a time is nothing a Freshcoat says.
        stream.write_all(call(1).repeat(5).as_bytes()).unwrap();
        let mut rest = String::new();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        (answers, stream.read_to_string(&mut rest).is_ok())
    });
    while !heard.is_finished() {
        room.desk.wait(5).await;
    }
    let (answers, has_ended) = heard.join().unwrap();
    let ids: std::collections::BTreeSet<u64> = answers.iter().filter_map(|answer| answer["id"].as_u64()).collect();
    assert_eq!(ids, (1..=60).collect());
    assert!(answers.iter().filter(|answer| answer["answer"]["isError"] == false).count() >= 17);
    assert!(has_ended, "it is still listened to");
}

async fn two_at_once_and_a_ninth(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut one = Client::new(&room).await;
    let mut other = Client::named("codex", &room).await;
    let ids = (one.begin("draw", many()), other.begin("draw", json!({ "pictures": [{ "shape": "pour" }] })));
    // The short one doesn't wait for all twelve of the other.
    let first = other.next().await;
    assert_eq!(first["id"], ids.1);
    assert!(one.hears(Duration::from_millis(1)).await.is_none(), "one waits for all of the other's pictures");
    let second = one.next().await;
    assert_eq!(second["id"], ids.0);
    assert_ne!(Got::of(&first).fine().pictures, Got::of(&second).fine().pictures);
    let mut more = Vec::new();
    for _ in 0..6 {
        more.push(Client::new(&room).await);
    }
    room.until_guests(8).await;
    let mut ninth = Client::new(&room).await;
    ninth.call("library", json!({})).await.says(&["8 agents are using Freshcoat"]);
    drop(more);
    room.until_guests(2).await;
    ninth.call("library", json!({})).await.fine();
}

async fn freshcoat_goes_in_the_middle(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let id = agent.begin("draw", many());
    room.until_guests(1).await;
    room.desk.wait(100).await;
    room.lets_in(false);
    let answer = agent.next().await;
    assert_eq!(answer["id"], id);
    assert!(Got::of(&answer).says(&["before this was done"]).failed);
    assert!(agent.call("library", json!({})).await.failed);
    assert!(agent.goes().await);
}

async fn a_call_that_is_taken_back(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    let first = agent.begin("draw", many());
    let second = agent.begin("library", json!({}));
    room.desk.wait(100).await;
    agent.say(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": first } }));
    let answer = agent.next().await;
    assert_eq!(answer["id"], second, "the one that was taken back is never answered");
    assert!(agent.hears(Duration::from_millis(400)).await.is_none());
}

/// `echo … | freshcoat --agent`
async fn a_script_that_only_says_what_it_wants(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::silent(&room);
    let wants = [agent.begin("library", json!({})), agent.begin("draw", json!({ "pictures": [{ "shape": "terrain" }] }))];
    agent.hangs_up();
    for _ in wants {
        let answer = agent.next().await;
        assert!(wants.contains(&answer["id"].as_u64().unwrap()));
        Got::of(&answer).fine();
    }
    assert!(agent.goes().await);
}

async fn they_go_when_nobody_talks_to_them_any_more(cx: AsyncApp) {
    let room = Room::new(&cx);
    let mut agent = Client::new(&room).await;
    room.until_guests(1).await;
    agent.begin("draw", many());
    assert!(agent.goes().await, "it stays although stdin is closed");
    room.until_guests(0).await;
}
