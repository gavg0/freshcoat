//! Whether there is a newer Freshcoat, and getting it. It asks once a day and says so with a dot on the gear. Everything after
//! that is a click.

use std::{path::PathBuf, time::Duration};

use freshcoat_desktop::{Later, offload};
use freshcoat_kit::{Date, json};
use freshcoat_model::WallpaperModel;
use freshcoat_update::{Came, Failure, NoAnswer, Release, Step, Version, WhyNot, latest, own_version, prepare, this_copy};
use gpui::{App, Context, Entity, EventEmitter, SharedString, Task};
use serde::{Deserialize, Serialize};

use crate::{ask::Ask, shell::Shell};

/// Where new versions come from. The lab and the tests bring one that only pretends.
pub trait Updater {
    /// The version that runs, or why it leaves itself alone.
    fn this_copy(&self) -> Result<Version, WhyNot>;
    fn latest(&self) -> Later<Result<Release, NoAnswer>>;
    /// Loads it, proves it and changes places with it. After an `Ok` Freshcoat has to end.
    fn get(&self, release: Release, library: PathBuf, tell: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>>;
    fn leave(&self, cx: &mut App);
}

pub struct GitHub;

impl Updater for GitHub {
    fn this_copy(&self) -> Result<Version, WhyNot> {
        this_copy().map(|copy| copy.version)
    }

    fn latest(&self) -> Later<Result<Release, NoAnswer>> {
        Box::pin(latest())
    }

    fn get(&self, release: Release, library: PathBuf, tell: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>> {
        Box::pin(async move {
            let copy = this_copy().map_err(|_| Failure::Refused("it was moved meanwhile".into()))?;
            let ready = prepare(copy, release, tell).await?;
            offload(move || ready.change_places(&library)).await.unwrap_or(Err(Failure::DoesNotRun))
        })
    }

    fn leave(&self, cx: &mut App) {
        cx.global::<Shell>().asks.tell(Ask::Quit);
    }
}

/// `updates.json` in the library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Memory {
    /// When GitHub answered last.
    #[serde(with = "json::date_option")]
    asked: Option<Date>,
    found: Option<Release>,
    went_back: Option<WentBack>,
}

/// A version that was put in place and didn't start.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct WentBack {
    version: Version,
    why: String,
}

/// What came of asking.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Asked {
    /// Nothing since Freshcoat started, or only quietly.
    #[default]
    Before,
    Now,
    Answered,
    Not(NoAnswer),
}

/// How far a new version is.
#[derive(Clone, Debug, PartialEq)]
pub enum Getting {
    On(Step),
    Leaving,
    Failed(Failure),
}

/// Somebody wants to see what there is.
pub struct Called;

impl EventEmitter<Called> for Updates {}

pub struct Updates {
    model: Entity<WallpaperModel>,
    updater: std::rc::Rc<dyn Updater>,
    own: Version,
    pub why_not: Option<WhyNot>,
    pub asked: Asked,
    pub getting: Option<Getting>,
    memory: Memory,
    asking: Option<Task<()>>,
    work: Option<Task<()>>,
    _daily: Option<Task<()>>,
}

/// After the start everything else comes first.
const SETTLED: Duration = Duration::from_secs(20);
const HOUR: Duration = Duration::from_secs(60 * 60);

impl Updates {
    pub fn new(model: Entity<WallpaperModel>, updater: std::rc::Rc<dyn Updater>, cx: &mut Context<Self>) -> Self {
        let this = updater.this_copy();
        let folder = &model.read(cx).folder;
        let memory: Memory = folder.read(&folder.root.join(FILE)).unwrap_or_default();
        let daily = this.is_ok().then(|| {
            cx.spawn(async move |this, cx| {
                let mut wait = SETTLED;
                loop {
                    cx.background_executor().timer(wait).await;
                    wait = HOUR;
                    let look = |own: &mut Self, cx: &mut Context<Self>| {
                        let model = own.model.read(cx);
                        if model.looks_for_updates() && is_due(own.memory.asked, Date::now()) {
                            own.ask(false, cx);
                        }
                    };
                    if this.update(cx, look).is_err() {
                        return;
                    }
                }
            })
        });
        // The switch in Settings takes the sign away too.
        cx.observe(&model, |own, _, cx| own.sign(cx)).detach();
        let mut own = Self {
            model,
            updater,
            own: *this.as_ref().unwrap_or(&own_version()),
            why_not: this.err(),
            asked: Asked::Before,
            getting: None,
            memory,
            asking: None,
            work: None,
            _daily: daily,
        };
        own.sign(cx);
        own
    }

    pub fn own(&self) -> Version {
        self.own
    }

    pub fn last_asked(&self) -> Option<Date> {
        self.memory.asked
    }

    /// The version to get, when there is one.
    pub fn newer(&self) -> Option<&Release> {
        self.memory.found.as_ref().filter(|found| self.why_not.is_none() && found.version > self.own)
    }

    /// Why the version to get isn't here although it was put in place once.
    pub fn went_back(&self) -> Option<&str> {
        let newer = self.newer()?.version;
        self.memory.went_back.as_ref().filter(|back| back.version == newer).map(|back| back.why.as_str())
    }

    /// From the menu.
    pub fn call(&mut self, cx: &mut Context<Self>) {
        cx.emit(Called);
        if self.newer().is_none() {
            self.ask(true, cx);
        }
    }

    /// Only the click says out loud that nothing came of it.
    pub fn ask(&mut self, by_hand: bool, cx: &mut Context<Self>) {
        let is_busy = self.asking.is_some() || matches!(self.getting, Some(Getting::On(_) | Getting::Leaving));
        if self.why_not.is_some() || is_busy {
            return;
        }
        if by_hand {
            self.asked = Asked::Now;
        }
        let answer = self.updater.latest();
        self.asking = Some(cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |own, cx| {
                own.asking = None;
                own.hear(answer, by_hand, cx);
            })
            .ok();
        }));
        cx.notify();
    }

    fn hear(&mut self, answer: Result<Release, NoAnswer>, by_hand: bool, cx: &mut Context<Self>) {
        let said = answer.as_ref().err().copied();
        if said != Some(NoAnswer::NoConnection) {
            self.memory.asked = Some(Date::now());
        }
        let before = self.newer().map(|newer| newer.version);
        match answer {
            Ok(release) => self.memory.found = Some(release).filter(|release| release.version > self.own),
            // It was taken back.
            Err(NoAnswer::Nothing) => self.memory.found = None,
            Err(_) => {}
        }
        if self.newer().map(|newer| newer.version) != before {
            self.getting = None;
        }
        self.asked = match said {
            Some(why) if by_hand => Asked::Not(why),
            Some(_) => Asked::Before,
            None => Asked::Answered,
        };
        self.remember(cx);
    }

    /// The one click.
    pub fn get(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.newer().cloned() else { return };
        if matches!(self.getting, Some(Getting::On(_) | Getting::Leaving)) {
            return;
        }
        // It may have been moved since it started.
        if let Err(why) = self.updater.this_copy() {
            self.why_not = Some(why);
            return self.remember(cx);
        }
        // An answer that came now would take the page away under it.
        if self.asking.take().is_some() && self.asked == Asked::Now {
            self.asked = Asked::Before;
        }
        self.getting = Some(Getting::On(Step::Loading(0.0)));
        let (tell, told) = async_channel::unbounded();
        let library = self.model.read(cx).folder.root.clone();
        let done = self.updater.get(release, library, Box::new(move |step| _ = tell.try_send(step)));
        self.work = Some(cx.spawn(async move |this, cx| {
            let follow = cx.spawn({
                let this = this.clone();
                async move |cx| {
                    while let Ok(step) = told.recv().await {
                        let take = |own: &mut Self, cx: &mut Context<Self>| {
                            own.getting = Some(Getting::On(step));
                            cx.notify();
                        };
                        this.update(cx, take).ok();
                    }
                }
            });
            let done = done.await;
            drop(follow);
            this.update(cx, |own, cx| {
                match done {
                    Ok(()) => {
                        own.getting = Some(Getting::Leaving);
                        let updater = own.updater.clone();
                        cx.defer(move |cx| updater.leave(cx));
                    }
                    Err(failure) => {
                        own.getting = Some(Getting::Failed(failure));
                        // The page may have changed since it was asked.
                        own.ask(false, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// While it is checked and put in place it can't be stopped any more: that takes a moment and has to come to an end.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if matches!(self.getting, Some(Getting::On(Step::Loading(_)))) {
            (self.work, self.getting) = (None, None);
            cx.notify();
        }
    }

    /// What became of an update that was put in place before this start.
    pub fn arrive(&mut self, came: Came, cx: &mut Context<Self>) {
        self.getting = None;
        match came {
            Came::Newer { .. } => {
                self.memory.went_back = None;
                let text = format!("This is Freshcoat {} now", self.own);
                self.model.update(cx, |model, cx| model.show(text, cx));
            }
            Came::Back { to, why } => {
                self.memory.went_back = Some(WentBack { version: to, why });
                let text = format!("Freshcoat {to} didn’t start, so {} is back", self.own);
                self.model.update(cx, |model, cx| model.show_problem(text, cx));
            }
        }
        self.remember(cx);
    }

    fn remember(&mut self, cx: &mut Context<Self>) {
        let folder = &self.model.read(cx).folder;
        // Without it GitHub is asked again after the next start, and that is all.
        folder.write(&self.memory, &folder.root.join(FILE)).ok();
        self.sign(cx);
        cx.notify();
    }

    /// The dot on the gear. Not for a version that was here and had to go.
    fn sign(&mut self, cx: &mut Context<Self>) {
        let newer = self.newer().filter(|_| self.went_back().is_none()).map(|newer| SharedString::from(newer.version.to_string()));
        self.model.update(cx, |model, cx| {
            let newer = newer.filter(|_| model.looks_for_updates());
            model.set_newer_version(newer, cx);
        });
    }
}

const FILE: &str = "updates.json";

/// A clock that was turned back is no reason to wait longer.
fn is_due(asked: Option<Date>, now: Date) -> bool {
    asked.is_none_or(|asked| !(0..24 * 60 * 60).contains(&now.duration_since(asked).as_secs()))
}

#[cfg(test)]
#[path = "updates/tests.rs"]
mod tests;
