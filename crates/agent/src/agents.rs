//! Who is there, what they wait for, and what they did.

use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    time::{Duration, Instant},
};

use async_channel::{Receiver, Sender};
use freshcoat_model::WallpaperModel;
use gpui::{Context, Entity, SharedString, Task};
use serde_json::Value;

use crate::{
    door::{self, Door, News},
    tools::{self, Desk, Turns},
    wire::Who,
};

/// So much of what agents say is on its way. They wait when nobody comes to hear more.
const NEWS: usize = 64;
/// After so many the window has its turn.
const AT_ONCE: usize = 16;

struct Call {
    id: u64,
    tool: String,
    arguments: Value,
}

struct Inside {
    line: door::Guest,
    who: Who,
    waiting: VecDeque<Call>,
    /// Dropped, it stops.
    running: Option<(u64, Task<()>)>,
}

/// What one of them did last.
#[derive(Clone, Debug)]
pub struct Deed {
    pub who: SharedString,
    /// "Made 9 pictures and the collection Night Rain"
    pub what: SharedString,
    pub at: Instant,
}

/// Lets agents in while Settings says so.
pub struct Agents {
    model: Entity<WallpaperModel>,
    library: PathBuf,
    door: Option<Door>,
    problem: Option<SharedString>,
    inside: BTreeMap<u64, Inside>,
    last: Option<Deed>,
    turns: Turns,
    looks: Turns,
    tell: Sender<News>,
    _hears: Task<()>,
}

impl Agents {
    /// For the Freshcoat that has this library to itself. No other may open a door in it.
    pub fn new(model: Entity<WallpaperModel>, cx: &mut Context<Self>) -> Self {
        let (tell, heard): (_, Receiver<News>) = async_channel::bounded(NEWS);
        cx.observe(&model, |own, _, cx| own.look(cx)).detach();
        cx.on_app_quit(|own, _| {
            own.door = None;
            std::future::ready(())
        })
        .detach();
        let hears = cx.spawn(async move |this, cx| {
            for count in 1_usize.. {
                let Ok(news) = heard.recv().await else { return };
                if this.update(cx, |own, cx| own.hear(news, cx)).is_err() {
                    return;
                }
                if count.is_multiple_of(AT_ONCE) {
                    cx.background_executor().timer(Duration::from_millis(4)).await;
                }
            }
        });
        let mut own = Self {
            library: model.read(cx).folder.root.clone(),
            model,
            door: None,
            problem: None,
            inside: BTreeMap::new(),
            last: None,
            turns: Turns::default(),
            looks: Turns::default(),
            tell,
            _hears: hears,
        };
        own.look(cx);
        own
    }

    /// Why nobody can come in although they may.
    pub fn problem(&self) -> Option<&SharedString> {
        self.problem.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.door.is_some()
    }

    /// Who is connected.
    pub fn guests(&self) -> Vec<SharedString> {
        self.inside.values().map(|inside| inside.who.name.clone().into()).collect()
    }

    pub fn last(&self) -> Option<&Deed> {
        self.last.as_ref()
    }

    /// Opens or shuts the door as Settings says.
    fn look(&mut self, cx: &mut Context<Self>) {
        let wanted = self.model.read(cx).lets_agents_in();
        if self.door.as_ref().is_some_and(Door::is_gone) {
            self.door = None;
        }
        if wanted == self.door.is_some() {
            return;
        }
        if !wanted {
            self.door = None;
            self.problem = None;
            // What one of them waits for isn't done any more.
            self.inside.clear();
            return cx.notify();
        }
        let problem = match Door::open(&self.library, self.tell.clone()) {
            Ok(door) => {
                self.door = Some(door);
                None
            }
            Err(error) => Some(SharedString::from(error.to_string())),
        };
        if self.door.is_some() || self.problem != problem {
            self.problem = problem;
            cx.notify();
        }
    }

    fn hear(&mut self, news: News, cx: &mut Context<Self>) {
        // One that came just before the door was shut.
        if self.door.is_none() {
            return;
        }
        match news {
            News::Came(line, who) => match self.inside.get_mut(&line.id) {
                Some(known) => known.who = who,
                None => _ = self.inside.insert(line.id, Inside { line, who, waiting: VecDeque::new(), running: None }),
            },
            News::Left(guest) => _ = self.inside.remove(&guest),
            News::Call { guest, id, tool, arguments } => {
                let Some(inside) = self.inside.get_mut(&guest) else { return };
                inside.waiting.push_back(Call { id, tool, arguments });
                self.go_on(guest, cx);
            }
            News::Cancel { guest, id } => {
                let Some(inside) = self.inside.get_mut(&guest) else { return };
                inside.line.forget(id);
                inside.waiting.retain(|call| call.id != id);
                if inside.running.take_if(|(running, _)| *running == id).is_some() {
                    self.go_on(guest, cx);
                }
            }
        }
        cx.notify();
    }

    /// One call after the other, in the order they came.
    fn go_on(&mut self, guest: u64, cx: &mut Context<Self>) {
        let Some(inside) = self.inside.get_mut(&guest).filter(|inside| inside.running.is_none()) else { return };
        let Some(Call { id, tool, arguments }) = inside.waiting.pop_front() else { return };
        let who = inside.who.name.clone();
        let desk = Desk { who: who.clone(), model: self.model.clone(), turns: self.turns.clone(), looks: self.looks.clone() };
        self.model.update(cx, WallpaperModel::agent_called);
        let called = tools::call(desk, tool.clone(), arguments, cx);
        let task = cx.spawn(async move |this, cx| {
            let answer = called.await;
            this.update(cx, |own, cx| {
                own.model.update(cx, WallpaperModel::agent_called);
                if !answer.is_error {
                    let what = tools::deed(&tool).map(str::to_owned).or_else(|| own.model.read(cx).agents_did()).unwrap_or_default();
                    own.last = Some(Deed { who: who.into(), what: capital(&what).into(), at: Instant::now() });
                }
                let Some(inside) = own.inside.get_mut(&guest) else { return };
                inside.line.answer(id, answer);
                inside.running = None;
                own.go_on(guest, cx);
                cx.notify();
            })
            .ok();
        });
        inside.running = Some((id, task));
    }
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
