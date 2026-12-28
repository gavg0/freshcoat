//! The process an agent starts. It speaks MCP with the agent and hands every wish to the Freshcoat that runs.

use std::{
    collections::HashMap,
    ffi::OsStr,
    fs,
    io::{self, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::{
    door,
    mcp::{Act, Reply, Session},
    wire::{Answer, Answered, Asked, Line, Lines, MOST_ANSWERED, MOST_ASKED, Who, send},
};

pub const ARGUMENT: &str = "--agent";

/// So long it stays for what it still owes when nobody says anything any more.
const LAST: Duration = Duration::from_secs(20);

const CLOSED: &str = "Freshcoat isn't open. Ask the person to open it, then try again.";
const OFF: &str = "Freshcoat is open, but agents aren't let in. Ask the person to switch on \u{201c}Connect an agent\u{201d} in Freshcoat's Settings, then try again.";
const WENT: &str = "Freshcoat was closed, or agents aren't let in any more, before this was done. Look at the library before you do it once more: \
                    a part of it may be there.";

/// Whether an agent started this process. Then it has gone by now, and there is nothing else to do.
pub fn answer(library: &Path) -> bool {
    if std::env::args_os().nth(1).as_deref() != Some(OsStr::new(ARGUMENT)) {
        return false;
    }
    serve(library, io::stdin(), io::stdout());
    true
}

type Out = Arc<Mutex<Box<dyn Write + Send>>>;

fn lock<T: ?Sized>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Until the agent closes its end.
fn serve(library: &Path, from: impl io::Read, to: impl Write + Send + 'static) {
    let out: Out = Arc::new(Mutex::new(Box::new(to)));
    let mut session = Session::default();
    let mut link = Link { library: library.to_owned(), who: Who::named(""), out: out.clone(), line: None, next: 0 };
    let mut lines = Lines::new(from, MOST_ASKED * 4);
    while let Ok(line) = lines.next(None) {
        if line == Line::End {
            return link.last_answers();
        }
        for act in session.hear(line) {
            match act {
                Act::Say(said) => say(&out, &said),
                Act::Meet(who) => link.meet(who),
                Act::Call { reply, tool, arguments } => link.call(reply, tool, arguments),
                Act::Cancel(id) => link.cancel(&id),
            }
        }
    }
}

fn say(out: &Out, what: &Value) {
    // When nobody reads any more, stdin ends, too.
    send(&mut *lock(out), what).ok();
}

/// What is still to come, by the number the app knows it by.
type Waiting = Arc<Mutex<HashMap<u64, Reply>>>;

struct Inside {
    stream: UnixStream,
    waiting: Waiting,
    /// Set when the app went.
    is_over: Arc<Mutex<bool>>,
}

struct Link {
    library: PathBuf,
    who: Who,
    out: Out,
    line: Option<Inside>,
    next: u64,
}

impl Link {
    /// Comes in at once, so that Settings can say who is there. When it can't, the first call says why.
    fn meet(&mut self, who: Who) {
        self.who = who;
        if let Some(line) = &mut self.line {
            send(&mut line.stream, &Asked::Hello { who: self.who.clone() }).ok();
        } else {
            self.come_in().ok();
        }
    }

    fn call(&mut self, reply: Reply, tool: String, arguments: Value) {
        self.next += 1;
        let call = Asked::Call { id: self.next, tool, arguments };
        // The one it knew may have gone and another may be there since.
        for _ in 0..2 {
            if self.line.as_ref().is_none_or(|line| *lock(&line.is_over)) {
                self.line = None;
                if let Err(why) = self.come_in() {
                    return say(&self.out, &reply.done(&Answer::problem(why)));
                }
            }
            let Some(line) = &mut self.line else { return };
            lock(&line.waiting).insert(self.next, reply.clone());
            if send(&mut line.stream, &call).is_ok() {
                return;
            }
            let is_mine = lock(&line.waiting).remove(&self.next).is_some();
            self.line = None;
            if !is_mine {
                // Whoever reads has said already that it went.
                return;
            }
        }
        say(&self.out, &reply.done(&Answer::problem(WENT)));
    }

    /// A script says what it wants, closes its end and only then listens.
    fn last_answers(&self) {
        let until = Instant::now() + LAST;
        let owes = || self.line.as_ref().is_some_and(|line| !lock(&line.waiting).is_empty());
        while owes() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        // Taken out a moment before it is said.
        drop(lock(&self.out));
    }

    fn cancel(&mut self, id: &Value) {
        let Some(line) = &mut self.line else { return };
        let mine = lock(&line.waiting).iter().find(|(_, reply)| reply.id == *id).map(|(id, _)| *id);
        if let Some(id) = mine {
            // From here on nobody may answer it.
            lock(&line.waiting).remove(&id);
            send(&mut line.stream, &Asked::Cancel { id }).ok();
        }
    }

    fn come_in(&mut self) -> Result<(), String> {
        let away = |_: io::Error| if is_running(&self.library) { OFF.to_owned() } else { CLOSED.to_owned() };
        let mut stream = UnixStream::connect(door::socket(&self.library)).map_err(away)?;
        if !door::is_same_user(&stream) {
            return Err("Something else is in Freshcoat's place. Nothing was sent to it.".into());
        }
        let prepared = stream.set_read_timeout(Some(Duration::from_secs(1))).and_then(|()| stream.try_clone()).map_err(away)?;
        send(&mut stream, &Asked::Hello { who: self.who.clone() }).map_err(away)?;
        let mut lines = Lines::new(prepared, MOST_ANSWERED).expecting();
        match lines.next(Some(Duration::from_secs(5))).map_err(away)? {
            Line::Whole(line) => match serde_json::from_str(&line) {
                Ok(Answered::Welcome) => {}
                Ok(Answered::Refused { why }) => return Err(why),
                _ => return Err("The Freshcoat that runs is another version. Ask the person to end it with ⌥⌘Q and open it again.".into()),
            },
            _ => return Err("Freshcoat doesn't answer. Try again in a moment.".into()),
        }
        let line = Inside { stream, waiting: Waiting::default(), is_over: Arc::default() };
        let (waiting, is_over, out) = (line.waiting.clone(), line.is_over.clone(), self.out.clone());
        thread::spawn(move || {
            let why = read(&mut lines, &waiting, &out);
            *lock(&is_over) = true;
            for (_, reply) in lock(&waiting).drain() {
                say(&out, &reply.done(&Answer::problem(&why)));
            }
        });
        self.line = Some(line);
        Ok(())
    }
}

/// Hands the answers on, until there are no more, and says why.
fn read(lines: &mut Lines<UnixStream>, waiting: &Waiting, out: &Out) -> String {
    while let Ok(Line::Whole(line)) = lines.next(Some(Duration::from_secs(60))) {
        match serde_json::from_str(&line) {
            Ok(Answered::Done { id, answer }) => {
                // Who waits for the last answer sees that it is gone only once it is said.
                let mut out = lock(out);
                // Taken out while nobody else can, so a cancelled one is never answered.
                let reply = lock(waiting).remove(&id);
                if let Some(reply) = reply {
                    send(&mut *out, &reply.done(&answer)).ok();
                }
            }
            Ok(Answered::Refused { why }) => return why,
            Ok(Answered::Welcome) => {}
            Err(_) => break,
        }
    }
    WENT.to_owned()
}

/// Whether the Freshcoat of this library is there. It left its number in its lock.
fn is_running(library: &Path) -> bool {
    let number = fs::read_to_string(library.join("running")).ok();
    let number = number.and_then(|text| text.split_whitespace().next()?.parse::<i32>().ok()).filter(|number| *number > 0);
    // SAFETY: signal 0 only asks whether it is there.
    number.is_some_and(|number| unsafe { libc::kill(number, 0) } == 0)
}
